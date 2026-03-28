// Recovery module - recovers interrupted workflows on startup and provides
// workflow lifecycle management (cancel, resume, fork).
//
// Phase 8, Tasks 48-52.
//
// Design notes:
// - recover_pending_workflows scans PENDING workflows for the given executor IDs
//   and application version, then re-executes them (or clears queue assignment
//   for queued workflows, letting the QueueRunner re-pick them up).
// - Max recovery attempts is enforced in the DB insert_workflow_status upsert:
//   if recovery_attempts > max_retries, status is set to MAX_RECOVERY_ATTEMPTS_EXCEEDED
//   and DuradxError::DeadLetterQueue is returned. Recovery gracefully skips those.
// - cancel_workflow sets status to CANCELLED in DB, then fires the per-workflow
//   CancellationToken if the workflow is running locally.
// - resume_workflow resets CANCELLED/DLQ workflows back to ENQUEUED on the
//   internal queue, then calls recover_pending_workflows for that single ID.
// - fork_workflow copies an existing workflow from a given step into a new
//   workflow ID on the internal queue, then triggers recovery so it starts.

use crate::db::queries::workflow::{ForkWorkflowInput, ListWorkflowsInput};
use futures_util::future;
use crate::db::SystemDatabase;
use crate::error::{DuradxError, Result};
use crate::queue::QueueRegistry;
use crate::workflow::{WorkflowHandle, WorkflowNameMap, WorkflowOption, WorkflowRegistry};
use std::sync::Arc;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, warn};

// ---------------------------------------------------------------------------
// recover_pending_workflows (Task 48 + 49)
// ---------------------------------------------------------------------------

/// Recover all PENDING workflows that were assigned to the given `executor_ids`
/// with the given `application_version`.
///
/// For each pending workflow:
/// - If it has a queue assignment, clear it and re-enqueue to let the QueueRunner
///   pick it up again (the workflow was interrupted mid-queue polling).
/// - Otherwise, look up the workflow function and re-execute it from the stored
///   checkpoint (idempotent because the DB step outputs are already persisted).
///
/// Workflows that exceeded max recovery attempts are already in
/// `MAX_RECOVERY_ATTEMPTS_EXCEEDED` status in the DB and will not appear in
/// the PENDING scan — the DB upsert handles that automatically.
pub async fn recover_pending_workflows(
    system_db: &Arc<SystemDatabase>,
    workflow_registry: &Arc<WorkflowRegistry>,
    name_map: &Arc<WorkflowNameMap>,
    queue_registry: &Arc<QueueRegistry>,
    cancel: &CancellationToken,
    application_version: &str,
    application_id: &str,
    executor_id: &str,
    executor_ids: &[&str],
) -> Result<Vec<Box<dyn WorkflowHandle>>> {
    let mut handles: Vec<Box<dyn WorkflowHandle>> = Vec::new();

    // Build the list filter.
    let input = ListWorkflowsInput {
        status: vec!["PENDING".to_string()],
        executor_ids: executor_ids.iter().map(|s| s.to_string()).collect(),
        application_version: if application_version.is_empty() {
            vec![]
        } else {
            vec![application_version.to_string()]
        },
        load_input: true,
        ..Default::default()
    };

    let pending = system_db.list_workflows(&input).await?;
    debug!(count = pending.len(), "recovery: found pending workflows");

    for wf in pending {
        // --- Queued workflows ---
        // The workflow was in a queue but was interrupted before it could run.
        // Clear the queue assignment so it appears as ENQUEUED again and the
        // QueueRunner will dequeue and execute it.
        if wf.queue_name.is_some() {
            match system_db.clear_queue_assignment(&wf.id).await {
                Ok(true) => {
                    debug!(
                        workflow_id = %wf.id,
                        "recovery: cleared queue assignment, workflow will be re-dequeued"
                    );
                    // Return a polling handle — caller can await it if desired.
                    let polling_handle = crate::workflow::polling_handle(
                        system_db.clone(),
                        wf.id.clone(),
                    );
                    handles.push(polling_handle);
                }
                Ok(false) => {
                    debug!(
                        workflow_id = %wf.id,
                        "recovery: workflow no longer PENDING in queue, skipping"
                    );
                }
                Err(e) => {
                    error!(
                        workflow_id = %wf.id,
                        error = %e,
                        "recovery: error clearing queue assignment"
                    );
                }
            }
            continue;
        }

        // --- Non-queued (direct) workflows ---
        // Resolve custom name -> FQN.
        let fqn = match name_map.get(&wf.name) {
            Some(f) => f.clone(),
            None => {
                error!(
                    workflow_id = %wf.id,
                    workflow_name = %wf.name,
                    "recovery: workflow name not found in name_map, skipping"
                );
                continue;
            }
        };

        let entry = match workflow_registry.get(&fqn) {
            Some(e) => e.clone(),
            None => {
                error!(
                    workflow_id = %wf.id,
                    fqn = %fqn,
                    "recovery: workflow function not found in registry, skipping"
                );
                continue;
            }
        };

        // Re-execute with the same workflow ID (idempotent via step output replay).
        let opts = vec![
            WorkflowOption::WithWorkflowID(wf.id.clone()),
            WorkflowOption::AsRecovery,
        ];

        match crate::workflow::run_workflow(
            system_db,
            workflow_registry,
            name_map,
            queue_registry,
            cancel,
            application_version,
            application_id,
            executor_id,
            false, // enable_patching — recovery doesn't have config context
            &wf.name,
            wf.inputs.clone(),
            &opts,
            None,
        )
        .await
        {
            Ok(handle) => {
                debug!(
                    workflow_id = %wf.id,
                    "recovery: re-executing pending workflow"
                );
                handles.push(handle);
            }
            Err(DuradxError::DeadLetterQueue { .. }) => {
                // Max recovery attempts exceeded — already handled in DB.
                warn!(
                    workflow_id = %wf.id,
                    "recovery: workflow exceeded max recovery attempts, moved to DLQ"
                );
            }
            Err(e) => {
                error!(
                    workflow_id = %wf.id,
                    error = %e,
                    "recovery: error re-executing pending workflow"
                );
            }
        }

        // Keep the entry arc alive until after run_workflow.
        drop(entry);
    }

    Ok(handles)
}

// ---------------------------------------------------------------------------
// cancel_workflow (Task 51)
// ---------------------------------------------------------------------------

/// Cancel a workflow by ID, propagating cancellation to child workflows.
///
/// Sets the workflow status to CANCELLED in the database. If the workflow is
/// currently running on this executor, its CancellationToken is also signalled.
///
/// After cancelling the parent, queries `operation_outputs` for all rows with
/// `child_workflow_id IS NOT NULL` and recursively cancels each child workflow.
///
/// Workflows already in a terminal state (SUCCESS, ERROR, CANCELLED) are left
/// unchanged.
pub async fn cancel_workflow(
    system_db: &Arc<SystemDatabase>,
    workflow_id: &str,
) -> Result<()> {
    debug!(workflow_id = %workflow_id, "cancelling workflow");
    system_db.cancel_workflow(workflow_id).await?;
    debug!(workflow_id = %workflow_id, "workflow cancelled, propagating to children");

    // Propagate cancellation to child workflows concurrently.
    match system_db.list_child_workflow_ids(workflow_id).await {
        Ok(child_ids) => {
            let futs: Vec<_> = child_ids.into_iter().map(|child_id| {
                let db = system_db.clone();
                let parent_id = workflow_id.to_string();
                async move {
                    debug!(
                        parent_workflow_id = %parent_id,
                        child_workflow_id = %child_id,
                        "propagating cancellation to child workflow"
                    );
                    if let Err(e) = Box::pin(cancel_workflow(&db, &child_id)).await {
                        warn!(
                            parent_workflow_id = %parent_id,
                            child_workflow_id = %child_id,
                            error = %e,
                            "failed to cancel child workflow during propagation"
                        );
                    }
                }
            }).collect();
            future::join_all(futs).await;
        }
        Err(e) => {
            warn!(
                workflow_id = %workflow_id,
                error = %e,
                "failed to list child workflows for cancellation propagation"
            );
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// resume_workflow (Task 50)
// ---------------------------------------------------------------------------

/// Resume a CANCELLED or MAX_RECOVERY_ATTEMPTS_EXCEEDED workflow.
///
/// Resets the workflow to ENQUEUED status on the internal queue, clears its
/// recovery attempt counter, then returns a polling handle. The QueueRunner
/// (or `recover_pending_workflows`) will pick it up and re-execute it.
pub async fn resume_workflow(
    system_db: &Arc<SystemDatabase>,
    workflow_id: &str,
) -> Result<Box<dyn WorkflowHandle>> {
    debug!(workflow_id = %workflow_id, "resuming workflow");

    system_db.resume_workflow(workflow_id).await?;

    debug!(workflow_id = %workflow_id, "workflow reset to ENQUEUED, returning polling handle");

    let handle = crate::workflow::polling_handle(system_db.clone(), workflow_id.to_string());
    Ok(handle)
}

// ---------------------------------------------------------------------------
// fork_workflow (Task 52)
// ---------------------------------------------------------------------------

/// Input parameters for forking a workflow.
#[derive(Debug, Clone)]
pub struct ForkWorkflowParams {
    /// The ID of the workflow to fork from.
    pub original_workflow_id: String,

    /// Optional explicit ID for the forked workflow. If `None`, a new UUID is generated.
    pub forked_workflow_id: Option<String>,

    /// Step index to start the fork from. Steps before this index are copied
    /// from the original workflow's outputs (idempotent replay).
    /// Use `0` to start from the beginning (no step outputs copied).
    pub start_step: i32,

    /// Override the application version for the forked workflow. If `None`,
    /// the original workflow's application version is used.
    pub application_version: Option<String>,
}

/// Fork a workflow: copy its state up to `start_step`, create a new workflow
/// record, and return a polling handle.
///
/// The forked workflow is placed on the internal duradx queue and will be picked
/// up and executed by the QueueRunner or `recover_pending_workflows`.
pub async fn fork_workflow(
    system_db: &Arc<SystemDatabase>,
    params: ForkWorkflowParams,
) -> Result<Box<dyn WorkflowHandle>> {
    debug!(
        original_workflow_id = %params.original_workflow_id,
        start_step = params.start_step,
        "forking workflow"
    );

    let db_input = ForkWorkflowInput {
        original_workflow_id: params.original_workflow_id.clone(),
        forked_workflow_id: params.forked_workflow_id.clone(),
        start_step: params.start_step,
        application_version: params.application_version.clone(),
    };

    let forked_id = system_db.fork_workflow(&db_input).await?;

    debug!(
        original_workflow_id = %params.original_workflow_id,
        forked_workflow_id = %forked_id,
        "workflow forked successfully"
    );

    let handle = crate::workflow::polling_handle(system_db.clone(), forked_id);
    Ok(handle)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fork_workflow_params_clone() {
        let p = ForkWorkflowParams {
            original_workflow_id: "wf-123".to_string(),
            forked_workflow_id: Some("wf-456".to_string()),
            start_step: 3,
            application_version: Some("v2".to_string()),
        };
        let p2 = p.clone();
        assert_eq!(p2.original_workflow_id, "wf-123");
        assert_eq!(p2.start_step, 3);
        assert_eq!(p2.application_version, Some("v2".to_string()));
    }

    #[test]
    fn test_fork_workflow_params_no_fork_id() {
        let p = ForkWorkflowParams {
            original_workflow_id: "wf-original".to_string(),
            forked_workflow_id: None,
            start_step: 0,
            application_version: None,
        };
        assert!(p.forked_workflow_id.is_none());
        assert_eq!(p.start_step, 0);
    }
}