//! Integration test: send/recv communication between two workflows.
//!
//! Verifies that workflow A can send a message to workflow B,
//! and workflow B receives it via recv(). Also tests recv timeout.

mod common;

use std::time::Duration;

use duradx::error::Result;
use duradx::workflow::{WorkflowContext, WorkflowOption};

const TOPIC: &str = "test-topic";

// ---------------------------------------------------------------------------
// Receiver workflow: waits for a message on TOPIC
// ---------------------------------------------------------------------------

async fn receiver_workflow(ctx: WorkflowContext, _input: ()) -> Result<String> {
    let msg: Option<String> = ctx
        .recv::<String>(TOPIC, Duration::from_secs(10))
        .await?;
    Ok(msg.unwrap_or_else(|| "no-message".to_string()))
}

// ---------------------------------------------------------------------------
// Sender workflow: sends a message to a target workflow
// ---------------------------------------------------------------------------

async fn sender_workflow(ctx: WorkflowContext, target_id: String) -> Result<()> {
    // Small delay to ensure receiver is waiting
    tokio::time::sleep(Duration::from_millis(50)).await;
    ctx.send::<String>(&target_id, "hello-from-sender".to_string(), TOPIC)
        .await?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Test: send/recv roundtrip between two workflows
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_send_recv_between_workflows() {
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

    let schema = "test_comm_sendrecv";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-send-recv", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow("receiver_workflow", receiver_workflow, 0, None);
    ctx.register_workflow("sender_workflow", sender_workflow, 0, None);

    let receiver_id = "recv-wf-001".to_string();

    // Start receiver first — it will block waiting for a message
    let mut receiver_handle = ctx
        .run_workflow_typed::<(), String>(
            "receiver_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(receiver_id.clone())],
        )
        .await
        .expect("start receiver failed");

    // Start sender, passing receiver's ID as input
    let mut sender_handle = ctx
        .run_workflow_typed::<String, ()>(
            "sender_workflow",
            receiver_id,
            &[WorkflowOption::WithWorkflowID("send-wf-001".to_string())],
        )
        .await
        .expect("start sender failed");

    // Wait for sender to complete first
    tokio::time::timeout(Duration::from_secs(10), sender_handle.get_result())
        .await
        .expect("sender timed out")
        .expect("sender returned error");

    // Receiver should have gotten the message
    let received = tokio::time::timeout(Duration::from_secs(10), receiver_handle.get_result())
        .await
        .expect("receiver timed out")
        .expect("receiver returned error");

    assert_eq!(received, "hello-from-sender");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: recv returns None when no sender arrives within the timeout
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_recv_timeout_when_no_sender() {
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

    let schema = "test_comm_recv_timeout";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-recv-timeout", schema)
        .await
        .expect("setup_context returned None");

    ctx.register_workflow(
        "short_wait_receiver",
        |ctx: WorkflowContext, _: ()| async move {
            // Very short timeout — no sender will arrive
            let msg: Option<String> = ctx
                .recv::<String>("no-sender-topic", Duration::from_millis(300))
                .await?;
            Ok::<Option<String>, duradx::error::DuradxError>(msg)
        },
        0,
        None,
    );

    let mut handle = ctx
        .run_workflow_typed::<(), Option<String>>("short_wait_receiver", (), &[])
        .await
        .expect("run failed");

    let result = tokio::time::timeout(Duration::from_secs(5), handle.get_result())
        .await
        .expect("test timed out")
        .expect("workflow returned error");

    assert!(result.is_none(), "recv with no sender should return None after timeout");

    common::teardown_context(ctx).await;
}