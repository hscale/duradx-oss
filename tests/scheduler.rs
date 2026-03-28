//! Integration test: scheduled workflows fire on cron schedule.
//!
//! Verifies:
//! - A workflow registered with schedule_workflow() fires when the cron fires.
//! - Rapid-fire cron (every second) triggers multiple executions.
//! - Unit tests: cron expression validation (valid and invalid expressions).

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use duradx::error::Result;
use duradx::scheduler::WorkflowScheduler;
use duradx::workflow::WorkflowContext;

fn require_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .filter(|s| !s.is_empty())
}

// ---------------------------------------------------------------------------
// Unit tests: cron expression parsing (no DB required)
// ---------------------------------------------------------------------------

#[test]
fn test_scheduler_valid_cron_expression() {
    let mut sched = WorkflowScheduler::new();
    // 7-field cron: every second — should not panic
    sched.register("my_workflow", "* * * * * * *");
    assert_eq!(sched.len(), 1);
}

#[test]
fn test_scheduler_multiple_registrations() {
    let mut sched = WorkflowScheduler::new();
    sched.register("workflow_a", "0 * * * * * *");
    sched.register("workflow_b", "0 0 * * * * *");
    assert_eq!(sched.len(), 2);
    assert!(sched.has_entries());
}

#[test]
fn test_scheduler_empty_has_no_entries() {
    let sched = WorkflowScheduler::new();
    assert_eq!(sched.len(), 0);
    assert!(!sched.has_entries());
}

#[test]
#[should_panic(expected = "Invalid cron expression")]
fn test_scheduler_invalid_cron_panics() {
    let mut sched = WorkflowScheduler::new();
    // 5-field expression is invalid (requires 7)
    sched.register("my_workflow", "not-a-cron");
}

// ---------------------------------------------------------------------------
// Scheduled target workflow
// ---------------------------------------------------------------------------

static SCHEDULED_RUN_COUNT: AtomicU32 = AtomicU32::new(0);

async fn scheduled_target_workflow(
    _ctx: WorkflowContext,
    _input: chrono::DateTime<chrono::Utc>,
) -> Result<()> {
    SCHEDULED_RUN_COUNT.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

// ---------------------------------------------------------------------------
// Integration test: workflow fires at least once within a short window
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_scheduled_workflow_fires() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("DURADX_TEST_DATABASE_URL not set — skipping scheduler integration test");
            return;
        }
    };

    let schema = "test_scheduler_fires";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-scheduler-fires", schema)
        .await
        .expect("setup_context_no_launch returned None");

    ctx.register_workflow(
        "scheduled_target_workflow",
        scheduled_target_workflow,
        0,
        None,
    );

    // Every second: "* * * * * * *" (7-field: sec min hour dom month dow year)
    ctx.schedule_workflow("scheduled_target_workflow", "* * * * * * *").await;

    ctx.launch().await.expect("launch failed");

    SCHEDULED_RUN_COUNT.store(0, Ordering::SeqCst);

    // Wait up to 5 seconds for at least one scheduled execution.
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        if SCHEDULED_RUN_COUNT.load(Ordering::SeqCst) >= 1 {
            break;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("scheduled workflow did not fire within 5 seconds");
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }

    let count = SCHEDULED_RUN_COUNT.load(Ordering::SeqCst);
    assert!(count >= 1, "scheduled workflow should have fired at least once, got {count}");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Integration test: workflow fires multiple times
// ---------------------------------------------------------------------------

static SCHEDULED_MULTI_COUNT: AtomicU32 = AtomicU32::new(0);

async fn scheduled_multi_workflow(
    _ctx: WorkflowContext,
    _input: chrono::DateTime<chrono::Utc>,
) -> Result<()> {
    SCHEDULED_MULTI_COUNT.fetch_add(1, Ordering::SeqCst);
    Ok(())
}

#[tokio::test]
async fn test_scheduled_workflow_fires_multiple_times() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("DURADX_TEST_DATABASE_URL not set — skipping scheduler integration test");
            return;
        }
    };

    let schema = "test_scheduler_multi";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context_no_launch("test-scheduler-multi", schema)
        .await
        .expect("setup_context_no_launch returned None");

    ctx.register_workflow(
        "scheduled_multi_workflow",
        scheduled_multi_workflow,
        0,
        None,
    );

    // Every second
    ctx.schedule_workflow("scheduled_multi_workflow", "* * * * * * *").await;

    ctx.launch().await.expect("launch failed");

    SCHEDULED_MULTI_COUNT.store(0, Ordering::SeqCst);

    // Wait 4 seconds — should get at least 2 fires.
    tokio::time::sleep(Duration::from_secs(4)).await;

    let count = SCHEDULED_MULTI_COUNT.load(Ordering::SeqCst);
    assert!(
        count >= 2,
        "scheduled workflow should have fired at least 2 times in 4 seconds, got {count}"
    );

    common::teardown_context(ctx).await;
}