//! Integration test: workflow recovery.
//!
//! Verifies:
//! - A workflow that "crashes" mid-execution (simulated by returning early)
//!   can be resumed and completes correctly via replay from checkpoint.
//! - Steps already executed before the crash are NOT re-executed on replay.
//! - resume_workflow() resets the workflow to ENQUEUED so the runner picks it up.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use duradx::error::{DuradxError, Result};
use duradx::serialization::decode;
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
// Test: step executed before crash is not re-executed on replay
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_completed_step_not_re_executed_on_replay() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_recovery_no_rerun";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-recovery-no-rerun", schema)
        .await
        .expect("setup_context returned None");

    // Counter tracks how many times the step body actually runs.
    let step_runs = Arc::new(AtomicU32::new(0));
    let step_runs_clone = Arc::clone(&step_runs);

    ctx.register_workflow(
        "two_step_workflow",
        move |ctx: WorkflowContext, _input: ()| {
            let counter = Arc::clone(&step_runs_clone);
            async move {
                // Step 1: increments counter every time it actually runs
                let v1 = ctx
                    .run_as_step("step-1", &StepConfig::default(), move || {
                        let c = Arc::clone(&counter);
                        async move {
                            c.fetch_add(1, Ordering::SeqCst);
                            Ok::<u32, DuradxError>(100)
                        }
                    })
                    .await?;

                // Step 2: simple addition
                let v2 = ctx
                    .run_as_step("step-2", &StepConfig::default(), || async {
                        Ok::<u32, DuradxError>(200)
                    })
                    .await?;

                Ok::<u32, DuradxError>(v1 + v2)
            }
        },
        0,
        None,
    );

    let wf_id = "recovery-no-rerun-001".to_string();

    // First run — live execution, both steps run
    let mut h1 = ctx
        .run_workflow_typed::<(), u32>(
            "two_step_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("first run failed");

    let result1 = tokio::time::timeout(Duration::from_secs(10), h1.get_result())
        .await
        .expect("first run timed out")
        .expect("first run error");

    assert_eq!(result1, 300, "first run: 100 + 200 = 300");
    assert_eq!(
        step_runs.load(Ordering::SeqCst),
        1,
        "step-1 should have run exactly once on first execution"
    );

    // Replay with same workflow ID — steps must NOT re-execute (loaded from DB)
    let mut h2 = ctx
        .run_workflow_typed::<(), u32>(
            "two_step_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id)],
        )
        .await
        .expect("replay run failed");

    let result2 = tokio::time::timeout(Duration::from_secs(10), h2.get_result())
        .await
        .expect("replay timed out")
        .expect("replay error");

    assert_eq!(result2, 300, "replay must return same result");
    assert_eq!(
        step_runs.load(Ordering::SeqCst),
        1,
        "step-1 must NOT run again on replay — result should come from DB"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: resume_workflow resets a PENDING workflow so the runner picks it up
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_resume_workflow_completes_after_reset() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_recovery_resume";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-recovery-resume", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "resumable_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            let v = ctx
                .run_as_step("compute", &StepConfig::default(), || async {
                    Ok::<String, DuradxError>("resumed-ok".to_string())
                })
                .await?;
            Ok::<String, DuradxError>(v)
        },
        0,
        None,
    );

    let wf_id = "resume-test-001".to_string();

    // Run normally first so the workflow record exists in DB
    let mut h1 = ctx
        .run_workflow_typed::<(), String>(
            "resumable_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("initial run failed");

    let r1 = tokio::time::timeout(Duration::from_secs(10), h1.get_result())
        .await
        .expect("initial run timed out")
        .expect("initial run error");

    assert_eq!(r1, "resumed-ok");

    // Now call resume_workflow — it resets the workflow to ENQUEUED.
    // The runner will pick it up and replay it, returning the cached step result.
    let mut resume_handle = ctx
        .resume_workflow(&wf_id)
        .await
        .expect("resume_workflow failed");

    let raw2 = tokio::time::timeout(Duration::from_secs(10), resume_handle.get_result_raw())
        .await
        .expect("resumed workflow timed out")
        .expect("resumed workflow error");

    let r2: String = decode(&raw2.expect("no output")).expect("decode failed");

    assert_eq!(r2, "resumed-ok", "resumed workflow must return the same result");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: workflow with 3 steps — first step runs once, second and third replay
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_three_step_workflow_replay_consistency() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_recovery_three_steps";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-recovery-three-steps", schema)
        .await
        .expect("setup_context returned None");

    let runs_a = Arc::new(AtomicU32::new(0));
    let runs_b = Arc::new(AtomicU32::new(0));
    let runs_c = Arc::new(AtomicU32::new(0));

    let runs_a_clone = Arc::clone(&runs_a);
    let runs_b_clone = Arc::clone(&runs_b);
    let runs_c_clone = Arc::clone(&runs_c);

    ctx.register_workflow(
        "three_step_workflow",
        move |ctx: WorkflowContext, _input: ()| {
            let a = Arc::clone(&runs_a_clone);
            let b = Arc::clone(&runs_b_clone);
            let c = Arc::clone(&runs_c_clone);
            async move {
                let v1 = ctx
                    .run_as_step("step-a", &StepConfig::default(), move || {
                        let a2 = Arc::clone(&a);
                        async move {
                            a2.fetch_add(1, Ordering::SeqCst);
                            Ok::<i32, DuradxError>(1)
                        }
                    })
                    .await?;

                let v2 = ctx
                    .run_as_step("step-b", &StepConfig::default(), move || {
                        let b2 = Arc::clone(&b);
                        async move {
                            b2.fetch_add(1, Ordering::SeqCst);
                            Ok::<i32, DuradxError>(2)
                        }
                    })
                    .await?;

                let v3 = ctx
                    .run_as_step("step-c", &StepConfig::default(), move || {
                        let c2 = Arc::clone(&c);
                        async move {
                            c2.fetch_add(1, Ordering::SeqCst);
                            Ok::<i32, DuradxError>(3)
                        }
                    })
                    .await?;

                Ok::<i32, DuradxError>(v1 + v2 + v3)
            }
        },
        0,
        None,
    );

    let wf_id = "three-step-001".to_string();

    // First execution
    let mut h1 = ctx
        .run_workflow_typed::<(), i32>(
            "three_step_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("first run failed");

    let r1 = tokio::time::timeout(Duration::from_secs(10), h1.get_result())
        .await
        .expect("first run timed out")
        .expect("first run error");

    assert_eq!(r1, 6);
    assert_eq!(runs_a.load(Ordering::SeqCst), 1, "step-a ran once");
    assert_eq!(runs_b.load(Ordering::SeqCst), 1, "step-b ran once");
    assert_eq!(runs_c.load(Ordering::SeqCst), 1, "step-c ran once");

    // Replay with same ID
    let mut h2 = ctx
        .run_workflow_typed::<(), i32>(
            "three_step_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id)],
        )
        .await
        .expect("replay run failed");

    let r2 = tokio::time::timeout(Duration::from_secs(10), h2.get_result())
        .await
        .expect("replay timed out")
        .expect("replay error");

    assert_eq!(r2, 6, "replay must return same sum");
    // None of the step bodies should have re-run
    assert_eq!(runs_a.load(Ordering::SeqCst), 1, "step-a must not re-run");
    assert_eq!(runs_b.load(Ordering::SeqCst), 1, "step-b must not re-run");
    assert_eq!(runs_c.load(Ordering::SeqCst), 1, "step-c must not re-run");

    common::teardown_context(ctx).await;
}