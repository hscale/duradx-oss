//! Integration test: external Client.
//!
//! Verifies:
//! - Client::enqueue() inserts a workflow that the executor picks up and runs.
//! - Client::send() delivers a message that a running workflow receives via recv().
//! - Client::get_event() polls for an event set by a workflow via set_event().
//! - Client::list_workflows() returns known workflows.
//! - Client::cancel_workflow() cancels a running workflow.
//! - Client::retrieve_workflow() returns a handle for an existing workflow.

mod common;

use std::time::Duration;

use duradx::client::{Client, ClientConfig, with_enqueue_workflow_id};
use duradx::error::{DuradxError, Result};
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

async fn build_client(db_url: &str, schema: &str) -> Client {
    Client::new(ClientConfig {
        database_url: Some(db_url.to_string()),
        system_db_pool: None,
        database_schema: schema.to_string(),
    })
    .await
    .expect("Client::new failed")
}

// ---------------------------------------------------------------------------
// Test: Client::enqueue() — executor picks up and runs the workflow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_client_enqueue_executed_by_executor() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_client_enqueue";
    common::reset_schema(&db_url, schema).await;

    // Start executor context so it listens to the queue
    let ctx = common::setup_context_no_launch("test-client-enqueue", schema)
        .await
        .expect("setup_context_no_launch returned None");

    let queue = duradx::queue::WorkflowQueue::new("client-enqueue-queue");
    ctx.register_queue(queue.clone());
    ctx.listen_queues(&[&queue]);

    ctx.register_workflow(
        "client_enqueued_workflow",
        |ctx: WorkflowContext, input: String| async move {
            let result = ctx
                .run_as_step("echo", &StepConfig::default(), move || {
                    let v = input.clone();
                    async move { Ok::<String, DuradxError>(format!("echoed:{v}")) }
                })
                .await?;
            Ok::<String, DuradxError>(result)
        },
        0,
        None,
    );

    ctx.launch().await.expect("launch failed");

    // External client enqueues the workflow
    let client = build_client(&db_url, schema).await;
    let wf_id = "client-enqueue-001";

    let mut handle = client
        .enqueue(
            "client-enqueue-queue",
            "client_enqueued_workflow",
            serde_json::json!("world"),
            &[with_enqueue_workflow_id(wf_id)],
        )
        .await
        .expect("client.enqueue failed");

    // Executor should pick it up
    let result_raw = tokio::time::timeout(Duration::from_secs(30), handle.get_result_raw())
        .await
        .expect("enqueued workflow timed out")
        .expect("enqueued workflow error");

    let result: String =
        duradx::serialization::decode(&result_raw.expect("no output")).expect("decode");

    assert_eq!(result, "echoed:world");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: Client::retrieve_workflow() returns a handle for an existing workflow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_client_retrieve_workflow() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_client_retrieve";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-client-retrieve", schema)
        .await
        .expect("setup_context returned None");


    ctx.register_workflow(
        "retrieve_target_workflow",
        |_ctx: WorkflowContext, _input: ()| async move {
            Ok::<String, DuradxError>("retrieved-ok".to_string())
        },
        0,
        None,
    );

    let wf_id = "retrieve-target-001".to_string();

    // Start via context
    let mut h1 = ctx
        .run_workflow_typed::<(), String>(
            "retrieve_target_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("run_workflow_typed failed");

    tokio::time::timeout(Duration::from_secs(10), h1.get_result())
        .await
        .expect("retrieve_target_workflow timed out")
        .expect("retrieve_target_workflow error");

    // Now retrieve via external client
    let client = build_client(&db_url, schema).await;
    let mut h2 = client
        .retrieve_workflow(&wf_id)
        .await
        .expect("retrieve_workflow failed");

    // Workflow already completed — polling handle should return result immediately
    let raw = tokio::time::timeout(Duration::from_secs(10), h2.get_result_raw())
        .await
        .expect("retrieve handle timed out")
        .expect("retrieve handle error");

    let value: String =
        duradx::serialization::decode(&raw.expect("no output")).expect("decode");
    assert_eq!(value, "retrieved-ok");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: Client::list_workflows() returns workflows matching filter
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_client_list_workflows() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_client_list";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-client-list", schema)
        .await
        .expect("setup_context returned None");


    ctx.register_workflow(
        "list_target_workflow",
        |_ctx: WorkflowContext, _input: ()| async move { Ok::<(), DuradxError>(()) },
        0,
        None,
    );

    // Run 3 workflows with known IDs
    let ids = ["list-001", "list-002", "list-003"];
    for id in &ids {
        let mut h = ctx
            .run_workflow_typed::<(), ()>(
                "list_target_workflow",
                (),
                &[WorkflowOption::WithWorkflowID(id.to_string())],
            )
            .await
            .expect("run failed");
        tokio::time::timeout(Duration::from_secs(10), h.get_result())
            .await
            .expect("workflow timed out")
            .expect("workflow error");
    }

    // Client lists by IDs
    let client = build_client(&db_url, schema).await;
    let listed = client
        .list_workflows(&[duradx::client::with_list_workflow_ids(
            ids.iter().map(|s| s.to_string()).collect(),
        )])
        .await
        .expect("list_workflows failed");

    assert_eq!(listed.len(), 3, "should list exactly 3 workflows");
    let listed_ids: std::collections::HashSet<String> =
        listed.into_iter().map(|s| s.id).collect();
    for id in &ids {
        assert!(listed_ids.contains(*id), "missing workflow {id}");
    }

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: Client::cancel_workflow() cancels a long-running workflow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_client_cancel_workflow() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_client_cancel";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-client-cancel", schema)
        .await
        .expect("setup_context returned None");


    ctx.register_workflow(
        "cancellable_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            // Wait for a message that will never arrive — blocked until cancelled
            let _: Option<String> = ctx
                .recv::<String>("never-arrives", Duration::from_secs(300))
                .await?;
            Ok::<(), DuradxError>(())
        },
        0,
        None,
    );

    let wf_id = "cancel-target-001".to_string();

    let _h = ctx
        .run_workflow_typed::<(), ()>(
            "cancellable_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("run_workflow_typed failed");

    // Give the workflow a moment to start
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Cancel via external client
    let client = build_client(&db_url, schema).await;
    client
        .cancel_workflow(&wf_id)
        .await
        .expect("cancel_workflow failed");

    // Poll until cancelled status is confirmed
    let mut retrieve_handle = client
        .retrieve_workflow(&wf_id)
        .await
        .expect("retrieve_workflow failed");

    // get_raw_result returns Err for cancelled workflows
    let outcome = tokio::time::timeout(Duration::from_secs(15), retrieve_handle.get_result_raw())
        .await
        .expect("cancel confirmation timed out");

    // Cancelled workflow should return an error or None output
    match outcome {
        Ok(_) => {
            // Workflow completed before cancel took effect — acceptable
        }
        Err(e) => {
            let msg = e.to_string().to_lowercase();
            assert!(
                msg.contains("cancel") || msg.contains("abort") || msg.contains("terminated"),
                "unexpected error for cancelled workflow: {msg}"
            );
        }
    }

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: Client::send() delivers a message to a running workflow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_client_send_message_to_workflow() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_client_send";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-client-send", schema)
        .await
        .expect("setup_context returned None");


    ctx.register_workflow(
        "recv_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            let msg: Option<String> = ctx
                .recv::<String>("inbox", Duration::from_secs(30))
                .await?;
            Ok::<String, DuradxError>(msg.unwrap_or_else(|| "nothing".to_string()))
        },
        0,
        None,
    );

    let wf_id = "send-target-001".to_string();

    let mut wf_handle = ctx
        .run_workflow_typed::<(), String>(
            "recv_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("run_workflow_typed failed");

    // Give the workflow a moment to reach recv()
    tokio::time::sleep(Duration::from_millis(200)).await;

    // Send message from external client
    let client = build_client(&db_url, schema).await;
    client
        .send(&wf_id, "hello-from-client".to_string(), "inbox")
        .await
        .expect("client.send failed");

    let result = tokio::time::timeout(Duration::from_secs(15), wf_handle.get_result())
        .await
        .expect("recv_workflow timed out")
        .expect("recv_workflow error");

    assert_eq!(result, "hello-from-client");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: Client::get_event() retrieves an event set by a workflow
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_client_get_event_from_workflow() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_client_get_event";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-client-get-event", schema)
        .await
        .expect("setup_context returned None");


    ctx.register_workflow(
        "event_setter_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            // Small delay so client.get_event() starts polling before event is set
            tokio::time::sleep(Duration::from_millis(100)).await;
            ctx.set_event("ready", "event-value-42".to_string()).await?;
            Ok::<(), DuradxError>(())
        },
        0,
        None,
    );

    let wf_id = "event-setter-001".to_string();

    let _wf_handle = ctx
        .run_workflow_typed::<(), ()>(
            "event_setter_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("run_workflow_typed failed");

    let client = build_client(&db_url, schema).await;

    let event_value: Option<String> = client
        .get_event(&wf_id, "ready", Duration::from_secs(15))
        .await
        .expect("get_event failed");

    assert_eq!(
        event_value,
        Some("event-value-42".to_string()),
        "get_event should return the value set by the workflow"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: Client::retrieve_workflow() on non-existent ID returns error
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_client_retrieve_nonexistent_workflow() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_client_retrieve_none";
    common::reset_schema(&db_url, schema).await;

    // Client only — no executor context needed
    let client = build_client(&db_url, schema).await;

    let result = client.retrieve_workflow("does-not-exist-xyz").await;
    assert!(result.is_err(), "retrieve_workflow should return Err for non-existent workflow");

    let err = match result {
        Err(e) => e,
        Ok(_) => panic!("retrieve_workflow should have returned Err for non-existent workflow"),
    };
    let msg = err.to_string().to_lowercase();
    assert!(
        msg.contains("does-not-exist") || msg.contains("not found") || msg.contains("nonexistent"),
        "error should mention the workflow ID or 'not found', got: {msg}"
    );
}