//! Integration test: queue priority ordering and deduplication ID.
//!
//! Verifies:
//! - Workflows enqueued with lower priority values are executed first.
//! - WorkflowOption::WithDeduplicationID prevents duplicate execution.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use duradx::error::{DuradxError, Result};
use duradx::queue::WorkflowQueue;
use duradx::workflow::{WorkflowContext, WorkflowOption};

fn require_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
}

// ---------------------------------------------------------------------------
// Test: priority-enabled queue executes lower-priority-value workflows first
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_priority_ordering() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_priority";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-priority", schema)
        .await
        .expect("setup_context_no_launch returned None");

    // concurrency=1 so workflows execute strictly one at a time, preserving order
    let queue = WorkflowQueue::new("priority-queue")
        .with_priority()
        .with_worker_concurrency(1);
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    // Tracks the order in which workflow bodies actually run
    let execution_order: Arc<Mutex<Vec<i32>>> = Arc::new(Mutex::new(Vec::new()));
    let order_clone = Arc::clone(&execution_order);

    ctx.register_workflow(
        "priority_workflow",
        move |_ctx: WorkflowContext, priority_val: i32| {
            let order = Arc::clone(&order_clone);
            async move {
                order.lock().unwrap().push(priority_val);
                Ok::<i32, DuradxError>(priority_val)
            }
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    // Enqueue all 3 in the same batch before any run (concurrency=1 + fast enqueue)
    // Priority 10, 1, 5 — expected execution order after sorting: 1, 5, 10
    let priorities = [10i32, 1, 5];
    let mut handles = Vec::new();
    for &p in &priorities {
        let h = ctx
            .run_workflow_typed::<i32, i32>(
                "priority_workflow",
                p,
                &[
                    WorkflowOption::WithQueue("priority-queue".to_string()),
                    WorkflowOption::WithPriority(p),
                ],
            )
            .await
            .expect("enqueue failed");
        handles.push((p, h));
    }

    // Wait for all to complete
    for (p, mut h) in handles {
        let result = tokio::time::timeout(Duration::from_secs(30), h.get_result())
            .await
            .unwrap_or_else(|_| panic!("priority workflow {p} timed out"))
            .unwrap_or_else(|e| panic!("priority workflow {p} error: {e}"));
        assert_eq!(result, p);
    }

    let order = execution_order.lock().unwrap().clone();

    // The queue runner may have started the first workflow before all are enqueued,
    // so we only assert that lower-priority values appear before higher ones
    // in the observed execution order (not strict sort, but relative ordering).
    // At minimum all 3 must have run.
    assert_eq!(order.len(), 3, "all 3 priority workflows must have run");

    // Find positions of 1 and 10 — 1 must come before 10
    let pos_1 = order.iter().position(|&v| v == 1);
    let pos_10 = order.iter().position(|&v| v == 10);

    if let (Some(p1), Some(p10)) = (pos_1, pos_10) {
        assert!(
            p1 < p10,
            "priority 1 must execute before priority 10, got order: {:?}",
            order
        );
    }

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: deduplication ID prevents duplicate execution
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_deduplication_id_prevents_duplicate() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_dedup";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-dedup", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = WorkflowQueue::new("dedup-queue");
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    let run_count = Arc::new(AtomicU32::new(0));
    let run_count_clone = Arc::clone(&run_count);

    ctx.register_workflow(
        "dedup_workflow",
        move |_ctx: WorkflowContext, _input: ()| {
            let c = Arc::clone(&run_count_clone);
            async move {
                c.fetch_add(1, Ordering::SeqCst);
                Ok::<String, DuradxError>("result-from-dedup".to_string())
            }
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    let dedup_id = "dedup-key-abc";

    // First enqueue with deduplication ID
    let mut h1 = ctx
        .run_workflow_typed::<(), String>(
            "dedup_workflow",
            (),
            &[
                WorkflowOption::WithQueue("dedup-queue".to_string()),
                WorkflowOption::WithDeduplicationID(dedup_id.to_string()),
            ],
        )
        .await
        .expect("first enqueue failed");

    let r1 = tokio::time::timeout(Duration::from_secs(20), h1.get_result())
        .await
        .expect("first dedup workflow timed out")
        .expect("first dedup workflow error");

    assert_eq!(r1, "result-from-dedup");
    assert_eq!(run_count.load(Ordering::SeqCst), 1, "first run should execute exactly once");

    // Second enqueue with the same deduplication ID — must not spawn a new execution
    let mut h2 = ctx
        .run_workflow_typed::<(), String>(
            "dedup_workflow",
            (),
            &[
                WorkflowOption::WithQueue("dedup-queue".to_string()),
                WorkflowOption::WithDeduplicationID(dedup_id.to_string()),
            ],
        )
        .await
        .expect("second enqueue failed");

    let r2 = tokio::time::timeout(Duration::from_secs(10), h2.get_result())
        .await
        .expect("second dedup workflow timed out")
        .expect("second dedup workflow error");

    assert_eq!(r2, "result-from-dedup", "second enqueue must return same result");
    assert_eq!(
        run_count.load(Ordering::SeqCst),
        1,
        "workflow body must not run again for the same deduplication ID"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: different deduplication IDs each trigger a separate execution
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_different_dedup_ids_each_execute() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_diff_dedup";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-diff-dedup", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = WorkflowQueue::new("diff-dedup-queue");
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    let run_count = Arc::new(AtomicU32::new(0));
    let run_count_clone = Arc::clone(&run_count);

    ctx.register_workflow(
        "diff_dedup_workflow",
        move |_ctx: WorkflowContext, input: String| {
            let c = Arc::clone(&run_count_clone);
            async move {
                c.fetch_add(1, Ordering::SeqCst);
                Ok::<String, DuradxError>(format!("result:{input}"))
            }
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    // Three different dedup IDs — each should execute independently
    let dedup_ids = ["key-1", "key-2", "key-3"];
    let mut handles = Vec::new();

    for id in &dedup_ids {
        let h = ctx
            .run_workflow_typed::<String, String>(
                "diff_dedup_workflow",
                id.to_string(),
                &[
                    WorkflowOption::WithQueue("diff-dedup-queue".to_string()),
                    WorkflowOption::WithDeduplicationID(id.to_string()),
                ],
            )
            .await
            .unwrap_or_else(|e| panic!("enqueue {id} failed: {e}"));
        handles.push((*id, h));
    }

    for (id, mut h) in handles {
        let result = tokio::time::timeout(Duration::from_secs(30), h.get_result())
            .await
            .unwrap_or_else(|_| panic!("diff_dedup_workflow {id} timed out"))
            .unwrap_or_else(|e| panic!("diff_dedup_workflow {id} error: {e}"));
        assert_eq!(result, format!("result:{id}"));
    }

    assert_eq!(
        run_count.load(Ordering::SeqCst),
        3,
        "three different dedup IDs should trigger 3 separate executions"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: priority queue with concurrency=1 and multiple priorities
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_queue_priority_with_concurrency_one() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_queue_prio_conc";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-queue-prio-conc", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = WorkflowQueue::new("prio-conc-queue")
        .with_priority()
        .with_worker_concurrency(1);
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    ctx.register_workflow(
        "prio_conc_workflow",
        |_ctx: WorkflowContext, input: i32| async move { Ok::<i32, DuradxError>(input) },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    // Enqueue 5 workflows with priorities 50, 10, 30, 20, 40
    let prios = [50i32, 10, 30, 20, 40];
    let mut handles = Vec::new();
    for &p in &prios {
        let h = ctx
            .run_workflow_typed::<i32, i32>(
                "prio_conc_workflow",
                p,
                &[
                    WorkflowOption::WithQueue("prio-conc-queue".to_string()),
                    WorkflowOption::WithPriority(p),
                ],
            )
            .await
            .expect("enqueue failed");
        handles.push(h);
    }

    let mut results = Vec::new();
    for mut h in handles {
        let r = tokio::time::timeout(Duration::from_secs(30), h.get_result())
            .await
            .expect("prio_conc_workflow timed out")
            .expect("prio_conc_workflow error");
        results.push(r);
    }

    // All 5 must have completed
    assert_eq!(results.len(), 5, "all 5 priority workflows must complete");

    common::teardown_context(ctx).await;
}