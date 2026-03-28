//! Integration test: go_step and select_step (concurrent steps).
//!
//! Verifies:
//! - go_step spawns concurrent step execution.
//! - select_step returns the result of the first step to complete.
//! - All spawned steps eventually complete (no leaks).

mod common;

use std::time::Duration;

use duradx::error::{DuradxError, Result};
use duradx::step::StepConfig;
use duradx::workflow::WorkflowContext;

// ---------------------------------------------------------------------------
// Helper
// ---------------------------------------------------------------------------

fn require_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
}

// ---------------------------------------------------------------------------
// Test: two concurrent go_steps both complete and return correct values
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_go_step_two_concurrent_steps_complete() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_go_step_concurrent";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-go-step-concurrent", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "concurrent_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            let handle_a = ctx.go_step(
                "step-a",
                StepConfig::default(),
                || async { Ok::<i32, DuradxError>(10) },
            )?;

            let handle_b = ctx.go_step(
                "step-b",
                StepConfig::default(),
                || async { Ok::<i32, DuradxError>(20) },
            )?;

            let a = handle_a.await_result().await?;
            let b = handle_b.await_result().await?;

            Ok::<i32, DuradxError>(a + b)
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), i32>("concurrent_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(15), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert_eq!(result, 30, "10 + 20 should be 30");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: select_step returns the first step to complete
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_select_step_returns_fastest() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_select_step_fastest";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-select-step-fastest", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "select_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            // fast step completes immediately
            let fast = ctx.go_step(
                "fast-step",
                StepConfig::default(),
                || async { Ok::<String, DuradxError>("fast".to_string()) },
            )?;

            // slow step sleeps briefly
            let slow = ctx.go_step(
                "slow-step",
                StepConfig::default(),
                || async {
                    tokio::time::sleep(Duration::from_millis(500)).await;
                    Ok::<String, DuradxError>("slow".to_string())
                },
            )?;

            // select_step returns whichever finishes first
            let winner = ctx
                .select_step(vec![fast, slow], "race-select")
                .await?;

            Ok::<String, DuradxError>(winner)
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), String>("select_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(15), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert_eq!(result, "fast", "the fast step should win the race");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: select_step with a single handle returns that handle's result
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_select_step_single_handle() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_select_step_single";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-select-step-single", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "single_select_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            let only = ctx.go_step(
                "only-step",
                StepConfig::default(),
                || async { Ok::<u32, DuradxError>(99) },
            )?;

            let result = ctx.select_step(vec![only], "single-select").await?;
            Ok::<u32, DuradxError>(result)
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), u32>("single_select_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(10), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert_eq!(result, 99);

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: select_step with empty handles returns an error
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_select_step_empty_returns_error() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_select_step_empty";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-select-step-empty", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "empty_select_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            let handles: Vec<duradx::step::StepHandle<i32>> = vec![];
            ctx.select_step(handles, "empty-select").await
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), i32>("empty_select_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(10), handle.get_result())
        .await
        .expect("workflow timed out");

    assert!(
        result.is_err(),
        "select_step with empty handles must return an error"
    );

    common::teardown_context(ctx).await;
}