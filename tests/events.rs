//! Integration test: set_event / get_event across workflows.
//!
//! Verifies:
//! - A workflow can publish a named event via set_event().
//! - Another workflow can retrieve it via get_event().
//! - get_event() returns None when no event is set within the timeout.
//! - Event value is stable across multiple reads.

mod common;

use std::time::Duration;

use duradx::error::Result;
use duradx::workflow::{WorkflowContext, WorkflowOption};

// ---------------------------------------------------------------------------
// Publisher workflow: sets an event key to a string value
// ---------------------------------------------------------------------------

async fn publisher_workflow(ctx: WorkflowContext, value: String) -> Result<()> {
    ctx.set_event("result-key", value).await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Waiter workflow: calls get_event on the publisher's workflow ID
// ---------------------------------------------------------------------------

async fn waiter_workflow(ctx: WorkflowContext, publisher_id: String) -> Result<Option<String>> {
    let val = ctx
        .get_event::<String>(&publisher_id, "result-key", Duration::from_secs(10))
        .await?;
    Ok(val)
}

// ---------------------------------------------------------------------------
// Helper: skip if DB not configured
// ---------------------------------------------------------------------------

fn require_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
}

// ---------------------------------------------------------------------------
// Test: publisher sets event, waiter receives it
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_set_event_get_event_roundtrip() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_events_roundtrip";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-events-roundtrip", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow("publisher_workflow", publisher_workflow, 0, None);
    ctx.register_workflow("waiter_workflow", waiter_workflow, 0, None);

    let publisher_id = "pub-wf-001".to_string();

    // Start waiter first — it will block until the event is set
    let mut waiter_handle = ctx
        .run_workflow_typed::<String, Option<String>>(
            "waiter_workflow",
            publisher_id.clone(),
            &[WorkflowOption::WithWorkflowID("wait-wf-001".to_string())],
        )
        .await
        .expect("start waiter failed");

    // Small delay so the waiter is definitely waiting
    tokio::time::sleep(Duration::from_millis(50)).await;

    // Now run the publisher
    let mut publisher_handle = ctx
        .run_workflow_typed::<String, ()>(
            "publisher_workflow",
            "event-payload-42".to_string(),
            &[WorkflowOption::WithWorkflowID(publisher_id)],
        )
        .await
        .expect("start publisher failed");

    // Wait for publisher to finish
    tokio::time::timeout(Duration::from_secs(10), publisher_handle.get_result())
        .await
        .expect("publisher timed out")
        .expect("publisher returned error");

    // Waiter should now have the event value
    let received = tokio::time::timeout(Duration::from_secs(10), waiter_handle.get_result())
        .await
        .expect("waiter timed out")
        .expect("waiter returned error");

    assert_eq!(
        received,
        Some("event-payload-42".to_string()),
        "get_event should return the value set by set_event"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: get_event returns None when nobody sets the event within timeout
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_get_event_timeout_when_not_set() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_events_timeout";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-events-timeout", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "short_wait_event",
        |ctx: WorkflowContext, target_id: String| async move {
            let val = ctx
                .get_event::<String>(&target_id, "missing-key", Duration::from_millis(300))
                .await?;
            Ok::<Option<String>, duradx::error::DuradxError>(val)
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<String, Option<String>>(
            "short_wait_event",
            "nonexistent-wf-id".to_string(),
            &[],
        )
        .await
        .expect("run failed");

    let result = tokio::time::timeout(Duration::from_secs(5), handle.get_result())
        .await
        .expect("test timed out")
        .expect("workflow returned error");

    assert!(
        result.is_none(),
        "get_event with no matching event should return None after timeout"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: event value is stable — second direct DB read returns same value
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_get_event_value_is_idempotent() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_events_idempotent";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-events-idempotent", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow("publisher_workflow", publisher_workflow, 0, None);

    let publisher_id = "pub-idem-001".to_string();

    // Run publisher to set the event
    let mut pub_handle = ctx
        .run_workflow_typed::<String, ()>(
            "publisher_workflow",
            "stable-value".to_string(),
            &[WorkflowOption::WithWorkflowID(publisher_id.clone())],
        )
        .await
        .expect("publisher start failed");

    tokio::time::timeout(Duration::from_secs(10), pub_handle.get_result())
        .await
        .expect("publisher timed out")
        .expect("publisher returned error");

    // Query the event directly from DB twice — value must be stable
    use duradx::db::queries::notification::GetEventInput;

    let first = ctx
        .system_db()
        .get_event(&GetEventInput {
            workflow_id: publisher_id.clone(),
            key: "result-key".to_string(),
        })
        .await
        .expect("first get_event failed");

    let second = ctx
        .system_db()
        .get_event(&GetEventInput {
            workflow_id: publisher_id.clone(),
            key: "result-key".to_string(),
        })
        .await
        .expect("second get_event failed");

    assert!(first.is_some(), "event must be present after set_event");
    assert_eq!(first, second, "event value must be stable across reads");

    common::teardown_context(ctx).await;
}