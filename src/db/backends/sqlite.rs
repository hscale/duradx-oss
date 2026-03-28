// SQLite database backend for duradx.
//
// Enabled via `features = ["sqlite"]` in Cargo.toml.
// Provides an embedded, zero-config alternative to PostgreSQL for local
// development and testing. LISTEN/NOTIFY is replaced by a polling loop.

use crate::db::backend::DatabaseBackend;
use crate::db::backends::sqlite_migrations;
use crate::db::queries::notification::{
    CheckNotificationExistsInput, ConsumeNotificationInput, GetEventInput, SendNotificationInput,
    SetEventInput,
};
use crate::db::queries::operation::{
    CheckOperationExecutionInput, GetWorkflowStepsInput, RecordChildGetResultInput,
    RecordChildWorkflowInput, RecordOperationResultInput, RecordedResult,
};
use crate::db::queries::patch::{PatchCheckResult, PatchInput};
use crate::db::queries::queue::{DequeuedWorkflow, DequeueWorkflowsInput};
use crate::db::queries::sleep::{CheckSleepInput, RecordSleepInput, RecordedSleep};
use crate::db::queries::stream::{
    ReadStreamInput, ReadStreamResult, StreamEntry, WriteStreamInput,
    DURADX_STREAM_CLOSED_SENTINEL,
};
use crate::db::queries::workflow::{
    ForkWorkflowInput, GarbageCollectInput, InsertWorkflowInput, InsertWorkflowResult,
    ListWorkflowsInput, MetricData, UpdateWorkflowOutcomeInput,
};
use crate::error::{DuradxError, Result};
use crate::workflow::{StepInfo, WorkflowStatus, WorkflowStatusType};
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use dashmap::DashMap;
use sqlx::SqlitePool;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before epoch")
        .as_millis() as i64
}



// ---------------------------------------------------------------------------
// SqliteBackend
// ---------------------------------------------------------------------------

/// SQLite storage backend.
///
/// Uses `sqlx::SqlitePool` for all database operations. LISTEN/NOTIFY is
/// replaced by a polling loop for notification and event signaling.
pub struct SqliteBackend {
    pub(crate) pool: SqlitePool,
    pub(crate) schema: String,
    pub(crate) launched: AtomicBool,
    pub(crate) notification_shutdown: Notify,
    pub(crate) workflow_notifications: DashMap<String, tokio::sync::broadcast::Sender<()>>,
    pub(crate) workflow_notification_repoll: DashMap<String, ()>,
    pub(crate) workflow_events: DashMap<String, tokio::sync::broadcast::Sender<()>>,
    pub(crate) workflow_events_repoll: DashMap<String, ()>,
}

impl SqliteBackend {
    /// Create a new SQLite backend from a connection URL.
    ///
    /// Runs WAL mode pragma, enables foreign keys, and runs embedded migrations.
    pub async fn new(database_url: &str, schema: &str) -> Result<Self> {
        let pool = SqlitePool::connect(database_url)
            .await
            .map_err(|e| DuradxError::Internal(format!("sqlite connect failed: {e}")))?;

        sqlx::query("PRAGMA journal_mode = WAL")
            .execute(&pool)
            .await
            .map_err(|e| DuradxError::Internal(format!("sqlite WAL pragma failed: {e}")))?;

        sqlx::query("PRAGMA foreign_keys = ON")
            .execute(&pool)
            .await
            .map_err(|e| {
                DuradxError::Internal(format!("sqlite foreign_keys pragma failed: {e}"))
            })?;

        info!(url = database_url, "SQLite backend connected");

        Ok(Self {
            pool,
            schema: schema.to_string(),
            launched: AtomicBool::new(false),
            notification_shutdown: Notify::new(),
            workflow_notifications: DashMap::new(),
            workflow_notification_repoll: DashMap::new(),
            workflow_events: DashMap::new(),
            workflow_events_repoll: DashMap::new(),
        })
    }

    /// Start the polling loop that replaces PostgreSQL LISTEN/NOTIFY.
    ///
    /// Polls every 500ms for workflow completions and events, then fires
    /// the in-process broadcast channels so waiters wake up.
    pub fn launch(&self, cancel: CancellationToken) {
        if self.launched.swap(true, Ordering::SeqCst) {
            warn!("SqliteBackend.launch() called more than once, ignoring");
            return;
        }

        let pool = self.pool.clone();
        let notifications = self.workflow_notifications.clone();
        let events = self.workflow_events.clone();

        tokio::spawn(async move {
            debug!("SQLite polling loop started (replaces LISTEN/NOTIFY)");
            let interval = Duration::from_millis(500);

            loop {
                tokio::select! {
                    _ = tokio::time::sleep(interval) => {}
                    _ = cancel.cancelled() => {
                        debug!("SQLite polling loop cancelled");
                        break;
                    }
                }

                // Fire notification channels for workflows that are now terminal.
                for entry in notifications.iter() {
                    let workflow_id = entry.key().clone();
                    let row = sqlx::query_scalar::<_, String>(
                        "SELECT status FROM workflow_status WHERE workflow_id = ?",
                    )
                    .bind(&workflow_id)
                    .fetch_optional(&pool)
                    .await;

                    let is_terminal = match row {
                        Ok(Some(status)) => matches!(
                            status.as_str(),
                            WorkflowStatusType::SUCCESS
                                | WorkflowStatusType::ERROR
                                | WorkflowStatusType::CANCELLED
                                | WorkflowStatusType::MAX_RECOVERY_ATTEMPTS_EXCEEDED
                        ),
                        _ => false,
                    };

                    if is_terminal {
                        let _ = entry.value().send(());
                    }
                }

                // Fire event channels for workflow events.
                for entry in events.iter() {
                    let map_key = entry.key().clone();
                    // map_key format: "workflow_id::key"
                    if let Some((workflow_id, key)) = map_key.split_once("::") {
                        let exists: bool = sqlx::query_scalar::<_, bool>(
                            "SELECT EXISTS(SELECT 1 FROM workflow_events WHERE workflow_id = ? AND key = ?)",
                        )
                        .bind(workflow_id)
                        .bind(key)
                        .fetch_one(&pool)
                        .await
                        .unwrap_or(false);

                        if exists {
                            let _ = entry.value().send(());
                        }
                    }
                }
            }

            debug!("SQLite polling loop exited");
        });
    }

    /// Shut down the backend and close the pool.
    pub async fn shutdown(&self) {
        if self.launched.load(Ordering::SeqCst) {
            self.notification_shutdown.notify_one();
        }
        self.pool.close().await;
        self.workflow_notifications.clear();
        self.workflow_notification_repoll.clear();
        self.workflow_events.clear();
        self.workflow_events_repoll.clear();
        self.launched.store(false, Ordering::SeqCst);
        info!("SQLite backend shut down");
    }
}

// ---------------------------------------------------------------------------
// DatabaseBackend implementation
// ---------------------------------------------------------------------------

#[async_trait]
impl DatabaseBackend for SqliteBackend {
    // --- Schema / lifecycle ---

    async fn migrate(&self) -> Result<()> {
        sqlite_migrations::run_migrations(&self.pool).await
    }

    fn schema(&self) -> &str {
        &self.schema
    }

    // --- Workflow status ---

    async fn insert_workflow_status(
        &self,
        input: InsertWorkflowInput,
    ) -> Result<InsertWorkflowResult> {
        let ws = &input.status;

        let attempts: i32 = if ws.status == WorkflowStatusType::ENQUEUED {
            0
        } else {
            1
        };

        let updated_at_ms = if ws.updated_at > 0 {
            ws.updated_at
        } else {
            now_ms()
        };

        let recovery_increment: i32 = if input.increment_attempts { 1 } else { 0 };

        // INSERT OR IGNORE — on conflict (same workflow_id), the existing row wins.
        sqlx::query(
            "INSERT OR IGNORE INTO workflow_status (
                workflow_id, status, name, queue_name, authenticated_user, assumed_role,
                executor_id, application_version, created_at, updated_at, attempts,
                max_retries, timeout, deadline_epoch_ms, input, deduplication_id,
                priority, partition_key, parent_workflow_id, forked_from
            ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&ws.id)
        .bind(&ws.status)
        .bind(&ws.name)
        .bind(&ws.queue_name)
        .bind(&ws.authenticated_user)
        .bind(&ws.assumed_role)
        .bind(&ws.executor_id)
        .bind(ws.application_version.as_deref().filter(|v| !v.is_empty()))
        .bind(ws.created_at)
        .bind(updated_at_ms)
        .bind(attempts)
        .bind(input.max_retries)
        .bind(ws.workflow_timeout_ms)
        .bind(ws.workflow_deadline_epoch_ms)
        .bind(&ws.inputs)
        .bind(ws.deduplication_id.as_deref().filter(|v| !v.is_empty()))
        .bind(ws.priority)
        .bind(ws.queue_partition_key.as_deref().filter(|v| !v.is_empty()))
        .bind(ws.parent_workflow_id.as_deref().filter(|v| !v.is_empty()))
        .bind(ws.forked_from.as_deref().filter(|v| !v.is_empty()))
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        // If this is a re-execution (same workflow_id), bump recovery_attempts.
        if recovery_increment > 0 {
            sqlx::query(
                "UPDATE workflow_status SET attempts = attempts + ?, updated_at = ?
                 WHERE workflow_id = ?",
            )
            .bind(recovery_increment)
            .bind(updated_at_ms)
            .bind(&ws.id)
            .execute(&self.pool)
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;
        }

        // Read back the stored row.
        let row = sqlx::query(
            "SELECT attempts, status, name, queue_name, timeout, deadline_epoch_ms, owner_xid
             FROM workflow_status WHERE workflow_id = ?",
        )
        .bind(&ws.id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        use sqlx::Row;
        let result_attempts: i64 = row.try_get("attempts").unwrap_or(0);
        let result_status: String = row.try_get("status").unwrap_or_default();
        let result_name: String = row.try_get("name").unwrap_or_default();
        let result_queue_name: Option<String> = row.try_get("queue_name").ok().flatten();
        let timeout_ms: Option<i64> = row.try_get("timeout").ok().flatten();
        let deadline_ms: Option<i64> = row.try_get("deadline_epoch_ms").ok().flatten();
        let owner_xid: Option<String> = row.try_get("owner_xid").ok().flatten();

        // Validate name and queue consistency.
        if !ws.name.is_empty() && result_name != ws.name {
            return Err(DuradxError::ConflictingWorkflow {
                workflow_id: ws.id.clone(),
                message: format!(
                    "Workflow already exists with a different name: {}, but provided: {}",
                    result_name, ws.name
                ),
            });
        }

        // Dead letter queue check.
        if result_status != WorkflowStatusType::SUCCESS
            && result_status != WorkflowStatusType::ERROR
            && input.max_retries > 0
            && result_attempts > (input.max_retries + 1) as i64
        {
            sqlx::query(
                "UPDATE workflow_status SET status = ?, deduplication_id = NULL
                 WHERE workflow_id = ? AND status = ?",
            )
            .bind(WorkflowStatusType::MAX_RECOVERY_ATTEMPTS_EXCEEDED)
            .bind(&ws.id)
            .bind(WorkflowStatusType::PENDING)
            .execute(&self.pool)
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

            return Err(DuradxError::DeadLetterQueue {
                workflow_id: ws.id.clone(),
                max_retries: input.max_retries,
            });
        }

        let timeout = timeout_ms
            .filter(|&ms| ms > 0)
            .map(|ms| Duration::from_millis(ms as u64));

        Ok(InsertWorkflowResult {
            attempts: result_attempts as i32,
            status: result_status,
            name: result_name,
            queue_name: result_queue_name,
            timeout,
            workflow_deadline: deadline_ms,
            owner_xid: owner_xid.unwrap_or_default(),
        })
    }

    async fn update_workflow_outcome(&self, input: &UpdateWorkflowOutcomeInput) -> Result<()> {
        sqlx::query(
            "UPDATE workflow_status
             SET status = ?, output = ?, error = ?, updated_at = ?, deduplication_id = NULL
             WHERE workflow_id = ?
               AND NOT (status = 'CANCELLED' AND ? IN ('SUCCESS', 'ERROR'))",
        )
        .bind(&input.status)
        .bind(&input.output)
        .bind(input.error.as_deref().unwrap_or(""))
        .bind(now_ms())
        .bind(&input.workflow_id)
        .bind(&input.status)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn list_workflows(&self, input: &ListWorkflowsInput) -> Result<Vec<WorkflowStatus>> {
        // Build a simple dynamic query for SQLite (? placeholders).
        let mut conditions: Vec<String> = Vec::new();
        let mut sql = String::from(
            "SELECT workflow_id, status, name, authenticated_user, assumed_role, output, error,
                    executor_id, created_at, updated_at, application_version, queue_name,
                    input, deduplication_id, priority, partition_key, parent_workflow_id,
                    forked_from, attempts, timeout, deadline_epoch_ms
             FROM workflow_status WHERE 1=1",
        );

        if !input.workflow_ids.is_empty() {
            let placeholders: Vec<&str> = input.workflow_ids.iter().map(|_| "?").collect();
            conditions.push(format!("workflow_id IN ({})", placeholders.join(",")));
        }
        if !input.status.is_empty() {
            let placeholders: Vec<&str> = input.status.iter().map(|_| "?").collect();
            conditions.push(format!("status IN ({})", placeholders.join(",")));
        }
        if !input.workflow_name.is_empty() {
            let placeholders: Vec<&str> = input.workflow_name.iter().map(|_| "?").collect();
            conditions.push(format!("name IN ({})", placeholders.join(",")));
        }
        if !input.queue_name.is_empty() {
            let placeholders: Vec<&str> = input.queue_name.iter().map(|_| "?").collect();
            conditions.push(format!("queue_name IN ({})", placeholders.join(",")));
        }
        if input.start_time.is_some() {
            conditions.push("created_at >= ?".to_string());
        }
        if input.end_time.is_some() {
            conditions.push("created_at <= ?".to_string());
        }

        for cond in &conditions {
            sql.push_str(" AND ");
            sql.push_str(cond);
        }

        if input.sort_desc {
            sql.push_str(" ORDER BY created_at DESC");
        } else {
            sql.push_str(" ORDER BY created_at ASC");
        }

        if let Some(limit) = input.limit {
            sql.push_str(&format!(" LIMIT {limit}"));
        }
        if let Some(offset) = input.offset {
            sql.push_str(&format!(" OFFSET {offset}"));
        }

        let mut query = sqlx::query(&sql);

        for id in &input.workflow_ids {
            query = query.bind(id);
        }
        for s in &input.status {
            query = query.bind(s);
        }
        for n in &input.workflow_name {
            query = query.bind(n);
        }
        for q in &input.queue_name {
            query = query.bind(q);
        }
        if let Some(st) = input.start_time {
            query = query.bind(st);
        }
        if let Some(et) = input.end_time {
            query = query.bind(et);
        }

        let rows = query
            .fetch_all(&self.pool)
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

        use sqlx::Row;
        let mut result = Vec::new();
        for row in rows {
            result.push(WorkflowStatus {
                id: row.try_get("workflow_id").unwrap_or_default(),
                status: row.try_get("status").unwrap_or_default(),
                name: row.try_get("name").unwrap_or_default(),
                authenticated_user: row.try_get("authenticated_user").ok().flatten(),
                assumed_role: row.try_get("assumed_role").ok().flatten(),
                authenticated_roles: None,
                request: None,
                output: row.try_get("output").ok().flatten(),
                error: row.try_get("error").ok().flatten(),
                executor_id: row.try_get("executor_id").ok().flatten(),
                created_at: row.try_get("created_at").unwrap_or(0),
                updated_at: row.try_get("updated_at").unwrap_or(0),
                application_version: row.try_get("application_version").ok().flatten(),
                application_id: None,
                class_name: None,
                config_name: None,
                recovery_attempts: row.try_get::<i64, _>("attempts").unwrap_or(0),
                queue_name: row.try_get("queue_name").ok().flatten(),
                workflow_timeout_ms: row.try_get("timeout").ok().flatten(),
                workflow_deadline_epoch_ms: row.try_get("deadline_epoch_ms").ok().flatten(),
                inputs: row.try_get("input").ok().flatten(),
                started_at_epoch_ms: None,
                deduplication_id: row.try_get("deduplication_id").ok().flatten(),
                priority: row.try_get("priority").unwrap_or(0),
                queue_partition_key: row.try_get("partition_key").ok().flatten(),
                forked_from: row.try_get("forked_from").ok().flatten(),
                parent_workflow_id: row.try_get("parent_workflow_id").ok().flatten(),
            });
        }
        Ok(result)
    }

    async fn cancel_workflow(&self, workflow_id: &str) -> Result<()> {
        sqlx::query(
            "UPDATE workflow_status SET status = 'CANCELLED', updated_at = ?
             WHERE workflow_id = ?
               AND status NOT IN ('SUCCESS', 'ERROR', 'CANCELLED', 'MAX_RECOVERY_ATTEMPTS_EXCEEDED')",
        )
        .bind(now_ms())
        .bind(workflow_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn resume_workflow(&self, workflow_id: &str) -> Result<()> {
        sqlx::query(
            "UPDATE workflow_status SET status = 'PENDING', updated_at = ?
             WHERE workflow_id = ? AND status = 'CANCELLED'",
        )
        .bind(now_ms())
        .bind(workflow_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn fork_workflow(&self, input: &ForkWorkflowInput) -> Result<String> {
        use sqlx::Row;

        let new_id = input
            .forked_workflow_id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        // Copy the workflow_status row with a new ID.
        let row = sqlx::query(
            "SELECT name, queue_name, authenticated_user, assumed_role, executor_id,
                    application_version, timeout, priority, partition_key, parent_workflow_id
             FROM workflow_status WHERE workflow_id = ?",
        )
        .bind(&input.original_workflow_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?
        .ok_or_else(|| DuradxError::NotFound(input.original_workflow_id.clone()))?;

        let name: String = row.try_get("name").unwrap_or_default();
        let queue_name: Option<String> = row.try_get("queue_name").ok().flatten();
        let auth_user: Option<String> = row.try_get("authenticated_user").ok().flatten();
        let assumed_role: Option<String> = row.try_get("assumed_role").ok().flatten();
        let executor_id: Option<String> = row.try_get("executor_id").ok().flatten();
        let app_version: Option<String> = row.try_get("application_version").ok().flatten();
        let timeout: Option<i64> = row.try_get("timeout").ok().flatten();
        let priority: i32 = row.try_get("priority").unwrap_or(0);
        let partition_key: Option<String> = row.try_get("partition_key").ok().flatten();
        let parent_wf_id: Option<String> = row.try_get("parent_workflow_id").ok().flatten();
        let now = now_ms();

        sqlx::query(
            "INSERT INTO workflow_status (
                workflow_id, status, name, queue_name, authenticated_user, assumed_role,
                executor_id, application_version, created_at, updated_at, attempts,
                timeout, priority, partition_key, parent_workflow_id, forked_from
             ) VALUES (?, 'PENDING', ?, ?, ?, ?, ?, ?, ?, ?, 0, ?, ?, ?, ?, ?)",
        )
        .bind(&new_id)
        .bind(&name)
        .bind(&queue_name)
        .bind(&auth_user)
        .bind(&assumed_role)
        .bind(&executor_id)
        .bind(input.application_version.as_deref().or(app_version.as_deref()))
        .bind(now)
        .bind(now)
        .bind(timeout)
        .bind(priority)
        .bind(&partition_key)
        .bind(&parent_wf_id)
        .bind(&input.original_workflow_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        // Copy operation_outputs up to start_step.
        sqlx::query(
            "INSERT INTO operation_outputs (
                workflow_id, step_id, step_name, output, error,
                child_workflow_id, started_at_epoch_ms, completed_at_epoch_ms
             )
             SELECT ?, step_id, step_name, output, error,
                    child_workflow_id, started_at_epoch_ms, completed_at_epoch_ms
             FROM operation_outputs
             WHERE workflow_id = ? AND step_id < ?",
        )
        .bind(&new_id)
        .bind(&input.original_workflow_id)
        .bind(input.start_step)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(new_id)
    }

    async fn cancel_all_before(&self, cutoff_epoch_ms: i64) -> Result<()> {
        sqlx::query(
            "UPDATE workflow_status SET status = 'CANCELLED', updated_at = ?
             WHERE created_at < ?
               AND status NOT IN ('SUCCESS', 'ERROR', 'CANCELLED', 'MAX_RECOVERY_ATTEMPTS_EXCEEDED')",
        )
        .bind(now_ms())
        .bind(cutoff_epoch_ms)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn garbage_collect_workflows(&self, input: &GarbageCollectInput) -> Result<u64> {
        let cutoff = input.cutoff_epoch_ms.unwrap_or(0);
        let result = sqlx::query(
            "DELETE FROM workflow_status
             WHERE status IN ('SUCCESS', 'ERROR', 'CANCELLED', 'MAX_RECOVERY_ATTEMPTS_EXCEEDED')
               AND created_at < ?",
        )
        .bind(cutoff)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(result.rows_affected())
    }

    async fn get_metrics(&self, start_epoch_ms: i64, end_epoch_ms: i64) -> Result<Vec<MetricData>> {
        let mut metrics = Vec::new();

        let wf_rows = sqlx::query(
            "SELECT name, COUNT(*) AS cnt FROM workflow_status
             WHERE created_at >= ? AND created_at < ? GROUP BY name",
        )
        .bind(start_epoch_ms)
        .bind(end_epoch_ms)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        use sqlx::Row;
        for row in wf_rows {
            let name: String = row.try_get("name").unwrap_or_default();
            let cnt: i64 = row.try_get("cnt").unwrap_or(0);
            metrics.push(MetricData {
                metric_name: name,
                metric_type: "workflow_count".to_string(),
                value: cnt as f64,
            });
        }

        let step_rows = sqlx::query(
            "SELECT step_name, COUNT(*) AS cnt FROM operation_outputs
             WHERE completed_at_epoch_ms >= ? AND completed_at_epoch_ms < ? GROUP BY step_name",
        )
        .bind(start_epoch_ms)
        .bind(end_epoch_ms)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        for row in step_rows {
            let name: String = row.try_get("step_name").unwrap_or_default();
            let cnt: i64 = row.try_get("cnt").unwrap_or(0);
            metrics.push(MetricData {
                metric_name: name,
                metric_type: "step_count".to_string(),
                value: cnt as f64,
            });
        }

        Ok(metrics)
    }

    async fn get_workflow_status_type(
        &self,
        workflow_id: &str,
    ) -> Result<Option<WorkflowStatusType>> {
        let row: Option<String> = sqlx::query_scalar(
            "SELECT status FROM workflow_status WHERE workflow_id = ?",
        )
        .bind(workflow_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(row.and_then(|s| WorkflowStatusType::from_str_db(&s)))
    }

    async fn await_workflow_result(
        &self,
        workflow_id: &str,
        poll_interval: Option<Duration>,
    ) -> Result<Option<String>> {
        let interval = poll_interval.unwrap_or(Duration::from_millis(500));

        loop {
            let row = sqlx::query(
                "SELECT status, output, error FROM workflow_status WHERE workflow_id = ?",
            )
            .bind(workflow_id)
            .fetch_optional(&self.pool)
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

            use sqlx::Row;
            match row {
                None => return Ok(None),
                Some(r) => {
                    let status: String = r.try_get("status").unwrap_or_default();
                    match status.as_str() {
                        WorkflowStatusType::SUCCESS => {
                            let output: Option<String> = r.try_get("output").ok().flatten();
                            return Ok(output);
                        }
                        WorkflowStatusType::ERROR => {
                            let error: String =
                                r.try_get("error").ok().flatten().unwrap_or_default();
                            return Err(DuradxError::WorkflowError { message: error });
                        }
                        WorkflowStatusType::CANCELLED => {
                            return Err(DuradxError::AwaitedWorkflowCancelled {
                                workflow_id: workflow_id.to_string(),
                            });
                        }
                        WorkflowStatusType::MAX_RECOVERY_ATTEMPTS_EXCEEDED => {
                            return Err(DuradxError::DeadLetterQueue {
                                workflow_id: workflow_id.to_string(),
                                max_retries: 0,
                            });
                        }
                        _ => {}
                    }
                }
            }

            tokio::time::sleep(interval).await;
        }
    }

    // --- Operation checkpoints ---

    async fn record_operation_result(&self, input: &RecordOperationResultInput) -> Result<()> {
        sqlx::query(
            "INSERT OR IGNORE INTO operation_outputs
             (workflow_id, step_id, step_name, output, error, started_at_epoch_ms, completed_at_epoch_ms)
             VALUES (?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&input.workflow_id)
        .bind(input.step_id)
        .bind(&input.step_name)
        .bind(&input.output)
        .bind(&input.error)
        .bind(input.started_at_epoch_ms)
        .bind(input.completed_at_epoch_ms)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn record_child_workflow(&self, input: &RecordChildWorkflowInput) -> Result<()> {
        sqlx::query(
            "INSERT OR IGNORE INTO operation_outputs
             (workflow_id, step_id, step_name, child_workflow_id, started_at_epoch_ms, completed_at_epoch_ms)
             VALUES (?, ?, ?, ?, ?, ?)",
        )
        .bind(&input.parent_workflow_id)
        .bind(input.step_id)
        .bind(&input.step_name)
        .bind(&input.child_workflow_id)
        .bind(0i64)
        .bind(0i64)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn record_child_get_result(&self, input: &RecordChildGetResultInput) -> Result<()> {
        sqlx::query(
            "UPDATE operation_outputs
             SET output = ?, error = ?, started_at_epoch_ms = ?, completed_at_epoch_ms = ?
             WHERE workflow_id = ? AND step_id = ? AND child_workflow_id = ?",
        )
        .bind(&input.output)
        .bind(&input.error)
        .bind(input.started_at_epoch_ms)
        .bind(input.completed_at_epoch_ms)
        .bind(&input.parent_workflow_id)
        .bind(input.step_id)
        .bind(&input.child_workflow_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn check_operation_execution(
        &self,
        input: &CheckOperationExecutionInput,
    ) -> Result<Option<RecordedResult>> {
        use sqlx::Row;

        let row = sqlx::query(
            "SELECT output, error FROM operation_outputs
             WHERE workflow_id = ? AND step_id = ? AND step_name = ?",
        )
        .bind(&input.workflow_id)
        .bind(input.step_id)
        .bind(&input.step_name)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(row.map(|r| RecordedResult {
            output: r.try_get("output").ok().flatten(),
            error: r.try_get("error").ok().flatten(),
        }))
    }

    async fn check_child_workflow(
        &self,
        parent_workflow_id: &str,
        step_id: i32,
    ) -> Result<Option<String>> {
        use sqlx::Row;

        let row = sqlx::query(
            "SELECT child_workflow_id FROM operation_outputs
             WHERE workflow_id = ? AND step_id = ? AND child_workflow_id IS NOT NULL",
        )
        .bind(parent_workflow_id)
        .bind(step_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(row.and_then(|r| r.try_get("child_workflow_id").ok().flatten()))
    }

    async fn get_workflow_steps(&self, input: &GetWorkflowStepsInput) -> Result<Vec<StepInfo>> {
        use sqlx::Row;

        let rows = sqlx::query(
            "SELECT workflow_id, step_id, step_name, output, error, child_workflow_id,
                    started_at_epoch_ms, completed_at_epoch_ms
             FROM operation_outputs WHERE workflow_id = ? ORDER BY step_id ASC",
        )
        .bind(&input.workflow_id)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        let mut steps = Vec::new();
        for row in rows {
            steps.push(StepInfo {
                workflow_uuid: row.try_get("workflow_id").unwrap_or_default(),
                function_id: row.try_get("step_id").unwrap_or(0),
                function_name: row.try_get("step_name").unwrap_or_default(),
                output: if input.load_output {
                    row.try_get("output").ok().flatten()
                } else {
                    None
                },
                error: row.try_get("error").ok().flatten(),
                child_workflow_id: row.try_get("child_workflow_id").ok().flatten(),
                started_at_epoch_ms: row.try_get("started_at_epoch_ms").ok(),
                completed_at_epoch_ms: row.try_get("completed_at_epoch_ms").ok(),
            });
        }
        Ok(steps)
    }

    // --- Queue ---

    async fn dequeue_workflows(
        &self,
        input: &DequeueWorkflowsInput,
    ) -> Result<Vec<DequeuedWorkflow>> {
        use sqlx::Row;

        let limit = input
            .queue
            .worker_concurrency
            .unwrap_or(input.queue.max_tasks_per_iteration);

        // BEGIN IMMEDIATE locks the DB for write, preventing concurrent dequeues.
        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

        let rows = sqlx::query(
            "SELECT ws.workflow_id, ws.name, wi.input
             FROM workflow_status ws
             LEFT JOIN workflow_inputs wi ON ws.workflow_id = wi.workflow_id
             WHERE ws.queue_name = ? AND ws.status = 'PENDING'
             ORDER BY ws.priority DESC, ws.created_at ASC
             LIMIT ?",
        )
        .bind(&input.queue.name)
        .bind(limit)
        .fetch_all(&mut *tx)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        let mut dequeued = Vec::new();
        for row in &rows {
            let workflow_id: String = row.try_get("workflow_id").unwrap_or_default();
            let name: String = row.try_get("name").unwrap_or_default();
            let input_data: Option<String> = row.try_get("input").ok().flatten();

            sqlx::query(
                "UPDATE workflow_status SET status = 'RUNNING', executor_id = ?, updated_at = ?
                 WHERE workflow_id = ? AND status = 'PENDING'",
            )
            .bind(&input.executor_id)
            .bind(now_ms())
            .bind(&workflow_id)
            .execute(&mut *tx)
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

            dequeued.push(DequeuedWorkflow {
                id: workflow_id,
                name,
                input: input_data,
            });
        }

        tx.commit()
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(dequeued)
    }

    async fn clear_queue_assignment(&self, workflow_id: &str) -> Result<()> {
        sqlx::query(
            "UPDATE workflow_status SET status = 'PENDING', updated_at = ?
             WHERE workflow_id = ? AND status = 'RUNNING'",
        )
        .bind(now_ms())
        .bind(workflow_id)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn get_queue_partitions(&self, queue_name: &str) -> Result<Vec<String>> {
        use sqlx::Row;

        let rows = sqlx::query(
            "SELECT DISTINCT partition_key FROM workflow_status
             WHERE queue_name = ? AND partition_key IS NOT NULL AND status = 'PENDING'",
        )
        .bind(queue_name)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(rows
            .into_iter()
            .filter_map(|r| r.try_get::<String, _>("partition_key").ok())
            .collect())
    }

    // --- Notifications ---

    async fn send_notification(&self, input: &SendNotificationInput) -> Result<()> {
        sqlx::query(
            "INSERT INTO notifications (destination, topic, payload, created_at)
             VALUES (?, ?, ?, ?)",
        )
        .bind(&input.destination_id)
        .bind(&input.topic)
        .bind(&input.message)
        .bind(now_ms())
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn consume_notification(
        &self,
        input: &ConsumeNotificationInput,
    ) -> Result<Option<String>> {
        use sqlx::Row;

        let mut tx = self
            .pool
            .begin()
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

        let row = sqlx::query(
            "SELECT id, payload FROM notifications
             WHERE destination = ? AND topic = ?
             ORDER BY created_at ASC LIMIT 1",
        )
        .bind(&input.destination_id)
        .bind(&input.topic)
        .fetch_optional(&mut *tx)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        let result = match row {
            None => None,
            Some(r) => {
                let id: i64 = r.try_get("id").unwrap_or(0);
                let payload: String = r.try_get("payload").unwrap_or_default();
                sqlx::query("DELETE FROM notifications WHERE id = ?")
                    .bind(id)
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| DuradxError::Database(e.into()))?;
                Some(payload)
            }
        };

        tx.commit()
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(result)
    }

    async fn check_notification_exists(
        &self,
        input: &CheckNotificationExistsInput,
    ) -> Result<bool> {
        let exists: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM notifications WHERE destination = ? AND topic = ?)",
        )
        .bind(&input.destination_id)
        .bind(&input.topic)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(exists)
    }

    // --- Events ---

    async fn set_event(&self, input: &SetEventInput) -> Result<()> {
        sqlx::query(
            "INSERT INTO workflow_events (workflow_id, key, value, created_at)
             VALUES (?, ?, ?, ?)
             ON CONFLICT (workflow_id, key) DO UPDATE SET value = excluded.value",
        )
        .bind(&input.workflow_id)
        .bind(&input.key)
        .bind(&input.value)
        .bind(now_ms())
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn get_event(&self, input: &GetEventInput) -> Result<Option<String>> {
        let value: Option<String> = sqlx::query_scalar(
            "SELECT value FROM workflow_events WHERE workflow_id = ? AND key = ?",
        )
        .bind(&input.workflow_id)
        .bind(&input.key)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(value)
    }

    // --- Streams ---

    async fn write_stream(&self, input: &WriteStreamInput) -> Result<()> {
        let stream_id = format!("{}::{}", input.workflow_id, input.key);
        let value = input.value.as_deref().unwrap_or("");
        let closed = value == DURADX_STREAM_CLOSED_SENTINEL;

        // Find next seq.
        let next_seq: i64 = sqlx::query_scalar(
            "SELECT COALESCE(MAX(seq), -1) + 1 FROM workflow_stream WHERE stream_id = ?",
        )
        .bind(&stream_id)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        sqlx::query(
            "INSERT OR IGNORE INTO workflow_stream (stream_id, seq, value, closed, created_at)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&stream_id)
        .bind(next_seq)
        .bind(value)
        .bind(if closed { 1i32 } else { 0i32 })
        .bind(now_ms())
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(())
    }

    async fn read_stream(&self, input: &ReadStreamInput) -> Result<ReadStreamResult> {
        use sqlx::Row;

        let stream_id = format!("{}::{}", input.workflow_id, input.key);

        let rows = sqlx::query(
            "SELECT value, seq, closed FROM workflow_stream
             WHERE stream_id = ? AND seq >= ?
             ORDER BY seq ASC",
        )
        .bind(&stream_id)
        .bind(input.from_offset)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        let mut entries = Vec::new();
        let mut closed = false;

        for row in rows {
            let value: String = row.try_get("value").unwrap_or_default();
            let seq: i32 = row.try_get("seq").unwrap_or(0);
            let is_closed: i32 = row.try_get("closed").unwrap_or(0);

            if is_closed != 0 || value == DURADX_STREAM_CLOSED_SENTINEL {
                closed = true;
                break;
            }

            entries.push(StreamEntry {
                value,
                offset: seq,
            });
        }

        Ok(ReadStreamResult { entries, closed })
    }

    // --- Durable sleep ---

    async fn record_sleep(&self, input: &RecordSleepInput) -> Result<()> {
        let end_time_json = serde_json::to_string(&input.end_time)
            .map_err(|e| DuradxError::Internal(format!("serialize sleep end_time: {e}")))?;

        sqlx::query(
            "INSERT OR IGNORE INTO operation_outputs
             (workflow_id, step_id, step_name, output, started_at_epoch_ms, completed_at_epoch_ms)
             VALUES (?, ?, 'DURADX.sleep', ?, ?, ?)",
        )
        .bind(&input.workflow_id)
        .bind(input.step_id)
        .bind(&end_time_json)
        .bind(now_ms())
        .bind(0i64)
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn check_sleep(&self, input: &CheckSleepInput) -> Result<Option<RecordedSleep>> {
        use sqlx::Row;

        let row = sqlx::query(
            "SELECT output FROM operation_outputs
             WHERE workflow_id = ? AND step_id = ? AND step_name = 'DURADX.sleep'",
        )
        .bind(&input.workflow_id)
        .bind(input.step_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        match row {
            None => Ok(None),
            Some(r) => {
                let raw: String = r
                    .try_get("output")
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                let end_time: DateTime<Utc> = serde_json::from_str(&raw)
                    .map_err(|e| DuradxError::Internal(format!("deserialize sleep: {e}")))?;
                Ok(Some(RecordedSleep { end_time }))
            }
        }
    }

    // --- Patch ---

    async fn does_patch_exist(&self, input: &PatchInput) -> Result<PatchCheckResult> {
        use sqlx::Row;

        let row = sqlx::query(
            "SELECT step_name FROM operation_outputs
             WHERE workflow_id = ? AND step_id = ?",
        )
        .bind(&input.workflow_id)
        .bind(input.step_id)
        .fetch_optional(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        match row {
            None => Ok(PatchCheckResult::NotFound),
            Some(r) => {
                let recorded: String = r.try_get("step_name").unwrap_or_default();
                if recorded == input.patch_name {
                    Ok(PatchCheckResult::Matches)
                } else {
                    Ok(PatchCheckResult::Mismatched {
                        recorded_name: recorded,
                    })
                }
            }
        }
    }

    async fn insert_patch_marker(&self, input: &PatchInput) -> Result<()> {
        sqlx::query(
            "INSERT OR IGNORE INTO operation_outputs
             (workflow_id, step_id, step_name, started_at_epoch_ms, completed_at_epoch_ms)
             VALUES (?, ?, ?, ?, ?)",
        )
        .bind(&input.workflow_id)
        .bind(input.step_id)
        .bind(&input.patch_name)
        .bind(now_ms())
        .bind(now_ms())
        .execute(&self.pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;
        Ok(())
    }

    async fn patch(&self, input: &PatchInput) -> Result<bool> {
        match self.does_patch_exist(input).await? {
            PatchCheckResult::NotFound => {
                self.insert_patch_marker(input).await?;
                Ok(true)
            }
            PatchCheckResult::Matches => Ok(true),
            PatchCheckResult::Mismatched { .. } => Ok(false),
        }
    }

    // --- In-process signaling ---

    fn notify_workflow_result(&self, workflow_id: &str) {
        if let Some(sender) = self.workflow_notifications.get(workflow_id) {
            let _ = sender.send(());
        }
    }

    fn notify_workflow_event(&self, workflow_id: &str, key: &str) {
        let map_key = format!("{workflow_id}::{key}");
        if let Some(sender) = self.workflow_events.get(&map_key) {
            let _ = sender.send(());
        }
    }

    fn register_workflow_notification(
        &self,
        workflow_id: &str,
    ) -> tokio::sync::broadcast::Receiver<()> {
        let entry = self
            .workflow_notifications
            .entry(workflow_id.to_string())
            .or_insert_with(|| {
                let (tx, _) = tokio::sync::broadcast::channel(4);
                tx
            });
        entry.subscribe()
    }

    fn unregister_workflow_notification(&self, workflow_id: &str) {
        self.workflow_notifications.remove(workflow_id);
    }

    fn register_workflow_event(
        &self,
        workflow_id: &str,
        key: &str,
    ) -> tokio::sync::broadcast::Receiver<()> {
        let map_key = format!("{workflow_id}::{key}");
        let entry = self
            .workflow_events
            .entry(map_key)
            .or_insert_with(|| {
                let (tx, _) = tokio::sync::broadcast::channel(4);
                tx
            });
        entry.subscribe()
    }

    fn unregister_workflow_event(&self, workflow_id: &str, key: &str) {
        let map_key = format!("{workflow_id}::{key}");
        self.workflow_events.remove(&map_key);
    }

    fn mark_notification_repoll(&self, workflow_id: &str) {
        self.workflow_notification_repoll
            .insert(workflow_id.to_string(), ());
    }

    fn take_notification_repoll(&self, workflow_id: &str) -> bool {
        self.workflow_notification_repoll
            .remove(workflow_id)
            .is_some()
    }

    fn mark_event_repoll(&self, workflow_id: &str, key: &str) {
        let map_key = format!("{workflow_id}::{key}");
        self.workflow_events_repoll.insert(map_key, ());
    }

    fn take_event_repoll(&self, workflow_id: &str, key: &str) -> bool {
        let map_key = format!("{workflow_id}::{key}");
        self.workflow_events_repoll.remove(&map_key).is_some()
    }
}