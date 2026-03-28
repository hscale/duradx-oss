//! Integration test: stream write, read, close, read_stream_async.
//!
//! Verifies:
//! - write_stream() appends values to a named stream.
//! - read_stream() returns all written values in order.
//! - close_stream() marks the stream as closed.
//! - read_stream_async() yields values via a tokio mpsc channel.

mod common;

use std::time::Duration;

use duradx::error::{DuradxError, Result};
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
// Test: write multiple values then read them back in order
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_stream_write_then_read_all() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_stream_write_read";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-stream-write-read", schema)
        .await
        .expect("setup_context returned None");

    // Writer workflow
    ctx.register_workflow(
        "stream_writer_workflow",
        |ctx: WorkflowContext, _input: ()| async move {
            ctx.write_stream("my-stream", "value-1".to_string()).await?;
            ctx.write_stream("my-stream", "value-2".to_string()).await?;
            ctx.write_stream("my-stream", "value-3".to_string()).await?;
            ctx.close_stream("my-stream").await?;
            Ok::<(), DuradxError>(())
        },
        0,
        None,
    );

    let wf_id = "stream-writer-001".to_string();

    let mut write_handle = ctx
        .run_workflow_typed::<(), ()>(
            "stream_writer_workflow",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("run writer workflow failed");

    tokio::time::timeout(Duration::from_secs(10), write_handle.get_result())
        .await
        .expect("writer workflow timed out")
        .expect("writer workflow returned error");

    // Reader workflow — uses read_stream which returns (Vec<R>, bool)
    let wf_id_clone = wf_id.clone();
    ctx.register_workflow(
        "stream_reader_workflow",
        move |ctx: WorkflowContext, _input: ()| {
            let writer_id = wf_id_clone.clone();
            async move {
                let (values, closed) = ctx
                    .read_stream::<String>(&writer_id, "my-stream")
                    .await?;
                // closed == true because we called close_stream()
                assert!(closed, "stream should be marked closed");
                Ok::<Vec<String>, DuradxError>(values)
            }
        },
        0,
        None,
    );

    let mut read_handle = ctx
        .run_workflow_typed::<(), Vec<String>>("stream_reader_workflow", (), &[])
        .await
        .expect("run reader workflow failed");

    let values = tokio::time::timeout(Duration::from_secs(10), read_handle.get_result())
        .await
        .expect("reader workflow timed out")
        .expect("reader workflow returned error");

    assert_eq!(
        values,
        vec![
            "value-1".to_string(),
            "value-2".to_string(),
            "value-3".to_string(),
        ],
        "stream values must match in order"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: read_stream on a closed empty stream returns empty vec
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_stream_read_empty_closed_stream() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_stream_empty";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-stream-empty", schema)
        .await
        .expect("setup_context returned None");

    let wf_id = "stream-empty-001".to_string();

    ctx.register_workflow(
        "empty_writer",
        |ctx: WorkflowContext, _input: ()| async move {
            // Close immediately without writing anything
            ctx.close_stream("empty-stream").await?;
            Ok::<(), DuradxError>(())
        },
        0,
        None,
    );

    let mut wh = ctx
        .run_workflow_typed::<(), ()>(
            "empty_writer",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id.clone())],
        )
        .await
        .expect("run empty_writer failed");

    tokio::time::timeout(Duration::from_secs(10), wh.get_result())
        .await
        .expect("empty_writer timed out")
        .expect("empty_writer error");

    let wf_id_clone = wf_id.clone();
    ctx.register_workflow(
        "empty_reader",
        move |ctx: WorkflowContext, _input: ()| {
            let writer_id = wf_id_clone.clone();
            async move {
                let (values, _closed) = ctx
                    .read_stream::<String>(&writer_id, "empty-stream")
                    .await?;
                Ok::<usize, DuradxError>(values.len())
            }
        },
        0,
        None,
    );

    let mut rh = ctx
        .run_workflow_typed::<(), usize>("empty_reader", (), &[])
        .await
        .expect("run empty_reader failed");

    let count = tokio::time::timeout(Duration::from_secs(10), rh.get_result())
        .await
        .expect("empty_reader timed out")
        .expect("empty_reader error");

    assert_eq!(count, 0, "closed empty stream should return 0 values");

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: read_stream_async yields values via mpsc channel
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_stream_read_async_yields_values() {
    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_stream_async";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-stream-async", schema)
        .await
        .expect("setup_context returned None");

    let wf_id = "stream-async-001".to_string();

    // Writer: writes values with small delays to test streaming behavior
    ctx.register_workflow(
        "async_writer",
        |ctx: WorkflowContext, _input: ()| async move {
            ctx.write_stream("async-stream", "a".to_string()).await?;
            tokio::time::sleep(Duration::from_millis(50)).await;
            ctx.write_stream("async-stream", "b".to_string()).await?;
            tokio::time::sleep(Duration::from_millis(50)).await;
            ctx.write_stream("async-stream", "c".to_string()).await?;
            ctx.close_stream("async-stream").await?;
            Ok::<(), DuradxError>(())
        },
        0,
        None,
    );

    let wf_id_clone = wf_id.clone();
    ctx.register_workflow(
        "async_reader",
        move |ctx: WorkflowContext, _input: ()| {
            let writer_id = wf_id_clone.clone();
            async move {
                // read_stream_async returns mpsc::Receiver<StreamValue<R>>
                let mut rx = ctx.read_stream_async::<String>(&writer_id, "async-stream");
                let mut collected: Vec<String> = Vec::new();

                while let Some(sv) = rx.recv().await {
                    if let Some(e) = sv.error {
                        return Err(e);
                    }
                    if sv.closed {
                        break;
                    }
                    if let Some(v) = sv.value {
                        collected.push(v);
                    }
                }

                Ok::<Vec<String>, DuradxError>(collected)
            }
        },
        0,
        None,
    );

    // Start writer
    let mut write_h = ctx
        .run_workflow_typed::<(), ()>(
            "async_writer",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id)],
        )
        .await
        .expect("start async_writer failed");

    // Start reader concurrently
    let mut read_h = ctx
        .run_workflow_typed::<(), Vec<String>>("async_reader", (), &[])
        .await
        .expect("start async_reader failed");

    // Wait for both
    tokio::time::timeout(Duration::from_secs(15), write_h.get_result())
        .await
        .expect("async_writer timed out")
        .expect("async_writer error");

    let values = tokio::time::timeout(Duration::from_secs(15), read_h.get_result())
        .await
        .expect("async_reader timed out")
        .expect("async_reader error");

    assert_eq!(
        values,
        vec!["a".to_string(), "b".to_string(), "c".to_string()],
        "async reader must yield all values in order"
    );

    common::teardown_context(ctx).await;
}

// ---------------------------------------------------------------------------
// Test: write_stream + read_stream with typed struct values
// ---------------------------------------------------------------------------

#[tokio::test]
async fn test_stream_typed_struct_values() {
    use serde::{Deserialize, Serialize};

    let db_url = match require_db_url() {
        Some(u) => u,
        None => {
            eprintln!("SKIP: DURADX_TEST_DATABASE_URL not set");
            return;
        }
    };

    let schema = "test_stream_typed";
    common::reset_schema(&db_url, schema).await;

    let ctx = common::setup_context("test-stream-typed", schema)
        .await
        .expect("setup_context returned None");

    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    struct Item {
        id: u32,
        label: String,
    }

    let wf_id = "stream-typed-001".to_string();

    ctx.register_workflow(
        "typed_writer",
        |ctx: WorkflowContext, _input: ()| async move {
            ctx.write_stream(
                "typed-stream",
                Item {
                    id: 1,
                    label: "alpha".to_string(),
                },
            )
            .await?;
            ctx.write_stream(
                "typed-stream",
                Item {
                    id: 2,
                    label: "beta".to_string(),
                },
            )
            .await?;
            ctx.close_stream("typed-stream").await?;
            Ok::<(), DuradxError>(())
        },
        0,
        None,
    );

    let wf_id_clone = wf_id.clone();
    ctx.register_workflow(
        "typed_reader",
        move |ctx: WorkflowContext, _input: ()| {
            let writer_id = wf_id_clone.clone();
            async move {
                let (items, _closed) = ctx
                    .read_stream::<Item>(&writer_id, "typed-stream")
                    .await?;
                Ok::<Vec<Item>, DuradxError>(items)
            }
        },
        0,
        None,
    );

    let mut wh = ctx
        .run_workflow_typed::<(), ()>(
            "typed_writer",
            (),
            &[WorkflowOption::WithWorkflowID(wf_id)],
        )
        .await
        .expect("run typed_writer failed");

    tokio::time::timeout(Duration::from_secs(10), wh.get_result())
        .await
        .expect("typed_writer timed out")
        .expect("typed_writer error");

    let mut rh = ctx
        .run_workflow_typed::<(), Vec<Item>>("typed_reader", (), &[])
        .await
        .expect("run typed_reader failed");

    let items = tokio::time::timeout(Duration::from_secs(10), rh.get_result())
        .await
        .expect("typed_reader timed out")
        .expect("typed_reader error");

    assert_eq!(items.len(), 2);
    assert_eq!(items[0].id, 1);
    assert_eq!(items[0].label, "alpha");
    assert_eq!(items[1].id, 2);
    assert_eq!(items[1].label, "beta");

    common::teardown_context(ctx).await;
}