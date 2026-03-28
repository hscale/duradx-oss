//! Integration test: workflow cancel, resume, fork.
//!
//! Verifies:
//! - A running workflow can be cancelled; status transitions to CANCELLED.
//! - A cancelled workflow can be resumed and the status is no longer CANCELLED.
//! - A workflow can be forked and the forked copy re-executes steps.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use duradx::error::{DuradxError, Result};
use duradx::recovery::{cancel_workflow, ForkWorkflowParams};
use duradx::step::StepConfig;
use duradx::workflow::{WorkflowContext, WorkflowOption};

// ---------------------------------------------------------------------------
// Helper
// ---------------------------------------------------------------------------

fn require_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
}

// ---------------------------------------------------------------------------
// A workflow that blocks on recv() so we can cancel it mid-flight
// ---------------------------------------------------------------------------

async fn blocking_recv_workflow(ctx: WorkflowContext, _input: ()) -> Result<String> {
    // Wait a very long time — the test will cancel it before this fires
    let msg: Option<String> = ctx
        .recv::<String>("cancel-topic", Duration::from_secs(120))
        .await?;
    Ok(msg.unwrap_or_else(|| "never".to_string()))
}

// ---------------------------------------------------------------------------
// A workflow with two steps used for fork testing
// ---------------------------------------------------------------------------

async fn multiplier_workflow(ctx: WorkflowContext, multiplier: i32) -> Result<i32> {
    let a = ctx
        .run_as_step("step-a", &StepConfig::default(), || async {
            Ok::<i32, DuradxError>(10)
        })
        .await?;

    let result = ctx
        .run_as_step("step-b", &StepConfig::default(), move || async move {
            Ok::<i32, DuradxError>(a * multiplier)
        })
        .await?;

    Ok(result)
}

// ---------------------------------------------------------------------------
// Test: cancel a running workflow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_cancel_running_workflow() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_wf_cancel";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-wf-cancel", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow("blocking_recv_workflow", blocking_recv_workflow, 0, None);

    let wf_id = "cancel-target-001".to_string();

    let _handle = ctx
        .run_workflow_typed::<(), String>(
            "blocking_recv_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("start blocking_recv_workflow failed");

    // Give it a moment to start and enter the recv() wait
    tokio::time::sleep(Duration::from_millis(150)).await;

    // Cancel the workflow
    cancel_workflow(ctx.system_db(), &wf_id)
        .await
        .expect("cancel_workflow failed");

    tokio::time::sleep(Duration::from_millis(150)).await;

    // Verify status in DB is CANCELLED
    use duradx::db::queries::workflow::ListWorkflowsInput;
    let mut records = ctx
        .system_db()
        .list_workflows(&ListWorkflowsInput {
            workflow_ids: vec![wf_id.clone()],
            limit: Some(1),
            ..Default::default()
        })
        .await
        .expect("list_workflows failed");

    let status = records.pop().expect("workflow record not found");

    assert_eq!(
        status.status, "CANCELLED",
        "workflow status should be CANCELLED after cancel"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: resume a cancelled workflow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_resume_cancelled_workflow() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_wf_resume";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-wf-resume", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow("blocking_recv_workflow", blocking_recv_workflow, 0, None);

    let wf_id = "resume-target-001".to_string();

    let _handle = ctx
        .run_workflow_typed::<(), String>(
            "blocking_recv_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("start failed");

    tokio::time::sleep(Duration::from_millis(150)).await;

    // Cancel it
    cancel_workflow(ctx.system_db(), &wf_id)
        .await
        .expect("cancel failed");

    tokio::time::sleep(Duration::from_millis(150)).await;

    // Verify it's cancelled
    use duradx::db::queries::workflow::ListWorkflowsInput;
    let mut before_records = ctx
        .system_db()
        .list_workflows(&ListWorkflowsInput {
            workflow_ids: vec![wf_id.clone()],
            limit: Some(1),
            ..Default::default()
        })
        .await
        .expect("list_workflows before resume failed");

    let before = before_records.pop().expect("workflow not found before resume");
    assert_eq!(before.status, "CANCELLED", "must be CANCELLED before resume");

    // Resume it
    use duradx::recovery::resume_workflow;
    let _resume_handle = resume_workflow(ctx.system_db(), &wf_id)
        .await
        .expect("resume_workflow failed");

    tokio::time::sleep(Duration::from_millis(150)).await;

    // Status must no longer be CANCELLED
    let mut after_records = ctx
        .system_db()
        .list_workflows(&ListWorkflowsInput {
            workflow_ids: vec![wf_id.clone()],
            limit: Some(1),
            ..Default::default()
        })
        .await
        .expect("list_workflows after resume failed");

    let after = after_records.pop().expect("workflow not found after resume");
    assert_ne!(
        after.status, "CANCELLED",
        "after resume, status must not be CANCELLED (got {})",
        after.status
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: fork a completed workflow — forked copy re-executes steps
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_fork_workflow_re_executes_steps() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_wf_fork";
    common::reset_schema(&db_url, schema).await;

    let step_count = Arc::new(AtomicU32::new(0));
    let step_count_clone = Arc::clone(&step_count);

    let ctx = common::setup_context("test-wf-fork", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "multiplier_workflow",
        move |ctx: WorkflowContext, multiplier: i32| {
            let counter = Arc::clone(&step_count_clone);
            async move {
                let a = ctx
                    .run_as_step("step-a", &StepConfig::default(), || async {
                        Ok::<i32, DuradxError>(10)
                    })
                    .await?;

                counter.fetch_add(1, Ordering::SeqCst);

                let result = ctx
                    .run_as_step("step-b", &StepConfig::default(), move || async move {
                        Ok::<i32, DuradxError>(a * multiplier)
                    })
                    .await?;

                Ok(result)
            }
        },
        0,
        None,
    );

    let original_id = "fork-source-001".to_string();

    // Run the original workflow to completion
    let mut original_handle = ctx
        .run_workflow_typed::<i32, i32>(
            "multiplier_workflow",
            3,
            &[WorkflowOption::WithWorkflowID(original_id.clone())],
        )
        .await
        .expect("start original failed");

    let original_result = tokio::time::timeout(
        Duration::from_secs(10),
        original_handle.get_result(),
    )
    .await
    .expect("original timed out")
    .expect("original error");

    assert_eq!(original_result, 30, "10 * 3 should be 30");

    let count_after_original = step_count.load(Ordering::SeqCst);

    // Fork from the beginning (start_step = 0 means all steps are re-executed)
    use duradx::recovery::fork_workflow;
    let _forked_handle = fork_workflow(
        ctx.system_db(),
        ForkWorkflowParams {
            original_workflow_id: original_id.clone(),
            forked_workflow_id: Some("fork-child-001".to_string()),
            start_step: 0,
            application_version: None,
        },
    )
    .await
    .expect("fork_workflow failed");

    // Wait for the forked workflow to execute
    tokio::time::sleep(Duration::from_secs(2)).await;

    let count_after_fork = step_count.load(Ordering::SeqCst);
    assert!(
        count_after_fork > count_after_original,
        "forked workflow should have re-executed steps (count: {} -> {})",
        count_after_original,
        count_after_fork
    );

    common::teardown_context(ctx).await;
}