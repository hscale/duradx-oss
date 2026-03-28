//! Integration test: step retries with backoff.
//!
//! Verifies that a failing step is retried up to max_retries times,
//! that a step succeeding on the Nth attempt returns correctly,
//! and that a step exhausting retries propagates the error.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use duradx::error::{DuradxError, Result};
use duradx::step::{RetryConfig, StepConfig};
use duradx::workflow::WorkflowContext;

// ---------------------------------------------------------------------------
// Test: step succeeds on 3rd attempt
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_step_succeeds_on_third_attempt() {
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

    let schema = "test_step_retry_success";
    common::reset_schema(&db_url, schema).await;

    let attempts = Arc::new(AtomicU32::new(0));
    let attempts_clone = Arc::clone(&attempts);

    let ctx = common::setup_context("test-step-retry-success", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "retry_workflow",
        move |ctx: WorkflowContext, _input: ()| {
            let counter = Arc::clone(&attempts_clone);
            async move {
                let cfg = StepConfig {
                    retries: RetryConfig {
                        max_retries: 5,
                        base_interval_ms: 10,
                        max_interval_ms: 100,
                        backoff_factor: 1.5,
                    },
                    ..Default::default()
                };

                ctx.run_as_step("failing_step", &cfg, move || {
                    let c = Arc::clone(&counter);
                    async move {
                        let n = c.fetch_add(1, Ordering::SeqCst) + 1;
                        if n < 3 {
                            Err(DuradxError::StepExecution(format!(
                                "simulated failure on attempt {}",
                                n
                            )))
                        } else {
                            Ok::<u32, DuradxError>(n)
                        }
                    }
                })
                .await
            }
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), u32>("retry_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(15), handle.get_result())
        .await
        .expect("workflow timed out")
        .expect("workflow returned error");

    assert_eq!(result, 3, "step should succeed on the 3rd attempt");
    assert_eq!(
        attempts.load(Ordering::SeqCst),
        3,
        "step should have been attempted exactly 3 times"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: step exhausts retries and propagates error
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_step_exhausts_retries() {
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

    let schema = "test_step_retry_exhaust";
    common::reset_schema(&db_url, schema).await;

    let attempts = Arc::new(AtomicU32::new(0));
    let attempts_clone = Arc::clone(&attempts);

    let ctx = common::setup_context("test-step-retry-exhaust", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "always_fail_workflow",
        move |ctx: WorkflowContext, _input: ()| {
            let counter = Arc::clone(&attempts_clone);
            async move {
                let cfg = StepConfig {
                    retries: RetryConfig {
                        max_retries: 3,
                        base_interval_ms: 10,
                        max_interval_ms: 50,
                        backoff_factor: 1.0,
                    },
                    ..Default::default()
                };

                ctx.run_as_step("permanent_fail_step", &cfg, move || {
                    let c = Arc::clone(&counter);
                    async move {
                        c.fetch_add(1, Ordering::SeqCst);
                        Err::<i32, DuradxError>(DuradxError::StepExecution(
                            "permanent failure".to_string(),
                        ))
                    }
                })
                .await
            }
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), i32>("always_fail_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(15), handle.get_result()).await;

    match result {
        Err(_) => panic!("workflow wait timed out"),
        Ok(Ok(_)) => panic!("workflow should have failed but returned Ok"),
        Ok(Err(_)) => {
            // max_retries=3 means 1 initial attempt + 3 retries = 4 total
            let total = attempts.load(Ordering::SeqCst);
            assert_eq!(
                total, 4,
                "expected 4 total attempts (1 initial + 3 retries), got {}",
                total
            );
        }
    }

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: step with zero retries fails immediately on first error
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_step_zero_retries_fails_immediately() {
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

    let schema = "test_step_retry_zero";
    common::reset_schema(&db_url, schema).await;

    let attempts = Arc::new(AtomicU32::new(0));
    let attempts_clone = Arc::clone(&attempts);

    let ctx = common::setup_context("test-step-retry-zero", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "zero_retry_workflow",
        move |ctx: WorkflowContext, _input: ()| {
            let counter = Arc::clone(&attempts_clone);
            async move {
                let cfg = StepConfig {
                    retries: RetryConfig {
                        max_retries: 0,
                        base_interval_ms: 10,
                        max_interval_ms: 100,
                        backoff_factor: 2.0,
                    },
                    ..Default::default()
                };

                ctx.run_as_step("zero_retry_step", &cfg, move || {
                    let c = Arc::clone(&counter);
                    async move {
                        c.fetch_add(1, Ordering::SeqCst);
                        Err::<i32, DuradxError>(DuradxError::StepExecution(
                            "no retries allowed".to_string(),
                        ))
                    }
                })
                .await
            }
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), i32>("zero_retry_workflow", (), &[])
        .await
        .expect("run_workflow_typed failed");

    let result = tokio::time::timeout(Duration::from_secs(10), handle.get_result()).await;

    match result {
        Err(_) => panic!("timed out waiting for zero-retry workflow"),
        Ok(Ok(_)) => panic!("workflow should have failed"),
        Ok(Err(_)) => {
            assert_eq!(
                attempts.load(Ordering::SeqCst),
                1,
                "zero retries: step must be attempted exactly once"
            );
        }
    }

    common::teardown_context(ctx).await;
}