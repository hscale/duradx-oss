// Sleep DB query operations.
//
// Ported from Go system_database.go sleep section.
// Sleep in duradx is implemented as a special operation that records an end-time
// in operation_outputs. On replay, the recorded end-time is used to calculate
// the remaining duration, enabling durable sleep across process restarts.
//
// The actual DB operations (check_operation_execution, record_operation_result)
// are already in the operation module. This module provides the sleep-specific
// wrapper logic that the workflow engine uses.

use crate::db::SystemDatabase;
use crate::db::queries::operation::{
    CheckOperationExecutionInput, RecordOperationResultInput,
};
use crate::error::Result;
use chrono::{DateTime, Utc};

// ---------------------------------------------------------------------------
// Input structs
// ---------------------------------------------------------------------------

pub struct RecordSleepInput {
    pub workflow_id: String,
    pub step_id: i32,
    pub end_time: DateTime<Utc>,
}

pub struct CheckSleepInput {
    pub workflow_id: String,
    pub step_id: i32,
}

/// Result of checking a previously recorded sleep operation.
pub struct RecordedSleep {
    pub end_time: DateTime<Utc>,
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const SLEEP_FUNCTION_NAME: &str = "DURADX.sleep";

// ---------------------------------------------------------------------------
// impl SystemDatabase — sleep queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Record a durable sleep by storing the calculated end-time as the
    /// operation output in `operation_outputs`.
    ///
    /// The end-time is serialized as a JSON-encoded ISO 8601 string, matching
    /// the Go implementation's `jsonSerializer[time.Time]` format.
    pub async fn record_sleep(
        &self,
        input: &RecordSleepInput,
    ) -> Result<()> {
        let encoded_end_time = serde_json::to_string(&input.end_time)
            .map_err(|e| crate::error::DuradxError::Internal(
                format!("failed to serialize sleep end time: {e}")
            ))?;

        let now_ms = Utc::now().timestamp_millis();
        let record_input = RecordOperationResultInput {
            workflow_id: input.workflow_id.clone(),
            step_id: input.step_id,
            step_name: SLEEP_FUNCTION_NAME.to_string(),
            output: Some(encoded_end_time),
            error: None,
            started_at_epoch_ms: now_ms,
            completed_at_epoch_ms: now_ms,
            step_id_text: None,
        };

        self.record_operation_result(&record_input).await
    }

    /// Check if a sleep operation was already recorded, returning the stored
    /// end-time if it exists.
    ///
    /// Returns `None` if no sleep was previously recorded for this step.
    pub async fn check_sleep(
        &self,
        input: &CheckSleepInput,
    ) -> Result<Option<RecordedSleep>> {
        let check_input = CheckOperationExecutionInput {
            workflow_id: input.workflow_id.clone(),
            step_id: input.step_id,
            step_name: SLEEP_FUNCTION_NAME.to_string(),
            step_id_text: None,
        };

        let result = self.check_operation_execution(&check_input).await?;

        match result {
            Some(recorded) => {
                let output = recorded.output.ok_or_else(|| {
                    crate::error::DuradxError::Internal(
                        "no recorded end time for recorded sleep operation".to_string(),
                    )
                })?;

                let end_time: DateTime<Utc> = serde_json::from_str(&output)
                    .map_err(|e| crate::error::DuradxError::Internal(
                        format!("failed to decode sleep end time: {e}")
                    ))?;

                Ok(Some(RecordedSleep { end_time }))
            }
            None => Ok(None),
        }
    }
}