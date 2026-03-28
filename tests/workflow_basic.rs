//! Integration test: simple workflow with 2 steps.
//!
//! Verifies:
//! - A workflow with two steps produces the correct result.
//! - Step outputs are persisted in the DB (operation_outputs).
//! - Re-running a workflow with the same ID returns the cached result (idempotency).

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use duradx::error::Result;
use duradx::step::StepConfig;
use duradx::workflow::{WorkflowContext, WorkflowOption};

// ---------------------------------------------------------------------------
// Workflow under test: (a + b) * 2
// ---------------------------------------------------------------------------

async fn two_step_workflow(ctx: WorkflowContext, input: (i64, i64)) -> Result<i64> {
    let sum = ctx
        .run_as_step("add", &StepConfig::default(), || async move {
            Ok(input.0 + input.1)
        })
        .await?;

    let product = ctx
        .run_as_step("multiply", &StepConfig::default(), move || async move {
            Ok(sum * 2)
        })
        .await?;

    Ok(product)
}

// ---------------------------------------------------------------------------
// Test: basic 2-step workflow produces correct result
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_two_step_workflow_result() {
    let db_url = match std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
    {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_wf_basic_result";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-wf-basic-result", schema)
        .await
        .expect("setup_context returned None even though URL is set");

    ctx.register_workflow("two_step_workflow", two_step_workflow, 0, None);

    // (3 + 4) * 2 = 14
    let mut handle = ctx
        .run_workflow_typed::<(i64, i64), i64>("two_step_workflow", (3, 4), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(10), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert_eq!(result, 14, "(3 + 4) * 2 should equal 14");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: step outputs are recorded in the DB
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_step_outputs_persisted() {
    let db_url = match std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
    {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_wf_steps_persisted";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-wf-steps-persisted", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow("two_step_workflow", two_step_workflow, 0, None);

    let wf_id = "steps-persisted-001".to_string();

    let mut handle = ctx
        .run_workflow_typed::<(i64, i64), i64>(
            "two_step_workflow",
            (10, 5),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("run_workflow_typed failed");

    tokio::time::timeout(Duration::from_secs(10), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow error");

    use duradx::db::queries::operation::GetWorkflowStepsInput;

    let steps = ctx
        .system_db()
        .get_workflow_steps(&GetWorkflowStepsInput {
            workflow_id: wf_id,
            load_output: true,
        })
        .await
        .expect("get_workflow_steps failed");

    assert_eq!(steps.len(), 2, "workflow with 2 steps should persist 2 step records");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: re-running with the same workflow ID returns cached result (idempotency)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_workflow_idempotency_same_id() {
    let db_url = match std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
    {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_wf_idempotent";
    common::reset_schema(&db_url, schema).await;

    let step_count = Arc::new(AtomicU32::new(0));
    let step_count_clone = Arc::clone(&step_count);

    let ctx = common::setup_context("test-wf-idempotent", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "counting_workflow",
        move |ctx: WorkflowContext, _input: ()| {
            let counter = Arc::clone(&step_count_clone);
            async move {
                ctx.run_as_step("count", &StepConfig::default(), move || {
                    let c = Arc::clone(&counter);
                    async move {
                        c.fetch_add(1, Ordering::SeqCst);
                        Ok::<i32, duradx::error::DuradxError>(42)
                    }
                })
                .await
            }
        },
        0,
        None,
    );

    let wf_id = "idempotent-test-001".to_string();

    // Run the workflow the first time
    let mut h1 = ctx
        .run_workflow_typed::<(), i32>(
            "counting_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("first run failed");

    let first_result = tokio::time::timeout(Duration::from_secs(10), h1.get_result())
        .await
        .expect("first run timed out")
        .expect("first run error");

    assert_eq!(first_result, 42);
    assert_eq!(step_count.load(Ordering::SeqCst), 1, "step should execute once");

    // Run again with the same ID — should get the cached result, not re-execute
    let mut h2 = ctx
        .run_workflow_typed::<(), i32>(
            "counting_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id)],
        )
        .await
        .expect("second run failed");

    let second_result = tokio::time::timeout(Duration::from_secs(10), h2.get_result())
        .await
        .expect("second run timed out")
        .expect("second run error");

    assert_eq!(second_result, 42, "cached result should match");
    assert_eq!(
        step_count.load(Ordering::SeqCst),
        1,
        "step must not re-execute when workflow ID already completed"
    );

    common::teardown_context(ctx).await;
}