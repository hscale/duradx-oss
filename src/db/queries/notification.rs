// Notification and event DB query operations.
//
// Ported from Go system_database.go notification/event sections.
// These are the pure DB-level operations. Higher-level orchestration
// (recv polling, getEvent with timeouts, LISTEN/NOTIFY) lives in the
// workflow engine layer.

use crate::db::queries::operation::RecordOperationResultInput;
use crate::db::queries::stream::WriteStreamInput;
use crate::db::{SystemDatabase, PG_ERROR_FOREIGN_KEY_VIOLATION};
use crate::error::{DuradxError, Result};
use sqlx::{Executor, Postgres, Row, Transaction};
use tracing::error;

// ---------------------------------------------------------------------------
// Input structs
// ---------------------------------------------------------------------------

pub struct SendNotificationInput {
    pub destination_id: String,
    pub topic: String,
    pub message: Option<String>,
}

pub struct ConsumeNotificationInput {
    pub destination_id: String,
    pub topic: String,
}

pub struct CheckNotificationExistsInput {
    pub destination_id: String,
    pub topic: String,
}

pub struct SetEventInput {
    pub workflow_id: String,
    pub function_id: i32,
    pub key: String,
    pub value: Option<String>,
}

pub struct GetEventInput {
    pub workflow_id: String,
    pub key: String,
}

/// Combo input: send a notification + record an operation checkpoint atomically.
pub struct RecordOperationWithNotificationInput {
    pub notification: SendNotificationInput,
    pub checkpoint: RecordOperationResultInput,
}

/// Combo input: set an event + record an operation checkpoint atomically.
pub struct RecordOperationWithSetEventInput {
    pub event: SetEventInput,
    pub checkpoint: RecordOperationResultInput,
}

/// Combo input: write to a stream + record an operation checkpoint atomically.
pub struct RecordOperationWithStreamWriteInput {
    pub stream_write: WriteStreamInput,
    pub checkpoint: RecordOperationResultInput,
}

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

/// Default topic when none is provided.
pub const DURADX_NULL_TOPIC: &str = "DURADX_NULL_TOPIC";

// ---------------------------------------------------------------------------
// impl SystemDatabase — notification queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Insert a notification message for a destination workflow.
    ///
    /// Returns `NonExistentWorkflow` on foreign key violation (destination doesn't exist).
    pub async fn send_notification(
        &self,
        input: &SendNotificationInput,
    ) -> Result<()> {
        self.send_notification_impl(input, self.pg()).await
    }

    /// Insert a notification message within a transaction.
    pub async fn send_notification_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &SendNotificationInput,
    ) -> Result<()> {
        self.send_notification_impl(input, &mut **tx).await
    }

    async fn send_notification_impl<'e, E>(
        &self,
        input: &SendNotificationInput,
        executor: E,
    ) -> Result<()>
    where
        E: Executor<'e, Database = Postgres>,
    {
        let schema = self.sanitized_schema();
        let topic = if input.topic.is_empty() {
            DURADX_NULL_TOPIC
        } else {
            &input.topic
        };

        let query = format!(
            "INSERT INTO {schema}.notifications (destination_uuid, topic, message) VALUES ($1, $2, $3)"
        );

        sqlx::query(&query)
            .bind(&input.destination_id)
            .bind(topic)
            .bind(&input.message)
            .execute(executor)
            .await
            .map_err(|e| {
                if let sqlx::Error::Database(ref db_err) = e {
                    if db_err.code().as_deref() == Some(PG_ERROR_FOREIGN_KEY_VIOLATION) {
                        return DuradxError::NonExistentWorkflow {
                            workflow_id: input.destination_id.clone(),
                        };
                    }
                }
                error!(
                    destination_id = %input.destination_id,
                    topic = %topic,
                    "failed to insert notification"
                );
                DuradxError::Database(e)
            })?;

        Ok(())
    }

    /// Consume the oldest notification for a destination/topic pair.
    ///
    /// Atomically finds the oldest message and deletes it, returning the message content.
    /// Returns `None` if no message is available.
    pub async fn consume_notification(
        &self,
        input: &ConsumeNotificationInput,
    ) -> Result<Option<String>> {
        self.consume_notification_impl(input, self.pg()).await
    }

    /// Consume the oldest notification within a transaction.
    pub async fn consume_notification_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &ConsumeNotificationInput,
    ) -> Result<Option<String>> {
        self.consume_notification_impl(input, &mut **tx).await
    }

    async fn consume_notification_impl<'e, E>(
        &self,
        input: &ConsumeNotificationInput,
        executor: E,
    ) -> Result<Option<String>>
    where
        E: Executor<'e, Database = Postgres>,
    {
        let schema = self.sanitized_schema();
        let topic = if input.topic.is_empty() {
            DURADX_NULL_TOPIC
        } else {
            &input.topic
        };

        // Use message_uuid to delete exactly one row; created_at_epoch_ms
        // can match multiple rows when inserts occur in the same millisecond.
        let query = format!(
            r#"WITH oldest_entry AS (
                SELECT message_uuid, message
                FROM {schema}.notifications
                WHERE destination_uuid = $1 AND topic = $2
                ORDER BY created_at_epoch_ms ASC
                LIMIT 1
            )
            DELETE FROM {schema}.notifications
            WHERE message_uuid = (SELECT message_uuid FROM oldest_entry)
            RETURNING message"#
        );

        let row = sqlx::query(&query)
            .bind(&input.destination_id)
            .bind(topic)
            .fetch_optional(executor)
            .await?;

        match row {
            Some(row) => {
                let message: Option<String> = row.get("message");
                Ok(message)
            }
            None => Ok(None),
        }
    }

    /// Check whether a notification exists for the given destination/topic pair.
    pub async fn check_notification_exists(
        &self,
        input: &CheckNotificationExistsInput,
    ) -> Result<bool> {
        let schema = self.sanitized_schema();
        let topic = if input.topic.is_empty() {
            DURADX_NULL_TOPIC
        } else {
            &input.topic
        };

        let query = format!(
            "SELECT EXISTS (SELECT 1 FROM {schema}.notifications WHERE destination_uuid = $1 AND topic = $2)"
        );

        let row = sqlx::query(&query)
            .bind(&input.destination_id)
            .bind(topic)
            .fetch_one(self.pg())
            .await?;

        let exists: bool = row.get(0);
        Ok(exists)
    }

    // -----------------------------------------------------------------------
    // Event operations (workflow_events + workflow_events_history)
    // -----------------------------------------------------------------------

    /// Set (upsert) a workflow event key/value pair.
    ///
    /// Inserts into both `workflow_events` (current state) and
    /// `workflow_events_history` (per-step history) using ON CONFLICT DO UPDATE.
    /// Begins its own transaction to ensure both writes are atomic.
    pub async fn set_event(
        &self,
        input: &SetEventInput,
    ) -> Result<()> {
        let mut tx = self.pg().begin().await?;
        self.set_event_in_tx(input, &mut tx).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Set a workflow event within a caller-provided transaction.
    pub async fn set_event_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &SetEventInput,
    ) -> Result<()> {
        self.set_event_in_tx(input, tx).await
    }

    /// Internal: set_event within a transaction.
    async fn set_event_in_tx(
        &self,
        input: &SetEventInput,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<()> {
        let schema = self.sanitized_schema();

        let upsert_query = format!(
            r#"INSERT INTO {schema}.workflow_events (workflow_uuid, key, value)
               VALUES ($1, $2, $3)
               ON CONFLICT (workflow_uuid, key)
               DO UPDATE SET value = EXCLUDED.value"#
        );

        sqlx::query(&upsert_query)
            .bind(&input.workflow_id)
            .bind(&input.key)
            .bind(&input.value)
            .execute(&mut **tx)
            .await?;

        let history_query = format!(
            r#"INSERT INTO {schema}.workflow_events_history (workflow_uuid, function_id, key, value)
               VALUES ($1, $2, $3, $4)
               ON CONFLICT (workflow_uuid, function_id, key)
               DO UPDATE SET value = EXCLUDED.value"#
        );

        sqlx::query(&history_query)
            .bind(&input.workflow_id)
            .bind(input.function_id)
            .bind(&input.key)
            .bind(&input.value)
            .execute(&mut **tx)
            .await?;

        Ok(())
    }

    /// Get the current value of a workflow event by key.
    ///
    /// Returns `None` if the event has not been set.
    pub async fn get_event(
        &self,
        input: &GetEventInput,
    ) -> Result<Option<String>> {
        let schema = self.sanitized_schema();
        let query = format!(
            "SELECT value FROM {schema}.workflow_events WHERE workflow_uuid = $1 AND key = $2"
        );

        let row = sqlx::query(&query)
            .bind(&input.workflow_id)
            .bind(&input.key)
            .fetch_optional(self.pg())
            .await?;

        match row {
            Some(row) => {
                let value: Option<String> = row.get("value");
                Ok(value)
            }
            None => Ok(None),
        }
    }
}