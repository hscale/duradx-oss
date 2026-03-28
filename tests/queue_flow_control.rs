//! Integration test: queue rate limiting and global concurrency.
//!
//! Verifies:
//! - global_concurrency limits the total simultaneous executions across all workers.
//! - rate_limit throttles how many workflows start per time window.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use duradx::error::{DuradxError, Result};
use duradx::queue::{RateLimiter, WorkflowQueue};
use duradx::workflow::{WorkflowContext, WorkflowOption};

fn require_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
}

// ---------------------------------------------------------------------------
// Test: global_concurrency=1 enforces at-most-one concurrent execution
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_global_concurrency_one() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_global_concurrency";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-global-concurrency", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = WorkflowQueue::new("global-conc-queue").with_global_concurrency(1);
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    let active = Arc::new(AtomicU32::new(0));
    let peak = Arc::new(AtomicU32::new(0));

    let active_clone = Arc::clone(&active);
    let peak_clone = Arc::clone(&peak);

    ctx.register_workflow(
        "global_conc_workflow",
        move |_ctx: WorkflowContext, _input: ()| {
            let active2 = Arc::clone(&active_clone);
            let peak2 = Arc::clone(&peak_clone);
            async move {
                let current = active2.fetch_add(1, Ordering::SeqCst) + 1;
                let mut p = peak2.load(Ordering::SeqCst);
                while current > p {
                    match peak2.compare_exchange(p, current, Ordering::SeqCst, Ordering::SeqCst) {
                        Ok(_) => break,
                        Err(actual) => p = actual,
                    }
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
                active2.fetch_sub(1, Ordering::SeqCst);
                Ok::<(), DuradxError>(())
            }
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    let mut handles = Vec::new();
    for _ in 0..4 {
        let h = ctx
            .run_workflow_typed::<(), ()>(
                "global_conc_workflow",
                (),
                &[WorkflowOption::WithQueue("global-conc-queue".to_string())],
            )
            .await
            .expect("enqueue failed");
        handles.push(h);
    }

    for mut h in handles {
        tokio::time::timeout(Duration::from_secs(60), h.get_result())
            .await
            .expect("global_conc_workflow timed out")
            .expect("global_conc_workflow error");
    }

    let peak_val = peak.load(Ordering::SeqCst);
    assert_eq!(
        peak_val, 1,
        "global_concurrency=1 must keep peak at 1, got {}",
        peak_val
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: global_concurrency=2 allows up to 2 concurrent executions
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_global_concurrency_two() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_global_conc_two";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-global-conc-two", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = WorkflowQueue::new("global-conc-two-queue").with_global_concurrency(2);
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    let active = Arc::new(AtomicU32::new(0));
    let peak = Arc::new(AtomicU32::new(0));

    let active_clone = Arc::clone(&active);
    let peak_clone = Arc::clone(&peak);

    ctx.register_workflow(
        "global_conc_two_workflow",
        move |_ctx: WorkflowContext, _input: ()| {
            let active2 = Arc::clone(&active_clone);
            let peak2 = Arc::clone(&peak_clone);
            async move {
                let current = active2.fetch_add(1, Ordering::SeqCst) + 1;
                let mut p = peak2.load(Ordering::SeqCst);
                while current > p {
                    match peak2.compare_exchange(p, current, Ordering::SeqCst, Ordering::SeqCst) {
                        Ok(_) => break,
                        Err(actual) => p = actual,
                    }
                }
                tokio::time::sleep(Duration::from_millis(150)).await;
                active2.fetch_sub(1, Ordering::SeqCst);
                Ok::<(), DuradxError>(())
            }
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    let mut handles = Vec::new();
    for _ in 0..6 {
        let h = ctx
            .run_workflow_typed::<(), ()>(
                "global_conc_two_workflow",
                (),
                &[WorkflowOption::WithQueue("global-conc-two-queue".to_string())],
            )
            .await
            .expect("enqueue failed");
        handles.push(h);
    }

    for mut h in handles {
        tokio::time::timeout(Duration::from_secs(60), h.get_result())
            .await
            .expect("global_conc_two_workflow timed out")
            .expect("global_conc_two_workflow error");
    }

    let peak_val = peak.load(Ordering::SeqCst);
    assert!(
        peak_val <= 2,
        "global_concurrency=2 must keep peak at most 2, got {}",
        peak_val
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: rate_limit throttles workflow starts per window
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_rate_limit_throttles_starts() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_rate_limit";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-rate-limit", schema)
        .await
        .expect("setup_context_no_launch returned None");

    // Allow 2 workflow starts per 500ms window
    let rate_limiter = RateLimiter {
        limit: 2,
        period: Duration::from_millis(500),
    };

    let queue = WorkflowQueue::new("rate-limit-queue").with_rate_limit(rate_limiter);
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    let start_times: Arc<std::sync::Mutex<Vec<Instant>>> =
        Arc::new(std::sync::Mutex::new(Vec::new()));
    let start_times_clone = Arc::clone(&start_times);

    ctx.register_workflow(
        "rate_limited_workflow",
        move |_ctx: WorkflowContext, _input: ()| {
            let times = Arc::clone(&start_times_clone);
            async move {
                times.lock().unwrap().push(Instant::now());
                Ok::<(), DuradxError>(())
            }
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    // Enqueue 4 workflows — with limit=2 per 500ms, they should be spread across >=2 windows
    let mut handles = Vec::new();
    for _ in 0..4 {
        let h = ctx
            .run_workflow_typed::<(), ()>(
                "rate_limited_workflow",
                (),
                &[WorkflowOption::WithQueue("rate-limit-queue".to_string())],
            )
            .await
            .expect("enqueue failed");
        handles.push(h);
    }

    let wall_start = Instant::now();

    for mut h in handles {
        tokio::time::timeout(Duration::from_secs(60), h.get_result())
            .await
            .expect("rate_limited_workflow timed out")
            .expect("rate_limited_workflow error");
    }

    let total_elapsed = wall_start.elapsed();

    // With limit=2 per 500ms and 4 workflows, we need at least 2 windows = >=500ms total
    assert!(
        total_elapsed >= Duration::from_millis(400),
        "rate limiting should have spread 4 workflows across multiple windows (took {:?})",
        total_elapsed
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: worker_concurrency and global_concurrency together
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_worker_and_global_concurrency_combined() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_combined_conc";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-combined-conc", schema)
        .await
        .expect("setup_context_no_launch returned None");

    // worker_concurrency=2, global_concurrency=2 — effective limit is min(2,2)=2
    let queue = WorkflowQueue::new("combined-conc-queue")
        .with_worker_concurrency(2)
        .with_global_concurrency(2);
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    let active = Arc::new(AtomicU32::new(0));
    let peak = Arc::new(AtomicU32::new(0));

    let active_clone = Arc::clone(&active);
    let peak_clone = Arc::clone(&peak);

    ctx.register_workflow(
        "combined_conc_workflow",
        move |_ctx: WorkflowContext, _input: ()| {
            let active2 = Arc::clone(&active_clone);
            let peak2 = Arc::clone(&peak_clone);
            async move {
                let current = active2.fetch_add(1, Ordering::SeqCst) + 1;
                let mut p = peak2.load(Ordering::SeqCst);
                while current > p {
                    match peak2.compare_exchange(p, current, Ordering::SeqCst, Ordering::SeqCst) {
                        Ok(_) => break,
                        Err(actual) => p = actual,
                    }
                }
                tokio::time::sleep(Duration::from_millis(120)).await;
                active2.fetch_sub(1, Ordering::SeqCst);
                Ok::<(), DuradxError>(())
            }
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    let mut handles = Vec::new();
    for _ in 0..6 {
        let h = ctx
            .run_workflow_typed::<(), ()>(
                "combined_conc_workflow",
                (),
                &[WorkflowOption::WithQueue("combined-conc-queue".to_string())],
            )
            .await
            .expect("enqueue failed");
        handles.push(h);
    }

    for mut h in handles {
        tokio::time::timeout(Duration::from_secs(60), h.get_result())
            .await
            .expect("combined_conc_workflow timed out")
            .expect("combined_conc_workflow error");
    }

    let peak_val = peak.load(Ordering::SeqCst);
    assert!(
        peak_val <= 2,
        "combined worker+global concurrency=2 must keep peak at most 2, got {}",
        peak_val
    );

    common::teardown_context(ctx).await;
}