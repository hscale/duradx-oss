//! Integration test: queue enqueue, dequeue, worker concurrency limit.
//!
//! Verifies:
//! - A workflow enqueued into a queue is picked up and executed by the runner.
//! - worker_concurrency limits simultaneous executions from a single worker.
//! - Multiple workflows enqueued into the same queue all complete.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use duradx::error::{DuradxError, Result};
use duradx::queue::WorkflowQueue;
use duradx::step::StepConfig;
use duradx::workflow::{WorkflowContext, WorkflowOption};

fn require_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
}

// ---------------------------------------------------------------------------
// Test: enqueue a single workflow into a queue and verify it completes
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_single_workflow_completes() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_single";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-single", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = WorkflowQueue::new("basic-queue");
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    ctx.register_workflow(
        "queued_workflow",
        |ctx: WorkflowContext, input: String| async move {
            let result = ctx
                .run_as_step("echo-step", &StepConfig::default(), move || {
                    let v = input.clone();
                    async move { Ok::<String, DuradxError>(format!("processed:{v}")) }
                })
                .await?;
            Ok::<String, DuradxError>(result)
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    let mut handle = ctx
        .run_workflow_typed::<String, String>(
            "queued_workflow",
            "hello".to_string(),
            &[WorkflowOption::WithQueue("basic-queue".to_string())],
        )
        .await
        .expect("enqueue failed");

    let result = tokio::time::timeout(Duration::from_secs(20), handle.get_result())
        .await
        .expect("queued workflow timed out")
        .expect("queued workflow error");

    assert_eq!(result, "processed:hello");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: multiple workflows enqueued all complete
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_multiple_workflows_all_complete() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_multiple";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-multiple", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = WorkflowQueue::new("multi-queue");
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    ctx.register_workflow(
        "multi_queued_workflow",
        |_ctx: WorkflowContext, n: i32| async move { Ok::<i32, DuradxError>(n * 2) },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    let n = 5;
    let mut handles = Vec::with_capacity(n);
    for i in 0..n as i32 {
        let h = ctx
            .run_workflow_typed::<i32, i32>(
                "multi_queued_workflow",
                i,
                &[WorkflowOption::WithQueue("multi-queue".to_string())],
            )
            .await
            .expect("enqueue failed");
        handles.push((i, h));
    }

    for (i, mut h) in handles {
        let result = tokio::time::timeout(Duration::from_secs(30), h.get_result())
            .await
            .unwrap_or_else(|_| panic!("workflow {i} timed out"))
            .unwrap_or_else(|e| panic!("workflow {i} returned error: {e}"));
        assert_eq!(result, i * 2, "workflow {i}: expected {}, got {}", i * 2, result);
    }

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: worker_concurrency=1 enforces sequential execution
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_worker_concurrency_limit() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_concurrency";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-concurrency", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = WorkflowQueue::new("concurrency-queue").with_worker_concurrency(1);
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    let active = Arc::new(AtomicU32::new(0));
    let peak = Arc::new(AtomicU32::new(0));

    let active_clone = Arc::clone(&active);
    let peak_clone = Arc::clone(&peak);

    ctx.register_workflow(
        "slow_workflow",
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
                tokio::time::sleep(Duration::from_millis(80)).await;
                active2.fetch_sub(1, Ordering::SeqCst);
                Ok::<(), DuradxError>(())
            }
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    let mut handles = Vec::new();
    for _ in 0..3 {
        let h = ctx
            .run_workflow_typed::<(), ()>(
                "slow_workflow",
                (),
                &[WorkflowOption::WithQueue("concurrency-queue".to_string())],
            )
            .await
            .expect("enqueue failed");
        handles.push(h);
    }

    for mut h in handles {
        tokio::time::timeout(Duration::from_secs(30), h.get_result())
            .await
            .expect("slow_workflow timed out")
            .expect("slow_workflow error");
    }

    let peak_concurrency = peak.load(Ordering::SeqCst);
    assert_eq!(
        peak_concurrency, 1,
        "with worker_concurrency=1, peak concurrent executions must be 1, got {}",
        peak_concurrency
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: queue deduplication via WithWorkflowID — same ID enqueued twice
//       resolves to the same result
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_deduplication_by_workflow_id() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_dedup_id";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-dedup-id", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = WorkflowQueue::new("dedup-id-queue");
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    let run_count = Arc::new(AtomicU32::new(0));
    let run_count_clone = Arc::clone(&run_count);

    ctx.register_workflow(
        "dedup_id_workflow",
        move |_ctx: WorkflowContext, _input: ()| {
            let c = Arc::clone(&run_count_clone);
            async move {
                c.fetch_add(1, Ordering::SeqCst);
                Ok::<u32, DuradxError>(42)
            }
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    let wf_id = "dedup-id-001".to_string();

    let mut h1 = ctx
        .run_workflow_typed::<(), u32>(
            "dedup_id_workflow",
            (),
            &[
                WorkflowOption::WithQueue("dedup-id-queue".to_string()),
                WorkflowOption::WithWorkflowID(wf_id.clone()),
            ],
        )
        .await
        .expect("first enqueue failed");

    let r1 = tokio::time::timeout(Duration::from_secs(20), h1.get_result())
        .await
        .expect("first dedup workflow timed out")
        .expect("first dedup workflow error");

    assert_eq!(r1, 42);

    // Second enqueue with same ID — should return existing result
    let mut h2 = ctx
        .run_workflow_typed::<(), u32>(
            "dedup_id_workflow",
            (),
            &[
                WorkflowOption::WithQueue("dedup-id-queue".to_string()),
                WorkflowOption::WithWorkflowID(wf_id),
            ],
        )
        .await
        .expect("second enqueue failed");

    let r2 = tokio::time::timeout(Duration::from_secs(10), h2.get_result())
        .await
        .expect("second dedup workflow timed out")
        .expect("second dedup workflow error");

    assert_eq!(r2, 42, "same workflow ID must return same result");
    assert_eq!(
        run_count.load(Ordering::SeqCst),
        1,
        "workflow body must execute only once for the same workflow ID"
    );

    common::teardown_context(ctx).await;
}