// Worker registry DB query operations.
//
// Manages worker registration, heartbeats, and listing for the
// distributed worker system (Spec 08).

use crate::db::SystemDatabase;
use crate::error::Result;
use serde::Serialize;
use sqlx::Row;

// ---------------------------------------------------------------------------
// Input / Output structs
// ---------------------------------------------------------------------------

pub struct RegisterWorkerInput {
    pub worker_id: String,
    pub worker_type: String,
    pub capabilities: String,
    pub max_concurrency: i32,
    pub metadata: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct WorkerInfo {
    pub worker_id: String,
    pub worker_type: String,
    pub capabilities: String,
    pub last_heartbeat: i64,
    pub status: String,
    pub current_load: i32,
    pub max_concurrency: i32,
}

// ---------------------------------------------------------------------------
// impl SystemDatabase — worker registry queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Register a worker in the worker_registry table.
    ///
    /// Uses ON CONFLICT to update if the worker already exists (re-registration).
    pub async fn register_worker(&self, input: &RegisterWorkerInput) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"INSERT INTO {schema}.worker_registry
                (worker_id, worker_type, capabilities, max_concurrency, metadata)
                VALUES ($1, $2, $3, $4, $5)
                ON CONFLICT (worker_id) DO UPDATE SET
                    worker_type = EXCLUDED.worker_type,
                    capabilities = EXCLUDED.capabilities,
                    max_concurrency = EXCLUDED.max_concurrency,
                    metadata = EXCLUDED.metadata,
                    status = 'active',
                    last_heartbeat = (EXTRACT(epoch FROM now())::numeric * 1000)::bigint"#
        );

        sqlx::query(&query)
            .bind(&input.worker_id)
            .bind(&input.worker_type)
            .bind(&input.capabilities)
            .bind(input.max_concurrency)
            .bind(&input.metadata)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Update a worker's heartbeat timestamp.
    pub async fn heartbeat_worker(&self, worker_id: &str) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.worker_registry
                SET last_heartbeat = (EXTRACT(epoch FROM now())::numeric * 1000)::bigint
                WHERE worker_id = $1"#
        );

        sqlx::query(&query)
            .bind(worker_id)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Remove a worker from the registry.
    pub async fn deregister_worker(&self, worker_id: &str) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"DELETE FROM {schema}.worker_registry WHERE worker_id = $1"#
        );

        sqlx::query(&query)
            .bind(worker_id)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// List all registered workers.
    pub async fn list_workers(&self) -> Result<Vec<WorkerInfo>> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"SELECT worker_id, worker_type, capabilities, last_heartbeat, status, current_load, max_concurrency
               FROM {schema}.worker_registry
               ORDER BY worker_id ASC"#
        );

        let rows = sqlx::query(&query)
            .fetch_all(self.pg())
            .await?;

        let workers = rows
            .iter()
            .map(|row| WorkerInfo {
                worker_id: row.get("worker_id"),
                worker_type: row.get("worker_type"),
                capabilities: row.get("capabilities"),
                last_heartbeat: row.get("last_heartbeat"),
                status: row.get("status"),
                current_load: row.get("current_load"),
                max_concurrency: row.get("max_concurrency"),
            })
            .collect();

        Ok(workers)
    }
}
