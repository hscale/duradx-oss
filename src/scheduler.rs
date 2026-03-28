//! Cron-based workflow scheduling (Phase 12).
//!
//! `WorkflowScheduler` wraps the `cron` crate to fire registered workflows on
//! a schedule. Each firing uses a deterministic workflow ID
//! (`sched-{name}-{scheduled_time_utc}`) so that duplicate fires across
//! restarts are safely deduplicated by the DB's upsert logic.
//!
//! # Design
//!
//! - Schedules are registered *before* `launch()` is called.
//! - On each tick the scheduler calls `workflow::run_workflow()` directly,
//!   placing the workflow on `_duradx_internal` queue so any executor picks it up.
//! - The scheduled `DateTime<Utc>` is serialised as JSON and passed as the
//!   sole workflow input, matching the Go implementation.
//! - Tokio tasks drive each schedule independently; the scheduler owns their
//!   `JoinHandle`s and cancels them on `shutdown()`.

use std::str::FromStr;
use std::sync::Arc;

use chrono::{DateTime, Utc};
use cron::Schedule;
use dashmap::{DashMap, DashSet};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};

use crate::db::SystemDatabase;
use crate::error::DuradxError;
use crate::queue::{QueueRegistry, DURADX_INTERNAL_QUEUE_NAME};
use crate::serialization::encode;
use crate::workflow::{run_workflow, WorkflowNameMap, WorkflowOption, WorkflowRegistry};

// ---------------------------------------------------------------------------
// ScheduleEntry
// ---------------------------------------------------------------------------

/// One registered cron schedule for a workflow.
struct ScheduleEntry {
    /// Display / lookup name used to find the workflow in the registry.
    workflow_name: String,
    /// Parsed cron schedule (7-field with seconds, as required by the `cron`
    /// crate).
    schedule: Schedule,
}

// ---------------------------------------------------------------------------
// WorkflowScheduler
// ---------------------------------------------------------------------------

/// Cron-based scheduler that fires registered duradx workflows on schedule.
pub struct WorkflowScheduler {
    entries: Vec<ScheduleEntry>,
    handles: Vec<JoinHandle<()>>,
    /// Set of schedule names that are currently paused. Shared with schedule loops.
    paused: Arc<DashSet<String>>,
    /// Runtime cron overrides. When set, the schedule loop uses this instead of the original.
    cron_overrides: Arc<DashMap<String, Schedule>>,
}

impl WorkflowScheduler {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            handles: Vec::new(),
            paused: Arc::new(DashSet::new()),
            cron_overrides: Arc::new(DashMap::new()),
        }
    }

    /// Returns the shared paused set (used by admin endpoints to pause/resume).
    pub fn paused_set(&self) -> Arc<DashSet<String>> {
        self.paused.clone()
    }

    /// Returns the shared cron overrides map (used by admin endpoints to edit cron).
    pub fn cron_overrides(&self) -> Arc<DashMap<String, Schedule>> {
        self.cron_overrides.clone()
    }

    /// Returns an iterator over registered entries (name + effective cron expression).
    /// If a runtime override exists, returns the override cron instead of the original.
    pub fn registered_schedules(&self) -> Vec<(String, String)> {
        self.entries
            .iter()
            .map(|e| {
                let cron = match self.cron_overrides.get(&e.workflow_name) {
                    Some(r) => r.value().to_string(),
                    None => e.schedule.to_string(),
                };
                (e.workflow_name.clone(), cron)
            })
            .collect()
    }

    // -----------------------------------------------------------------------
    // register
    // -----------------------------------------------------------------------

    /// Register a workflow to run on `cron_expr`.
    ///
    /// `cron_expr` must be a 7-field expression (sec min hour dom month dow
    /// year), as required by the underlying `cron = "0.15"` crate.
    ///
    /// # Panics
    ///
    /// Panics if the cron expression is invalid or if the scheduler has
    /// already been launched.
    pub fn register(&mut self, workflow_name: impl Into<String>, cron_expr: &str) {
        if !self.handles.is_empty() {
            panic!("Cannot register scheduled workflow after WorkflowScheduler has launched");
        }

        let schedule = Schedule::from_str(cron_expr)
            .unwrap_or_else(|e| panic!("Invalid cron expression '{cron_expr}': {e}"));

        let name = workflow_name.into();
        info!(workflow = %name, cron = %cron_expr, "Registered scheduled workflow");

        self.entries.push(ScheduleEntry {
            workflow_name: name,
            schedule,
        });
    }

    // -----------------------------------------------------------------------
    // launch
    // -----------------------------------------------------------------------

    /// Start background tokio tasks for each registered schedule.
    ///
    /// Each task runs independently and fires the workflow whenever the cron
    /// schedule triggers.  Tokens from `cancel` are used to stop tasks on
    /// shutdown.
    pub fn launch(
        &mut self,
        system_db: Arc<SystemDatabase>,
        registry: Arc<WorkflowRegistry>,
        name_map: Arc<WorkflowNameMap>,
        queue_registry: Arc<QueueRegistry>,
        cancel: CancellationToken,
        application_version: String,
        application_id: String,
        executor_id: String,
    ) {
        for entry in &self.entries {
            let system_db = system_db.clone();
            let registry = registry.clone();
            let name_map = name_map.clone();
            let queue_registry = queue_registry.clone();
            let cancel = cancel.clone();
            let workflow_name = entry.workflow_name.clone();
            let schedule = entry.schedule.clone();
            let application_version = application_version.clone();
            let application_id = application_id.clone();
            let executor_id = executor_id.clone();
            let paused = self.paused.clone();
            let cron_overrides = self.cron_overrides.clone();

            let handle = tokio::spawn(async move {
                run_schedule_loop(
                    system_db,
                    registry,
                    name_map,
                    queue_registry,
                    cancel,
                    workflow_name,
                    schedule,
                    application_version,
                    application_id,
                    executor_id,
                    paused,
                    cron_overrides,
                )
                .await;
            });

            self.handles.push(handle);
        }

        debug!(count = self.handles.len(), "Workflow scheduler launched");
    }

    // -----------------------------------------------------------------------
    // shutdown
    // -----------------------------------------------------------------------

    /// Wait for all schedule tasks to finish (they exit when `cancel` fires).
    pub async fn shutdown(mut self) {
        debug!("Shutting down workflow scheduler");
        for handle in self.handles.drain(..) {
            let _ = handle.await;
        }
        debug!("Workflow scheduler shut down");
    }

    /// Returns `true` if at least one schedule has been registered.
    pub fn has_entries(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Number of registered schedules.
    pub fn len(&self) -> usize {
        self.entries.len()
    }
}

impl Default for WorkflowScheduler {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// schedule loop
// ---------------------------------------------------------------------------

/// Background task: wait for each upcoming cron tick and fire the workflow.
async fn run_schedule_loop(
    system_db: Arc<SystemDatabase>,
    registry: Arc<WorkflowRegistry>,
    name_map: Arc<WorkflowNameMap>,
    queue_registry: Arc<QueueRegistry>,
    cancel: CancellationToken,
    workflow_name: String,
    schedule: Schedule,
    application_version: String,
    application_id: String,
    executor_id: String,
    paused: Arc<DashSet<String>>,
    cron_overrides: Arc<DashMap<String, Schedule>>,
) {
    info!(workflow = %workflow_name, "Schedule loop started");

    // The active schedule — can be swapped at runtime via cron_overrides
    let mut active_schedule = schedule;

    loop {
        // Check for cron override — if the schedule was changed at runtime, switch to it
        if let Some(override_sched) = cron_overrides.get(&workflow_name) {
            active_schedule = override_sched.value().clone();
        }

        // Iterate upcoming fire times from the active schedule.
        let mut upcoming = active_schedule.upcoming(Utc);

        // Peek at the next fire time.
        let Some(next_time) = upcoming.next() else {
            warn!(workflow = %workflow_name, "Cron schedule produced no more upcoming times, stopping");
            break;
        };

        // Compute how long to sleep until that time.
        let now = Utc::now();
        let delay = if next_time > now {
            (next_time - now)
                .to_std()
                .unwrap_or(std::time::Duration::ZERO)
        } else {
            std::time::Duration::ZERO
        };

        // Sleep until the fire time (or cancellation).
        tokio::select! {
            _ = tokio::time::sleep(delay) => {}
            _ = cancel.cancelled() => {
                debug!(workflow = %workflow_name, "Schedule loop cancelled");
                break;
            }
        }

        // Check again after waking up.
        if cancel.is_cancelled() {
            break;
        }

        // Skip if paused.
        if paused.contains(&workflow_name) {
            debug!(workflow = %workflow_name, "Schedule is paused, skipping tick");
            continue;
        }

        // Fire the workflow.
        fire_scheduled_workflow(
            &system_db,
            &registry,
            &name_map,
            &queue_registry,
            &cancel,
            &workflow_name,
            next_time,
            &application_version,
            &application_id,
            &executor_id,
        )
        .await;
    }

    info!(workflow = %workflow_name, "Schedule loop stopped");
}

// ---------------------------------------------------------------------------
// fire helper
// ---------------------------------------------------------------------------

/// Enqueue one scheduled workflow execution.
///
/// Uses a deterministic workflow ID so that duplicate fires (e.g. after a
/// crash + restart) are safely ignored by the DB upsert.
async fn fire_scheduled_workflow(
    system_db: &Arc<SystemDatabase>,
    registry: &Arc<WorkflowRegistry>,
    name_map: &Arc<WorkflowNameMap>,
    queue_registry: &Arc<QueueRegistry>,
    cancel: &CancellationToken,
    workflow_name: &str,
    scheduled_time: DateTime<Utc>,
    application_version: &str,
    application_id: &str,
    executor_id: &str,
) {
    // Deterministic ID: `sched-{name}-{iso8601}`.
    let workflow_id = format!("sched-{}-{}", workflow_name, scheduled_time.to_rfc3339());

    // Encode the scheduled DateTime<Utc> as the sole workflow input.
    let encoded_input = match encode(&scheduled_time) {
        Ok(s) => s,
        Err(e) => {
            error!(workflow = %workflow_name, "Failed to encode scheduled time: {e}");
            return;
        }
    };

    let opts = [
        WorkflowOption::WithWorkflowID(workflow_id.clone()),
        WorkflowOption::WithQueue(DURADX_INTERNAL_QUEUE_NAME.to_string()),
    ];

    match run_workflow(
        system_db,
        registry,
        name_map,
        queue_registry,
        cancel,
        application_version,
        application_id,
        executor_id,
        false, // enable_patching — scheduler doesn't have config context
        workflow_name,
        Some(encoded_input),
        &opts,
        None,
    )
    .await
    {
        Ok(_) => {
            debug!(
                workflow = %workflow_name,
                workflow_id = %workflow_id,
                scheduled_at = %scheduled_time,
                "Scheduled workflow fired"
            );
        }
        Err(DuradxError::ConflictingWorkflow { .. }) | Err(DuradxError::QueueDeduplicated { .. }) => {
            // Duplicate — already fired for this tick; safe to ignore.
            debug!(
                workflow = %workflow_name,
                workflow_id = %workflow_id,
                "Duplicate scheduled workflow ignored"
            );
        }
        Err(e) => {
            error!(
                workflow = %workflow_name,
                workflow_id = %workflow_id,
                "Failed to fire scheduled workflow: {e}"
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_register_valid_cron() {
        let mut sched = WorkflowScheduler::new();
        // 7-field: every minute at second 0
        sched.register("my_workflow", "0 * * * * * *");
        assert_eq!(sched.len(), 1);
        assert!(sched.has_entries());
    }

    #[test]
    #[should_panic(expected = "Invalid cron expression")]
    fn test_register_invalid_cron_panics() {
        let mut sched = WorkflowScheduler::new();
        sched.register("bad_wf", "not a cron expr");
    }

    #[test]
    fn test_deterministic_workflow_id_format() {
        use chrono::TimeZone;
        let ts: DateTime<Utc> = Utc.with_ymd_and_hms(2025, 3, 9, 12, 0, 0).unwrap();
        let id = format!("sched-{}-{}", "my_workflow", ts.to_rfc3339());
        assert!(id.starts_with("sched-my_workflow-2025-03-09"));
    }

    #[test]
    fn test_scheduler_default() {
        let sched = WorkflowScheduler::default();
        assert!(!sched.has_entries());
        assert_eq!(sched.len(), 0);
    }
}