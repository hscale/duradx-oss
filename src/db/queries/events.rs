// Workflow events log DB query operations.
//
// Records and retrieves observability events from the workflow_events_log table
// (created in migration 14). All methods are on `impl SystemDatabase` using
// sqlx runtime queries with dynamic schema name interpolation.

use crate::db::SystemDatabase;
use crate::error::Result;
use serde::Serialize;
use sqlx::Row;

// ---------------------------------------------------------------------------
// Input / Output structs
// ---------------------------------------------------------------------------

/// A single row from the workflow_events_log table.
#[derive(Debug, Clone, Serialize)]
pub struct WorkflowEvent {
    pub id: i64,
    pub workflow_uuid: String,
    pub event_type: String,
    pub node_id: Option<String>,
    pub payload: Option<String>,
    pub created_at: i64,
}

/// Input for recording a new workflow event.
pub struct RecordEventInput {
    pub workflow_uuid: String,
    pub event_type: String,
    pub node_id: Option<String>,
    pub payload: Option<String>,
}

/// Input for listing workflow events.
pub struct ListEventsInput {
    pub workflow_uuid: String,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
}

// ---------------------------------------------------------------------------
// impl SystemDatabase — workflow events log queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Record a workflow event in the events log.
    pub async fn record_workflow_event(&self, input: &RecordEventInput) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"INSERT INTO {schema}.workflow_events_log
                (workflow_uuid, event_type, node_id, payload)
                VALUES ($1, $2, $3, $4)"#
        );

        sqlx::query(&query)
            .bind(&input.workflow_uuid)
            .bind(&input.event_type)
            .bind(&input.node_id)
            .bind(&input.payload)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// List workflow events for a given workflow, ordered by created_at ascending.
    pub async fn list_workflow_events(
        &self,
        input: &ListEventsInput,
    ) -> Result<Vec<WorkflowEvent>> {
        let schema = self.sanitized_schema();
        let limit = input.limit.unwrap_or(100);
        let offset = input.offset.unwrap_or(0);

        let query = format!(
            r#"SELECT id, workflow_uuid, event_type, node_id, payload, created_at
               FROM {schema}.workflow_events_log
               WHERE workflow_uuid = $1
               ORDER BY created_at ASC, id ASC
               LIMIT $2 OFFSET $3"#
        );

        let rows = sqlx::query(&query)
            .bind(&input.workflow_uuid)
            .bind(limit)
            .bind(offset)
            .fetch_all(self.pg())
            .await?;

        let mut events = Vec::with_capacity(rows.len());
        for row in &rows {
            events.push(WorkflowEvent {
                id: row.get("id"),
                workflow_uuid: row.get("workflow_uuid"),
                event_type: row.get("event_type"),
                node_id: row.get("node_id"),
                payload: row.get("payload"),
                created_at: row.get("created_at"),
            });
        }

        Ok(events)
    }
}
