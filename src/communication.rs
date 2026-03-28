// Inter-workflow communication: send, recv, set_event, get_event, durable sleep.
//
// Ported from Go workflow.go and system_database.go communication sections.
// All operations are durable — they participate in the workflow step checkpoint
// system so that replayed workflows return the same results without re-executing.
//
// Pattern for workflow-context operations:
//   1. Advance step counter (next_step_id)
//   2. Check if step was already recorded (check_operation_execution) — replay path
//   3. If not recorded: execute the side-effect, record result
//   4. Return result
//
// send() and set_event() are transactional: the side-effect and checkpoint are
// committed atomically in the same DB transaction.

use crate::db::queries::notification::{
    CheckNotificationExistsInput, ConsumeNotificationInput, GetEventInput, SendNotificationInput,
    SetEventInput, RecordOperationWithNotificationInput, RecordOperationWithSetEventInput,
    DURADX_NULL_TOPIC,
};
use crate::db::queries::operation::{CheckOperationExecutionInput, RecordOperationResultInput};
use crate::db::queries::sleep::{CheckSleepInput, RecordSleepInput};
use crate::error::{DuradxError, Result};
use crate::serialization::{decode, encode};
use crate::workflow::WorkflowContext;
use chrono::Utc;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::time::Duration;
use tracing::{debug, warn};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const SEND_FUNCTION_NAME: &str = "DURADX.send";
const RECV_FUNCTION_NAME: &str = "DURADX.recv";
const SET_EVENT_FUNCTION_NAME: &str = "DURADX.setEvent";
const GET_EVENT_FUNCTION_NAME: &str = "DURADX.getEvent";

/// Sentinel stored in operation_outputs when recv/get_event times out with no result.
const TIMEOUT_SENTINEL: &str = "\"__DURADX_NIL\"";

// ---------------------------------------------------------------------------
// Helper
// ---------------------------------------------------------------------------

fn now_ms() -> i64 {
    Utc::now().timestamp_millis()
}

// ---------------------------------------------------------------------------
// impl WorkflowContext — public communication API
// ---------------------------------------------------------------------------

impl WorkflowContext {
    // -----------------------------------------------------------------------
    // send
    // -----------------------------------------------------------------------

    /// Send a serialized message to another workflow.
    ///
    /// When called inside a workflow this runs as a durable step: the
    /// notification insert and the operation checkpoint are committed in the
    /// same DB transaction, so the send is never duplicated on replay.
    ///
    /// # Errors
    /// - `StepExecution` if called from inside a step.
    /// - `NonExistentWorkflow` if `destination_id` does not exist.
    pub async fn send<M>(&self, destination_id: &str, message: M, topic: &str) -> Result<()>
    where
        M: Serialize + Send,
    {
        if self.is_within_step() {
            return Err(DuradxError::StepExecution(format!(
                "cannot call send() within a step (workflow_id={})",
                self.workflow_id()
            )));
        }

        let step_id = self.next_step_id();
        let workflow_id = self.workflow_id().to_string();
        let started_at = now_ms();

        // Replay: already sent on a previous execution — skip.
        let check = CheckOperationExecutionInput {
            workflow_id: workflow_id.clone(),
            step_id,
            step_name: SEND_FUNCTION_NAME.to_string(),
            step_id_text: None,
        };
        if self.system_db.check_operation_execution(&check).await?.is_some() {
            return Ok(());
        }

        let encoded_message = encode(&message)?;
        let topic_str = if topic.is_empty() { DURADX_NULL_TOPIC } else { topic };

        let completed_at = now_ms();
        let nil_output = encode(&Option::<()>::None)?;

        // Atomic: notification insert + checkpoint (backend-agnostic).
        self.system_db
            .send_notification_with_checkpoint(&RecordOperationWithNotificationInput {
                notification: SendNotificationInput {
                    destination_id: destination_id.to_string(),
                    topic: topic_str.to_string(),
                    message: Some(encoded_message),
                },
                checkpoint: RecordOperationResultInput {
                    workflow_id,
                    step_id,
                    step_name: SEND_FUNCTION_NAME.to_string(),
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
    // recv
    // -----------------------------------------------------------------------

    /// Receive the next message sent to this workflow on `topic`.
    ///
    /// Blocks until a message arrives or `timeout` elapses. Returns `None`
    /// on timeout. Messages are consumed FIFO; each message is delivered
    /// exactly once.
    ///
    /// Must be called from inside a workflow. Cannot be called from inside a step.
    pub async fn recv<R>(&self, topic: &str, timeout: Duration) -> Result<Option<R>>
    where
        R: DeserializeOwned + Send,
    {
        if self.is_within_step() {
            return Err(DuradxError::StepExecution(format!(
                "cannot call recv() within a step (workflow_id={})",
                self.workflow_id()
            )));
        }

        let workflow_id = self.workflow_id().to_string();
        let step_id = self.next_step_id();
        // Reserve a second step ID for the internal durable-sleep timeout.
        let sleep_step_id = self.next_step_id();
        let topic_str = if topic.is_empty() { DURADX_NULL_TOPIC } else { topic };
        let started_at = now_ms();

        // Replay path.
        {
            let check = CheckOperationExecutionInput {
                workflow_id: workflow_id.clone(),
                step_id,
                step_name: RECV_FUNCTION_NAME.to_string(),
                step_id_text: None,
            };
            if let Some(recorded) = self.system_db.check_operation_execution(&check).await? {
                return decode_optional(recorded.output.as_deref());
            }
        }

        // Compute deadline using durable sleep (survives process restart).
        let end_time = self.get_or_record_sleep_end(sleep_step_id, timeout).await?;
        let remaining = remaining_duration(end_time);

        // Subscribe to PG NOTIFY wakeups before the first DB check to avoid
        // a race where the message arrives between the check and the subscribe.
        let mut notify_rx = self.system_db.register_workflow_notification(&workflow_id);

        let (message_string, timed_out) = if remaining == Duration::ZERO {
            // Deadline already elapsed (replay after timeout, or zero duration).
            (None, true)
        } else {
            // Initial check: message may already be in the DB.
            let exists = self
                .system_db
                .check_notification_exists(&CheckNotificationExistsInput {
                    destination_id: workflow_id.clone(),
                    topic: topic_str.to_string(),
                })
                .await?;

            if exists {
                let msg = consume_notification(self, &workflow_id, topic_str).await?;
                (msg, false)
            } else {
                // Wait for a notification, timeout, or cancellation.
                let deadline = tokio::time::Instant::now() + remaining;
                let mut found = false;

                'wait: loop {
                    tokio::select! {
                        result = notify_rx.recv() => {
                            match result {
                                Ok(()) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                    // PG NOTIFY arrived (or we lagged — re-poll to be safe).
                                    let e = self.system_db.check_notification_exists(
                                        &CheckNotificationExistsInput {
                                            destination_id: workflow_id.clone(),
                                            topic: topic_str.to_string(),
                                        }
                                    ).await?;
                                    if e {
                                        found = true;
                                        break 'wait;
                                    }
                                }
                                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                    // Channel dropped — fall through to timeout.
                                    break 'wait;
                                }
                            }
                        }
                        _ = tokio::time::sleep_until(deadline) => {
                            warn!(workflow_id = %workflow_id, topic = %topic_str, "recv timeout");
                            break 'wait;
                        }
                        _ = self.cancel.cancelled() => {
                            self.system_db.unregister_workflow_notification(&workflow_id);
                            return Err(DuradxError::Cancelled { workflow_id });
                        }
                    }
                }

                self.system_db.unregister_workflow_notification(&workflow_id);

                if found {
                    let msg = consume_notification(self, &workflow_id, topic_str).await?;
                    (msg, false)
                } else {
                    (None, true)
                }
            }
        };

        // Record the checkpoint.
        let completed_at = now_ms();
        let (output, error) = if timed_out && message_string.is_none() {
            debug!(workflow_id = %workflow_id, topic = %topic_str, "recv recording timeout");
            (
                Some(TIMEOUT_SENTINEL.to_string()),
                Some(format!("no message received within {timeout:?}")),
            )
        } else {
            (message_string.clone(), None)
        };

        self.system_db
            .record_operation_result(&RecordOperationResultInput {
                workflow_id: workflow_id.clone(),
                step_id,
                step_name: RECV_FUNCTION_NAME.to_string(),
                output,
                error,
                started_at_epoch_ms: started_at,
                completed_at_epoch_ms: completed_at,
                step_id_text: None,
            })
            .await?;

        if timed_out && message_string.is_none() {
            return Ok(None);
        }

        decode_optional(message_string.as_deref())
    }

    // -----------------------------------------------------------------------
    // set_event
    // -----------------------------------------------------------------------

    /// Set a persistent key-value event on this workflow.
    ///
    /// Events are visible to other workflows via `get_event`. Setting the same
    /// key again overwrites the previous value.
    ///
    /// Runs as a transactional step: the upsert and checkpoint are atomic.
    pub async fn set_event<V>(&self, key: &str, value: V) -> Result<()>
    where
        V: Serialize + Send,
    {
        if self.is_within_step() {
            return Err(DuradxError::StepExecution(format!(
                "cannot call set_event() within a step (workflow_id={})",
                self.workflow_id()
            )));
        }

        let workflow_id = self.workflow_id().to_string();
        let step_id = self.next_step_id();
        let started_at = now_ms();

        // Replay path.
        {
            let check = CheckOperationExecutionInput {
                workflow_id: workflow_id.clone(),
                step_id,
                step_name: SET_EVENT_FUNCTION_NAME.to_string(),
                step_id_text: None,
            };
            if self.system_db.check_operation_execution(&check).await?.is_some() {
                return Ok(());
            }
        }

        let encoded_value = encode(&value)?;
        let completed_at = now_ms();
        let nil_output = encode(&Option::<()>::None)?;

        // Atomic: event upsert + checkpoint (backend-agnostic).
        self.system_db
            .set_event_with_checkpoint(&RecordOperationWithSetEventInput {
                event: SetEventInput {
                    workflow_id: workflow_id.clone(),
                    function_id: step_id,
                    key: key.to_string(),
                    value: Some(encoded_value),
                },
                checkpoint: RecordOperationResultInput {
                    workflow_id,
                    step_id,
                    step_name: SET_EVENT_FUNCTION_NAME.to_string(),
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
    // get_event
    // -----------------------------------------------------------------------

    /// Get a workflow event by key from `target_workflow_id`.
    ///
    /// Blocks until the event is set or `timeout` elapses. Returns `None` on
    /// timeout. Can be called both inside and outside a workflow; when inside,
    /// the result is checkpointed for deterministic replay.
    pub async fn get_event<V>(
        &self,
        target_workflow_id: &str,
        key: &str,
        timeout: Duration,
    ) -> Result<Option<V>>
    where
        V: DeserializeOwned + Send,
    {
        if self.is_within_step() {
            return Err(DuradxError::StepExecution(format!(
                "cannot call get_event() within a step (workflow_id={})",
                self.workflow_id()
            )));
        }

        let workflow_id = self.workflow_id().to_string();
        let step_id = self.next_step_id();
        let sleep_step_id = self.next_step_id();
        let started_at = now_ms();

        // Replay path.
        {
            let check = CheckOperationExecutionInput {
                workflow_id: workflow_id.clone(),
                step_id,
                step_name: GET_EVENT_FUNCTION_NAME.to_string(),
                step_id_text: None,
            };
            if let Some(recorded) = self.system_db.check_operation_execution(&check).await? {
                return decode_optional(recorded.output.as_deref());
            }
        }

        // Durable deadline.
        let end_time = self.get_or_record_sleep_end(sleep_step_id, timeout).await?;
        let remaining = remaining_duration(end_time);

        // Subscribe before first DB check to avoid the notify race.
        let mut event_rx = self
            .system_db
            .register_workflow_event(target_workflow_id, key);

        let (value_string, timed_out) = if remaining == Duration::ZERO {
            (None, true)
        } else {
            // Initial check: event may already exist.
            let existing = self
                .system_db
                .get_event(&GetEventInput {
                    workflow_id: target_workflow_id.to_string(),
                    key: key.to_string(),
                })
                .await?;

            if let Some(v) = existing {
                (Some(v), false)
            } else {
                let deadline = tokio::time::Instant::now() + remaining;
                let mut found_value: Option<String> = None;

                'wait: loop {
                    tokio::select! {
                        result = event_rx.recv() => {
                            match result {
                                Ok(()) | Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                                    let v = self.system_db.get_event(&GetEventInput {
                                        workflow_id: target_workflow_id.to_string(),
                                        key: key.to_string(),
                                    }).await?;
                                    if v.is_some() {
                                        found_value = v;
                                        break 'wait;
                                    }
                                }
                                Err(tokio::sync::broadcast::error::RecvError::Closed) => {
                                    break 'wait;
                                }
                            }
                        }
                        _ = tokio::time::sleep_until(deadline) => {
                            warn!(
                                workflow_id = %workflow_id,
                                target = %target_workflow_id,
                                key = %key,
                                "get_event timeout"
                            );
                            break 'wait;
                        }
                        _ = self.cancel.cancelled() => {
                            self.system_db.unregister_workflow_event(target_workflow_id, key);
                            return Err(DuradxError::Cancelled { workflow_id });
                        }
                    }
                }

                self.system_db.unregister_workflow_event(target_workflow_id, key);
                let timed_out = found_value.is_none();
                (found_value, timed_out)
            }
        };

        // Record checkpoint.
        let completed_at = now_ms();
        let (output, error) = if timed_out && value_string.is_none() {
            (
                Some(TIMEOUT_SENTINEL.to_string()),
                Some(format!("event '{key}' not set within {timeout:?}")),
            )
        } else {
            (value_string.clone(), None)
        };

        self.system_db
            .record_operation_result(&RecordOperationResultInput {
                workflow_id,
                step_id,
                step_name: GET_EVENT_FUNCTION_NAME.to_string(),
                output,
                error,
                started_at_epoch_ms: started_at,
                completed_at_epoch_ms: completed_at,
                step_id_text: None,
            })
            .await?;

        if timed_out && value_string.is_none() {
            return Ok(None);
        }

        decode_optional(value_string.as_deref())
    }

    // -----------------------------------------------------------------------
    // sleep
    // -----------------------------------------------------------------------

    /// Durable sleep for the specified duration.
    ///
    /// On first execution, records the calculated wake-up time in the DB.
    /// On replay, restores the original wake-up time and sleeps only for the
    /// remaining duration, enabling correct behavior after process restart.
    ///
    /// Returns the actual duration waited.
    pub async fn sleep(&self, duration: Duration) -> Result<Duration> {
        if self.is_within_step() {
            return Err(DuradxError::StepExecution(format!(
                "cannot call sleep() within a step (workflow_id={})",
                self.workflow_id()
            )));
        }

        let step_id = self.next_step_id();
        let end_time = self.get_or_record_sleep_end(step_id, duration).await?;
        let remaining = remaining_duration(end_time);

        if remaining > Duration::ZERO {
            tokio::select! {
                _ = tokio::time::sleep(remaining) => {}
                _ = self.cancel.cancelled() => {
                    return Err(DuradxError::Cancelled {
                        workflow_id: self.workflow_id().to_string(),
                    });
                }
            }
        }

        Ok(remaining)
    }

    // -----------------------------------------------------------------------
    // Internal: durable sleep end-time helpers
    // -----------------------------------------------------------------------

    /// Record a sleep end-time on first run, or retrieve it on replay.
    ///
    /// Shared between `sleep()`, `recv()`, and `get_event()` since all three
    /// need a durable deadline backed by a sleep step in the DB.
    pub(crate) async fn get_or_record_sleep_end(
        &self,
        sleep_step_id: i32,
        duration: Duration,
    ) -> Result<chrono::DateTime<Utc>> {
        // Check if already recorded (replay).
        let check = CheckSleepInput {
            workflow_id: self.workflow_id().to_string(),
            step_id: sleep_step_id,
        };
        if let Some(recorded) = self.system_db.check_sleep(&check).await? {
            return Ok(recorded.end_time);
        }

        // First execution: persist the wake-up time.
        let end_time = Utc::now()
            + chrono::Duration::from_std(duration).unwrap_or(chrono::Duration::zero());

        let record = RecordSleepInput {
            workflow_id: self.workflow_id().to_string(),
            step_id: sleep_step_id,
            end_time,
        };

        // Ignore conflicting-ID errors: another process may have raced us and
        // already recorded the same step. Either way the end_time is stored.
        match self.system_db.record_sleep(&record).await {
            Ok(()) => {}
            Err(DuradxError::ConflictingWorkflowID { .. }) => {}
            Err(e) => return Err(e),
        }

        Ok(end_time)
    }
}

// ---------------------------------------------------------------------------
// Module-private helpers
// ---------------------------------------------------------------------------

/// Consume the oldest notification for a workflow/topic pair.
async fn consume_notification(
    ctx: &WorkflowContext,
    destination_id: &str,
    topic: &str,
) -> Result<Option<String>> {
    ctx.system_db
        .consume_notification(&ConsumeNotificationInput {
            destination_id: destination_id.to_string(),
            topic: topic.to_string(),
        })
        .await
}

/// Decode an `Option<&str>` stored in operation_outputs back to `Option<R>`.
///
/// Rules:
/// - `None` → `Ok(None)` (no output recorded)
/// - `Some(TIMEOUT_SENTINEL)` → `Ok(None)` (recorded timeout)
/// - `Some(encoded)` → decode via `serialization::decode` → `Ok(Some(R))`
fn decode_optional<R>(raw: Option<&str>) -> Result<Option<R>>
where
    R: DeserializeOwned,
{
    match raw {
        None | Some(TIMEOUT_SENTINEL) => Ok(None),
        Some(encoded) => {
            let decoded: R = decode(encoded)?;
            Ok(Some(decoded))
        }
    }
}

/// Compute remaining duration until `end_time`. Returns `Duration::ZERO`
/// if the deadline has already passed.
fn remaining_duration(end_time: chrono::DateTime<Utc>) -> Duration {
    let delta = end_time.signed_duration_since(Utc::now());
    if delta.num_milliseconds() <= 0 {
        Duration::ZERO
    } else {
        Duration::from_millis(delta.num_milliseconds() as u64)
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn test_remaining_duration_past() {
        let past = Utc::now() - chrono::Duration::seconds(10);
        assert_eq!(remaining_duration(past), Duration::ZERO);
    }

    #[test]
    fn test_remaining_duration_future() {
        let future = Utc::now() + chrono::Duration::seconds(10);
        let r = remaining_duration(future);
        assert!(r > Duration::from_secs(9), "expected ~10s remaining, got {r:?}");
        assert!(r <= Duration::from_secs(11), "remaining too large: {r:?}");
    }

    #[test]
    fn test_decode_optional_none() {
        let result: Result<Option<String>> = decode_optional(None);
        assert!(matches!(result, Ok(None)));
    }

    #[test]
    fn test_decode_optional_sentinel() {
        let result: Result<Option<String>> = decode_optional(Some(TIMEOUT_SENTINEL));
        assert!(matches!(result, Ok(None)));
    }

    #[test]
    fn test_decode_optional_value() {
        let encoded = encode(&"hello").unwrap();
        let result: Result<Option<String>> = decode_optional(Some(&encoded));
        assert_eq!(result.unwrap(), Some("hello".to_string()));
    }
}