// Durable append-only streams for real-time data delivery from workflows to clients.
//
// Design:
// - write_stream() / close_stream() run as transactional durable steps:
//   the DB insert and the operation checkpoint are committed atomically.
//   On replay the checkpoint is found and execution is skipped.
// - read_stream() polls the DB in a loop until the stream is closed or
//   the source workflow becomes inactive, then returns all collected values.
// - read_stream_async() returns a tokio mpsc receiver. A background task
//   drives the same polling loop and sends StreamValue items as they arrive.
//
// Stream closure is indicated by a sentinel entry (DURADX_STREAM_CLOSED_SENTINEL).
// close_stream() simply calls write_stream() with the sentinel value.

use crate::db::queries::notification::RecordOperationWithStreamWriteInput;
use crate::db::queries::operation::{CheckOperationExecutionInput, RecordOperationResultInput};
use crate::db::queries::stream::{
    ReadStreamInput, WriteStreamInput, DURADX_STREAM_CLOSED_SENTINEL,
};
use crate::db::queries::workflow::ListWorkflowsInput;
use crate::error::{DuradxError, Result};
use crate::serialization::{decode, encode};
use crate::workflow::{WorkflowContext, WorkflowStatusType};
use chrono::Utc;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::time::Duration;
use tokio::sync::mpsc;
use tracing::{debug, warn};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const WRITE_STREAM_FUNCTION_NAME: &str = "DURADX.writeStream";
const CLOSE_STREAM_FUNCTION_NAME: &str = "DURADX.closeStream";

/// How long to wait between polling cycles when no new entries were found.
const STREAM_POLL_INTERVAL: Duration = Duration::from_millis(1000);

// ---------------------------------------------------------------------------
// Public types
// ---------------------------------------------------------------------------

/// A single item yielded by `read_stream_async()`.
///
/// Exactly one of `value`, `err`, or `closed` will be meaningful per item:
/// - `value` is `Some` for a normal stream entry.
/// - `err` is `Some` if a database or decoding error occurred.
/// - `closed` is `true` when the stream is fully consumed (no more items will
///   be sent after this).
#[derive(Debug)]
pub struct StreamValue<R> {
    /// Decoded stream value. `None` when `err` or `closed` is set.
    pub value: Option<R>,
    /// Error that occurred while reading or decoding. `None` on success.
    pub error: Option<DuradxError>,
    /// `true` when the stream is closed and no further items will arrive.
    pub closed: bool,
}

impl<R> StreamValue<R> {
    fn value(v: R) -> Self {
        Self { value: Some(v), error: None, closed: false }
    }
    fn err(e: DuradxError) -> Self {
        Self { value: None, error: Some(e), closed: false }
    }
    fn closed() -> Self {
        Self { value: None, error: None, closed: true }
    }
}

// ---------------------------------------------------------------------------
// StepOutputStream — convenience wrapper for step-scoped streams
// ---------------------------------------------------------------------------

/// A stream scoped to a single workflow step.
///
/// Created via `WorkflowContext::step_stream()`. The stream key follows the
/// pattern `{workflow_id}:{step_name}:output`.
pub struct StepOutputStream {
    workflow_ctx: WorkflowContext,
    stream_key: String,
}

impl StepOutputStream {
    /// Append a serialized value to the stream.
    pub async fn append<V: Serialize + Send + Sync>(&self, value: &V) -> Result<()> {
        // Serialize first, then write the string to avoid Send/Sync issues
        let serialized = serde_json::to_string(value).map_err(|e| {
            crate::error::DuradxError::Internal(format!("failed to serialize stream value: {e}"))
        })?;
        self.workflow_ctx.write_stream(&self.stream_key, serialized).await
    }

    /// Close the stream. No further appends are allowed after this.
    pub async fn close(&self) -> Result<()> {
        self.workflow_ctx.close_stream(&self.stream_key).await
    }

    /// The stream key used for this step output stream.
    pub fn stream_key(&self) -> &str {
        &self.stream_key
    }
}

// ---------------------------------------------------------------------------
// impl WorkflowContext — stream methods
// ---------------------------------------------------------------------------

impl WorkflowContext {
    // -----------------------------------------------------------------------
    // step_stream  (Spec 07)
    // -----------------------------------------------------------------------

    /// Create a `StepOutputStream` scoped to the given step name.
    ///
    /// The stream key is `{workflow_id}:{step_name}:output`. The returned
    /// wrapper provides `append` and `close` methods that delegate to the
    /// underlying `write_stream` / `close_stream` durable operations.
    pub async fn step_stream(&self, step_name: &str) -> Result<StepOutputStream> {
        let stream_key = format!("{}:{}:output", self.workflow_id(), step_name);
        Ok(StepOutputStream {
            workflow_ctx: self.clone(),
            stream_key,
        })
    }
    // -----------------------------------------------------------------------
    // write_stream  (Task 34)
    // -----------------------------------------------------------------------

    /// Write a serialized value to a named durable stream.
    ///
    /// Runs as a transactional durable step: the stream insert and the
    /// operation checkpoint are committed atomically so the write is never
    /// duplicated on replay.
    ///
    /// Must be called from inside a workflow. Cannot be called from inside a step.
    pub async fn write_stream<V>(&self, key: &str, value: V) -> Result<()>
    where
        V: Serialize + Send,
    {
        if self.is_within_step() {
            return Err(DuradxError::StepExecution(format!(
                "{WRITE_STREAM_FUNCTION_NAME} cannot be called from inside a step"
            )));
        }

        let workflow_id = self.workflow_id().to_string();
        let step_id = self.next_step_id();
        let started_at = now_ms();

        // Replay path.
        let check = CheckOperationExecutionInput {
            workflow_id: workflow_id.clone(),
            step_id,
            step_name: WRITE_STREAM_FUNCTION_NAME.to_string(),
            step_id_text: None,
        };
        if self.system_db.check_operation_execution(&check).await?.is_some() {
            return Ok(());
        }

        let encoded = encode(&value)?;
        let completed_at = now_ms();
        let nil_output = encode(&Option::<()>::None)?;

        // Atomic: stream insert + checkpoint (backend-agnostic).
        self.system_db
            .write_stream_with_checkpoint(&RecordOperationWithStreamWriteInput {
                stream_write: WriteStreamInput {
                    workflow_id: workflow_id.clone(),
                    key: key.to_string(),
                    value: Some(encoded),
                    function_id: step_id,
                },
                checkpoint: RecordOperationResultInput {
                    workflow_id,
                    step_id,
                    step_name: WRITE_STREAM_FUNCTION_NAME.to_string(),
                    output: Some(nil_output),
                    error: None,
                    started_at_epoch_ms: started_at,
                    completed_at_epoch_ms: completed_at,
                    step_id_text: None,
                },
            })
            .await?;

        Ok(())
    }

    // -----------------------------------------------------------------------
    // close_stream  (Task 35)
    // -----------------------------------------------------------------------

    /// Mark a named stream as closed.
    ///
    /// Writes the closure sentinel as a transactional durable step. After this
    /// call, any `write_stream` on the same key will return an error. Readers
    /// will receive a `StreamValue { closed: true }` terminal item.
    ///
    /// Must be called from inside a workflow. Cannot be called from inside a step.
    pub async fn close_stream(&self, key: &str) -> Result<()> {
        if self.is_within_step() {
            return Err(DuradxError::StepExecution(format!(
                "{CLOSE_STREAM_FUNCTION_NAME} cannot be called from inside a step"
            )));
        }

        let workflow_id = self.workflow_id().to_string();
        let step_id = self.next_step_id();
        let started_at = now_ms();

        // Replay path.
        let check = CheckOperationExecutionInput {
            workflow_id: workflow_id.clone(),
            step_id,
            step_name: CLOSE_STREAM_FUNCTION_NAME.to_string(),
            step_id_text: None,
        };
        if self.system_db.check_operation_execution(&check).await?.is_some() {
            return Ok(());
        }

        let completed_at = now_ms();
        let nil_output = encode(&Option::<()>::None)?;

        // Atomic: sentinel insert + checkpoint (backend-agnostic).
        self.system_db
            .write_stream_with_checkpoint(&RecordOperationWithStreamWriteInput {
                stream_write: WriteStreamInput {
                    workflow_id: workflow_id.clone(),
                    key: key.to_string(),
                    value: Some(DURADX_STREAM_CLOSED_SENTINEL.to_string()),
                    function_id: step_id,
                },
                checkpoint: RecordOperationResultInput {
                    workflow_id,
                    step_id,
                    step_name: CLOSE_STREAM_FUNCTION_NAME.to_string(),
                    output: Some(nil_output),
                    error: None,
                    started_at_epoch_ms: started_at,
                    completed_at_epoch_ms: completed_at,
                    step_id_text: None,
                },
            })
            .await?;

        Ok(())
    }

    // -----------------------------------------------------------------------
    // read_stream  (Task 36)
    // -----------------------------------------------------------------------

    /// Read all values from a stream, blocking until closed or source workflow inactive.
    ///
    /// Returns `(values, closed)` where:
    /// - `values` contains all decoded entries in order.
    /// - `closed` is `true` if the stream was explicitly closed, `false` if the
    ///   source workflow became inactive without closing the stream.
    ///
    /// Can be called from inside or outside a workflow.
    pub async fn read_stream<R>(
        &self,
        workflow_id: &str,
        key: &str,
    ) -> Result<(Vec<R>, bool)>
    where
        R: DeserializeOwned,
    {
        let mut rx = self.read_stream_async_inner(workflow_id, key);
        let mut values = Vec::new();
        let mut closed = false;

        while let Some(item) = rx.recv().await {
            if let Some(e) = item.error {
                return Err(e);
            }
            if item.closed {
                closed = true;
                break;
            }
            if let Some(raw) = item.value {
                let decoded: R = decode(&raw)?;
                values.push(decoded);
            }
        }

        Ok((values, closed))
    }

    // -----------------------------------------------------------------------
    // read_stream_async  (Task 37)
    // -----------------------------------------------------------------------

    /// Return a tokio mpsc receiver that yields decoded `StreamValue<R>` items
    /// as they arrive from the stream.
    ///
    /// The channel is closed by the background task when the stream ends
    /// (either via explicit close or source workflow becoming inactive).
    ///
    /// Can be called from inside or outside a workflow.
    pub fn read_stream_async<R>(
        &self,
        workflow_id: &str,
        key: &str,
    ) -> mpsc::Receiver<StreamValue<R>>
    where
        R: DeserializeOwned + Send + 'static,
    {
        let raw_rx = self.read_stream_async_inner(workflow_id, key);
        let (tx, rx) = mpsc::channel::<StreamValue<R>>(16);

        tokio::spawn(async move {
            let mut raw_rx = raw_rx;
            while let Some(item) = raw_rx.recv().await {
                if let Some(e) = item.error {
                    let _ = tx.send(StreamValue::err(e)).await;
                    return;
                }
                if item.closed {
                    let _ = tx.send(StreamValue::closed()).await;
                    return;
                }
                if let Some(raw) = item.value {
                    match decode::<R>(&raw) {
                        Ok(v) => {
                            if tx.send(StreamValue::value(v)).await.is_err() {
                                // Receiver dropped — stop pumping.
                                return;
                            }
                        }
                        Err(e) => {
                            let _ = tx.send(StreamValue::err(e)).await;
                            return;
                        }
                    }
                }
            }
        });

        rx
    }

    // -----------------------------------------------------------------------
    // Internal: raw polling loop (yields encoded String values)
    // -----------------------------------------------------------------------

    /// Core polling loop. Yields raw (encoded) `StreamValue<String>` items so
    /// that both `read_stream` and `read_stream_async` can reuse the same logic
    /// with different decoding strategies.
    fn read_stream_async_inner(
        &self,
        workflow_id: &str,
        key: &str,
    ) -> mpsc::Receiver<StreamValue<String>> {
        let system_db = self.system_db.clone();
        let workflow_id = workflow_id.to_string();
        let key = key.to_string();
        let cancel = self.cancel.clone();

        let (tx, rx) = mpsc::channel::<StreamValue<String>>(16);

        tokio::spawn(async move {
            let mut current_offset: i32 = 0;

            loop {
                // Read a batch of entries from the current offset.
                let result = system_db
                    .read_stream(&ReadStreamInput {
                        workflow_id: workflow_id.clone(),
                        key: key.clone(),
                        from_offset: current_offset,
                    })
                    .await;

                match result {
                    Err(e) => {
                        let _ = tx.send(StreamValue::err(e)).await;
                        return;
                    }
                    Ok(batch) => {
                        for entry in &batch.entries {
                            current_offset = entry.offset + 1;
                            if tx.send(StreamValue::value(entry.value.clone())).await.is_err() {
                                return; // Receiver dropped.
                            }
                        }

                        if batch.closed {
                            let _ = tx.send(StreamValue::closed()).await;
                            return;
                        }

                        // No new entries — check if the source workflow is still active.
                        if batch.entries.is_empty() {
                            let status_result = system_db
                                .list_workflows(&ListWorkflowsInput {
                                    workflow_ids: vec![workflow_id.clone()],
                                    load_input: false,
                                    load_output: false,
                                    ..ListWorkflowsInput::default()
                                })
                                .await;

                            match status_result {
                                Err(e) => {
                                    let _ = tx.send(StreamValue::err(e)).await;
                                    return;
                                }
                                Ok(workflows) => {
                                    if workflows.is_empty() {
                                        warn!(
                                            workflow_id = %workflow_id,
                                            "read_stream: source workflow not found, closing"
                                        );
                                        let _ = tx.send(StreamValue::closed()).await;
                                        return;
                                    }
                                    let status = &workflows[0].status;
                                    let is_active = status == WorkflowStatusType::PENDING
                                        || status == WorkflowStatusType::ENQUEUED;

                                    if !is_active {
                                        debug!(
                                            workflow_id = %workflow_id,
                                            status = %status,
                                            "read_stream: source workflow inactive, closing stream"
                                        );
                                        let _ = tx.send(StreamValue::closed()).await;
                                        return;
                                    }
                                }
                            }

                            // Still active but no new data — wait then retry.
                            tokio::select! {
                                _ = tokio::time::sleep(STREAM_POLL_INTERVAL) => {}
                                _ = cancel.cancelled() => {
                                    let _ = tx.send(StreamValue::err(DuradxError::Cancelled {
                                        workflow_id: workflow_id.clone(),
                                    })).await;
                                    return;
                                }
                            }
                        }
                    }
                }
            }
        });

        rx
    }
}

// ---------------------------------------------------------------------------
// Helper
// ---------------------------------------------------------------------------

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_stream_value_constructors() {
        let sv: StreamValue<String> = StreamValue::value("hello".to_string());
        assert_eq!(sv.value, Some("hello".to_string()));
        assert!(sv.error.is_none());
        assert!(!sv.closed);

        let sv: StreamValue<String> = StreamValue::closed();
        assert!(sv.value.is_none());
        assert!(sv.error.is_none());
        assert!(sv.closed);

        let sv: StreamValue<String> = StreamValue::err(DuradxError::Internal("oops".into()));
        assert!(sv.value.is_none());
        assert!(sv.error.is_some());
        assert!(!sv.closed);
    }
}