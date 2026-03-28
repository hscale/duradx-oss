//! Integration test: debouncer coalesces rapid calls.
//!
//! Verifies:
//! - Multiple debounce() calls with the same key within a delay window result
//!   in exactly one target workflow execution.
//! - The target workflow receives the input from the last debounce() call.
//! - Different debounce keys run independently.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;
use std::time::Duration;

use duradx::debouncer::Debouncer;
use duradx::error::{DuradxError, Result};
use duradx::workflow::{WorkflowContext, WorkflowOption};

fn require_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .filter(|s| !s.is_empty())
}

// ---------------------------------------------------------------------------
// Target workflow: records how many times it ran and returns its input
// ---------------------------------------------------------------------------

static DEBOUNCE_RUN_COUNT: AtomicU32 = AtomicU32::new(0);

async fn debounce_target_workflow(_ctx: WorkflowContext, input: String) -> Result<String> {
    DEBOUNCE_RUN_COUNT.fetch_add(1, Ordering::SeqCst);
    Ok(input)
}

// ---------------------------------------------------------------------------
// Test: rapid debounce calls collapse into one execution
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_debouncer_coalesces_calls() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("DURADX_TEST_DATABASE_URL not set — skipping debouncer test");
            return;
        }
    };

    let schema = "test_debouncer_coalesce";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-debouncer-coalesce", schema)
        .await
        .expect("setup_context_no_launch returned None");

    ctx.register_workflow(
        "debounce_target_workflow",
        debounce_target_workflow,
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    DEBOUNCE_RUN_COUNT.store(0, Ordering::SeqCst);

    let debouncer = Debouncer::new("debounce_target_workflow", Some(Duration::from_secs(5)));
    let delay = Duration::from_millis(300);
    let key = "coalesce-key-1";
    let opts: &[WorkflowOption] = &[];

    // Fire 3 rapid calls — all should collapse into one.
    let _h1 = debouncer
        .debounce(&ctx, key, delay, &"input-1".to_string(), opts)
        .await
        .expect("debounce call 1 failed");

    tokio::time::sleep(Duration::from_millis(50)).await;

    let _h2 = debouncer
        .debounce(&ctx, key, delay, &"input-2".to_string(), opts)
        .await
        .expect("debounce call 2 failed");

    tokio::time::sleep(Duration::from_millis(50)).await;

    let mut h3 = debouncer
        .debounce(&ctx, key, delay, &"input-3".to_string(), opts)
        .await
        .expect("debounce call 3 failed");

    // Wait for the debouncer to fire (delay + executor pickup time).
    let raw = tokio::time::timeout(Duration::from_secs(10), h3.get_result_raw())
        .await
        .expect("debouncer target timed out")
        .expect("debouncer target error");

    let result: String = duradx::serialization::decode(
        &raw.expect("no output from target workflow"),
    )
    .expect("decode failed");

    // The last input wins.
    assert_eq!(result, "input-3", "debouncer should use the last input");

    // The target ran exactly once across all three debounce calls.
    let run_count = DEBOUNCE_RUN_COUNT.load(Ordering::SeqCst);
    assert_eq!(run_count, 1, "target workflow should run exactly once, ran {run_count} times");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: different debounce keys run independently
// ---------------------------------------------------------------------------

static DEBOUNCE_MULTI_KEY_COUNT: AtomicU32 = AtomicU32::new(0);

async fn debounce_multi_key_workflow(_ctx: WorkflowContext, input: String) -> Result<String> {
    DEBOUNCE_MULTI_KEY_COUNT.fetch_add(1, Ordering::SeqCst);
    Ok(input)
}

#[tokio::test]
async fn test_debouncer_different_keys_independent() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("DURADX_TEST_DATABASE_URL not set — skipping debouncer test");
            return;
        }
    };

    let schema = "test_debouncer_multi_key";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-debouncer-multi-key", schema)
        .await
        .expect("setup_context_no_launch returned None");

    ctx.register_workflow(
        "debounce_multi_key_workflow",
        debounce_multi_key_workflow,
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    DEBOUNCE_MULTI_KEY_COUNT.store(0, Ordering::SeqCst);

    let debouncer = Debouncer::new("debounce_multi_key_workflow", Some(Duration::from_secs(5)));
    let delay = Duration::from_millis(300);
    let opts: &[WorkflowOption] = &[];

    // Two distinct keys — each should fire once.
    let mut ha = debouncer
        .debounce(&ctx, "key-a", delay, &"value-a".to_string(), opts)
        .await
        .expect("debounce key-a failed");

    let mut hb = debouncer
        .debounce(&ctx, "key-b", delay, &"value-b".to_string(), opts)
        .await
        .expect("debounce key-b failed");

    let raw_a = tokio::time::timeout(Duration::from_secs(10), ha.get_result_raw())
        .await
        .expect("key-a timed out")
        .expect("key-a error");

    let raw_b = tokio::time::timeout(Duration::from_secs(10), hb.get_result_raw())
        .await
        .expect("key-b timed out")
        .expect("key-b error");

    let result_a: String = duradx::serialization::decode(
        &raw_a.expect("no output key-a"),
    )
    .expect("decode a");

    let result_b: String = duradx::serialization::decode(
        &raw_b.expect("no output key-b"),
    )
    .expect("decode b");

    assert_eq!(result_a, "value-a");
    assert_eq!(result_b, "value-b");

    // Both keys fired independently — 2 executions total.
    let total = DEBOUNCE_MULTI_KEY_COUNT.load(Ordering::SeqCst);
    assert_eq!(total, 2, "each key should trigger one execution, got {total}");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: debounce with no coalescing (single call) still fires
// ---------------------------------------------------------------------------

async fn debounce_single_call_workflow(_ctx: WorkflowContext, input: u32) -> Result<u32> {
    Ok(input * 2)
}

#[tokio::test]
async fn test_debouncer_single_call_fires() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("DURADX_TEST_DATABASE_URL not set — skipping debouncer test");
            return;
        }
    };

    let schema = "test_debouncer_single";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-debouncer-single", schema)
        .await
        .expect("setup_context_no_launch returned None");

    ctx.register_workflow(
        "debounce_single_call_workflow",
        debounce_single_call_workflow,
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    let debouncer = Debouncer::new("debounce_single_call_workflow", Some(Duration::from_secs(5)));
    let delay = Duration::from_millis(200);
    let opts: &[WorkflowOption] = &[];

    let mut handle = debouncer
        .debounce(&ctx, "single-fire-key", delay, &21u32, opts)
        .await
        .expect("debounce failed");

    let raw = tokio::time::timeout(Duration::from_secs(10), handle.get_result_raw())
        .await
        .expect("debouncer single call timed out")
        .expect("debouncer single call error");

    let result: u32 = duradx::serialization::decode(
        &raw.expect("no output"),
    )
    .expect("decode failed");

    assert_eq!(result, 42, "21 * 2 should be 42, got {result}");

    common::teardown_context(ctx).await;
}