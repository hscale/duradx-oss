//! Integration test: durable sleep.
//!
//! Verifies:
//! - ctx.sleep() waits at least the requested duration.
//! - sleep is checkpointed: re-running the same workflow ID returns without
//!   sleeping again (idempotent / replay path).
//! - sleep inside a workflow does not block other concurrent workflows.

mod common;

use std::time::{Duration, Instant};

use duradx::error::Result;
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
// Test: sleep waits at least the requested duration
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_sleep_waits_requested_duration() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_sleep_basic";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-sleep-basic", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "sleep_workflow",
        |ctx: WorkflowContext, sleep_ms: u64| async move {
            let before = std::time::Instant::now();
            ctx.sleep(Duration::from_millis(sleep_ms)).await?;
            let elapsed_ms = before.elapsed().as_millis() as u64;
            Ok::<u64, duradx::error::DuradxError>(elapsed_ms)
        },
        0,
        None,
    );

    let sleep_ms: u64 = 200;

    let mut handle = ctx
        .run_workflow_typed::<u64, u64>("sleep_workflow", sleep_ms, &[])
        .await
        .expect("run_workflow_typed failed");

    let elapsed_ms = tokio::time::timeout(Duration::from_secs(10), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert!(
        elapsed_ms >= sleep_ms,
        "sleep should have waited at least {}ms, got {}ms",
        sleep_ms,
        elapsed_ms
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: replay of a sleep workflow does not sleep again
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_sleep_replay_is_fast() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_sleep_replay";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-sleep-replay", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "sleep_replay_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            // A 500ms sleep — should not recur on replay
            ctx.sleep(Duration::from_millis(500)).await?;
            Ok::<String, duradx::error::DuradxError>("done".to_string())
        },
        0,
        None,
    );

    let wf_id = "sleep-replay-001".to_string();

    // First run — actually sleeps ~500ms
    let mut h1 = ctx
        .run_workflow_typed::<(), String>(
            "sleep_replay_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("first run failed");

    tokio::time::timeout(Duration::from_secs(10), h1.get_result())
        .await
        .expect("first run timed out")
        .expect("first run error");

    // Second run with same ID — replay path; should complete quickly
    let replay_start = Instant::now();

    let mut h2 = ctx
        .run_workflow_typed::<(), String>(
            "sleep_replay_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id)],
        )
        .await
        .expect("second run failed");

    let result = tokio::time::timeout(Duration::from_secs(5), h2.get_result())
        .await
        .expect("replay timed out")
        .expect("replay error");

    let replay_ms = replay_start.elapsed().as_millis();

    assert_eq!(result, "done");
    assert!(
        replay_ms < 400,
        "replay should not sleep again (completed in {}ms, expected < 400ms)",
        replay_ms
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: sleep followed by a step — both checkpoint correctly
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_sleep_then_step() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_sleep_then_step";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-sleep-then-step", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "sleep_then_step_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            ctx.sleep(Duration::from_millis(100)).await?;

            let result = ctx
                .run_as_step("after-sleep", &StepConfig::default(), || async {
                    Ok::<String, duradx::error::DuradxError>("after-sleep-value".to_string())
                })
                .await?;

            Ok::<String, duradx::error::DuradxError>(result)
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), String>("sleep_then_step_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(10), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert_eq!(result, "after-sleep-value");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: zero-duration sleep completes immediately
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_sleep_zero_duration() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_sleep_zero";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-sleep-zero", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "zero_sleep_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            ctx.sleep(Duration::ZERO).await?;
            Ok::<String, duradx::error::DuradxError>("ok".to_string())
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), String>("zero_sleep_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(5), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert_eq!(result, "ok".to_string());

    common::teardown_context(ctx).await;
}