// CockroachDB database backend for duradx.
//
// CockroachDB speaks the PostgreSQL wire protocol (pgwire) so we reuse
// `sqlx::PgPool` as the driver. Key differences from plain Postgres:
//
// - No LISTEN/NOTIFY: replaced by a 500ms polling loop
// - Serialization errors (SQLSTATE 40001) are retried with exponential backoff
// - `cockroachdb://` URL prefix is rewritten to `postgresql://` for sqlx
// - Migrations skip pg_notify() trigger installation

use crate::db::backend::DatabaseBackend;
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
use crate::db::queries::stream::{ReadStreamInput, ReadStreamResult, WriteStreamInput};
use crate::db::queries::workflow::{
    ForkWorkflowInput, GarbageCollectInput, InsertWorkflowInput, InsertWorkflowResult,
    ListWorkflowsInput, MetricData, UpdateWorkflowOutcomeInput,
};
use crate::db::SystemDatabase;
use crate::error::{DuradxError, Result};
use crate::workflow::{StepInfo, WorkflowStatus, WorkflowStatusType};
use async_trait::async_trait;
use dashmap::DashMap;
use sqlx::PgPool;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

// ---------------------------------------------------------------------------
// Retry helper for CockroachDB serialization errors (SQLSTATE 40001)
// ---------------------------------------------------------------------------

/// Maximum number of retries for serialization errors.
const CRDB_MAX_RETRIES: u32 = 5;

/// Base backoff delay for serialization error retries (ms).
const CRDB_BACKOFF_BASE_MS: u64 = 50;

/// Detect whether a `DuradxError` wraps a CockroachDB serialization failure (SQLSTATE 40001).
fn is_serialization_error(err: &DuradxError) -> bool {
    match err {
        DuradxError::Database(ref e) => {
            if let sqlx::Error::Database(ref db_err) = *e {
                return db_err.code().map(|c| c.as_ref() == "40001").unwrap_or(false);
            }
            false
        }
        _ => false,
    }
}

// ---------------------------------------------------------------------------
// CockroachDbBackend
// ---------------------------------------------------------------------------

/// CockroachDB storage backend.
///
/// Delegates all query execution to an inner `SystemDatabase` built from the
/// CockroachDB pool (after rewriting `cockroachdb://` → `postgresql://`).
/// LISTEN/NOTIFY is replaced by a 500ms polling loop.
pub struct CockroachDbBackend {
    /// Inner SystemDatabase built from the CockroachDB pool.
    /// Has `cockroachdb_backend: None` to avoid a reference cycle.
    inner: Arc<SystemDatabase>,

    /// Raw pool reference kept for the polling loop queries.
    pool: PgPool,

    pub(crate) launched: AtomicBool,
    pub(crate) notification_shutdown: Notify,
    pub(crate) workflow_notifications: DashMap<String, tokio::sync::broadcast::Sender<()>>,
    pub(crate) workflow_notification_repoll: DashMap<String, ()>,
    pub(crate) workflow_events: DashMap<String, tokio::sync::broadcast::Sender<()>>,
    pub(crate) workflow_events_repoll: DashMap<String, ()>,
}

impl CockroachDbBackend {
    /// Create a `CockroachDbBackend` from an already-connected `PgPool` and schema name.
    ///
    /// Called from `SystemDatabase::new_cockroachdb()` after migrations have been run.
    pub fn new_with_pool(pool: PgPool, schema: String) -> Self {
        let inner_db = SystemDatabase::from_pg_pool(pool.clone(), schema, true);
        Self {
            inner: Arc::new(inner_db),
            pool,
            launched: AtomicBool::new(false),
            notification_shutdown: Notify::new(),
            workflow_notifications: DashMap::new(),
            workflow_notification_repoll: DashMap::new(),
            workflow_events: DashMap::new(),
            workflow_events_repoll: DashMap::new(),
        }
    }

    /// Start the polling loop for in-process notification signaling.
    ///
    /// CockroachDB does not support LISTEN/NOTIFY, so we poll `workflow_status`
    /// every 500 ms and fire broadcast channels when workflows complete or events appear.
    pub fn start_polling_loop(self: &Arc<Self>, cancel: CancellationToken) {
        if self.launched.swap(true, Ordering::SeqCst) {
            return; // already started
        }

        let backend = Arc::clone(self);
        let schema = self.inner.schema().to_string();

        tokio::spawn(async move {
            let interval = Duration::from_millis(500);
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(interval) => {}
                }

                // Fire workflow completion waiters.
                let workflow_ids: Vec<String> = backend
                    .workflow_notifications
                    .iter()
                    .map(|e| e.key().clone())
                    .collect();

                for wf_id in workflow_ids {
                    let q = format!(
                        "SELECT status FROM {schema}.workflow_status WHERE workflow_uuid = $1"
                    );
                    let status = sqlx::query_scalar::<_, String>(&q)
                        .bind(&wf_id)
                        .fetch_optional(&backend.pool)
                        .await;

                    match status {
                        Ok(Some(s))
                            if matches!(
                                s.as_str(),
                                "SUCCESS"
                                    | "ERROR"
                                    | "CANCELLED"
                                    | "MAX_RECOVERY_ATTEMPTS_EXCEEDED"
                            ) =>
                        {
                            if let Some(sender) = backend.workflow_notifications.get(&wf_id) {
                                let _ = sender.send(());
                            }
                        }
                        Err(e) => {
                            debug!(workflow_id = %wf_id, error = %e, "cockroachdb polling error");
                        }
                        _ => {}
                    }
                }

                // Fire workflow event waiters.
                let event_keys: Vec<String> = backend
                    .workflow_events
                    .iter()
                    .map(|e| e.key().clone())
                    .collect();

                for map_key in event_keys {
                    if let Some((wf_id, key)) = map_key.split_once("::") {
                        let q = format!(
                            "SELECT EXISTS(SELECT 1 FROM {schema}.workflow_events \
                             WHERE workflow_uuid = $1 AND key = $2)"
                        );
                        let exists =
                            sqlx::query_scalar::<_, bool>(&q)
                                .bind(wf_id)
                                .bind(key)
                                .fetch_one(&backend.pool)
                                .await;

                        match exists {
                            Ok(true) => {
                                if let Some(sender) = backend.workflow_events.get(&map_key) {
                                    let _ = sender.send(());
                                }
                            }
                            Err(e) => {
                                debug!(key = %map_key, error = %e, "cockroachdb event polling error");
                            }
                            _ => {}
                        }
                    }
                }
            }
            info!("CockroachDB polling loop stopped");
        });
    }
}

// ---------------------------------------------------------------------------
// DatabaseBackend implementation
// ---------------------------------------------------------------------------

#[async_trait]
impl DatabaseBackend for CockroachDbBackend {
    // --- Schema / lifecycle ---

    async fn migrate(&self) -> Result<()> {
        // Migrations are run before CockroachDbBackend is constructed.
        Ok(())
    }

    fn schema(&self) -> &str {
        self.inner.schema()
    }

    // --- Workflow status ---

    async fn insert_workflow_status(
        &self,
        input: InsertWorkflowInput,
    ) -> Result<InsertWorkflowResult> {
        for attempt in 0..CRDB_MAX_RETRIES {
            let result = self.inner.insert_workflow_status_auto(input.clone()).await;
            match result {
                Ok(r) => return Ok(r),
                Err(ref e) if is_serialization_error(e) => {
                    let delay = CRDB_BACKOFF_BASE_MS * (1 << attempt);
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                    warn!(attempt, "cockroachdb serialization retry (insert_workflow_status)");
                }
                Err(e) => return Err(e),
            }
        }
        Err(DuradxError::Internal(
            "cockroachdb: max retries exceeded on insert_workflow_status".to_string(),
        ))
    }

    async fn update_workflow_outcome(&self, input: &UpdateWorkflowOutcomeInput) -> Result<()> {
        self.inner.update_workflow_outcome(input).await
    }

    async fn list_workflows(&self, input: &ListWorkflowsInput) -> Result<Vec<WorkflowStatus>> {
        self.inner.list_workflows(input).await
    }

    async fn cancel_workflow(&self, workflow_id: &str) -> Result<()> {
        self.inner.cancel_workflow(workflow_id).await
    }

    async fn resume_workflow(&self, workflow_id: &str) -> Result<()> {
        self.inner.resume_workflow(workflow_id).await
    }

    async fn fork_workflow(&self, input: &ForkWorkflowInput) -> Result<String> {
        self.inner.fork_workflow(input).await
    }

    async fn cancel_all_before(&self, cutoff_epoch_ms: i64) -> Result<()> {
        self.inner.cancel_all_before(cutoff_epoch_ms).await
    }

    async fn garbage_collect_workflows(&self, input: &GarbageCollectInput) -> Result<u64> {
        self.inner.garbage_collect_workflows(input).await
    }

    async fn get_metrics(
        &self,
        start_epoch_ms: i64,
        end_epoch_ms: i64,
    ) -> Result<Vec<MetricData>> {
        self.inner.get_metrics(start_epoch_ms, end_epoch_ms).await
    }

    async fn get_workflow_status_type(
        &self,
        workflow_id: &str,
    ) -> Result<Option<WorkflowStatusType>> {
        let input = ListWorkflowsInput {
            workflow_ids: vec![workflow_id.to_string()],
            limit: Some(1),
            ..Default::default()
        };
        let rows = self.inner.list_workflows(&input).await?;
        Ok(rows.into_iter().next().and_then(|ws| {
            let status_type = WorkflowStatusType::from_str_db(&ws.status);
            if status_type.is_none() {
                warn!(workflow_id, status = %ws.status, "unknown workflow status string");
            }
            status_type
        }))
    }

    async fn await_workflow_result(
        &self,
        workflow_id: &str,
        poll_interval: Option<Duration>,
    ) -> Result<Option<String>> {
        self.inner
            .await_workflow_result(workflow_id, poll_interval)
            .await
    }

    // --- Operation checkpoints ---

    async fn record_operation_result(&self, input: &RecordOperationResultInput) -> Result<()> {
        self.inner.record_operation_result(input).await
    }

    async fn record_child_workflow(&self, input: &RecordChildWorkflowInput) -> Result<()> {
        self.inner.record_child_workflow(input).await
    }

    async fn record_child_get_result(&self, input: &RecordChildGetResultInput) -> Result<()> {
        self.inner.record_child_get_result(input).await
    }

    async fn check_operation_execution(
        &self,
        input: &CheckOperationExecutionInput,
    ) -> Result<Option<RecordedResult>> {
        self.inner.check_operation_execution(input).await
    }

    async fn check_child_workflow(
        &self,
        parent_workflow_id: &str,
        step_id: i32,
    ) -> Result<Option<String>> {
        self.inner
            .check_child_workflow(parent_workflow_id, step_id)
            .await
    }

    async fn get_workflow_steps(&self, input: &GetWorkflowStepsInput) -> Result<Vec<StepInfo>> {
        self.inner.get_workflow_steps(input).await
    }

    // --- Queue ---

    async fn dequeue_workflows(
        &self,
        input: &DequeueWorkflowsInput,
    ) -> Result<Vec<DequeuedWorkflow>> {
        for attempt in 0..CRDB_MAX_RETRIES {
            let result = self.inner.dequeue_workflows(input).await;
            match result {
                Ok(r) => return Ok(r),
                Err(ref e) if is_serialization_error(e) => {
                    let delay = CRDB_BACKOFF_BASE_MS * (1 << attempt);
                    tokio::time::sleep(Duration::from_millis(delay)).await;
                    warn!(attempt, "cockroachdb serialization retry (dequeue_workflows)");
                }
                Err(e) => return Err(e),
            }
        }
        Err(DuradxError::Internal(
            "cockroachdb: max retries exceeded on dequeue_workflows".to_string(),
        ))
    }

    async fn clear_queue_assignment(&self, workflow_id: &str) -> Result<()> {
        self.inner
            .clear_queue_assignment(workflow_id)
            .await
            .map(|_| ())
    }

    async fn get_queue_partitions(&self, queue_name: &str) -> Result<Vec<String>> {
        self.inner.get_queue_partitions(queue_name).await
    }

    // --- Notifications ---

    async fn send_notification(&self, input: &SendNotificationInput) -> Result<()> {
        self.inner.send_notification(input).await
    }

    async fn consume_notification(
        &self,
        input: &ConsumeNotificationInput,
    ) -> Result<Option<String>> {
        self.inner.consume_notification(input).await
    }

    async fn check_notification_exists(
        &self,
        input: &CheckNotificationExistsInput,
    ) -> Result<bool> {
        self.inner.check_notification_exists(input).await
    }

    // --- Events ---

    async fn set_event(&self, input: &SetEventInput) -> Result<()> {
        self.inner.set_event(input).await
    }

    async fn get_event(&self, input: &GetEventInput) -> Result<Option<String>> {
        self.inner.get_event(input).await
    }

    // --- Streams ---

    async fn write_stream(&self, input: &WriteStreamInput) -> Result<()> {
        self.inner.write_stream(input).await
    }

    async fn read_stream(&self, input: &ReadStreamInput) -> Result<ReadStreamResult> {
        self.inner.read_stream(input).await
    }

    // --- Durable sleep ---

    async fn record_sleep(&self, input: &RecordSleepInput) -> Result<()> {
        self.inner.record_sleep(input).await
    }

    async fn check_sleep(&self, input: &CheckSleepInput) -> Result<Option<RecordedSleep>> {
        self.inner.check_sleep(input).await
    }

    // --- Patch ---

    async fn does_patch_exist(&self, input: &PatchInput) -> Result<PatchCheckResult> {
        self.inner.does_patch_exist(input).await
    }

    async fn insert_patch_marker(&self, input: &PatchInput) -> Result<()> {
        self.inner.insert_patch_marker(input).await
    }

    async fn patch(&self, input: &PatchInput) -> Result<bool> {
        self.inner.patch(input).await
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
        use tokio::sync::broadcast;
        let entry = self
            .workflow_notifications
            .entry(workflow_id.to_string())
            .or_insert_with(|| broadcast::channel(16).0);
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
        use tokio::sync::broadcast;
        let map_key = format!("{workflow_id}::{key}");
        let entry = self
            .workflow_events
            .entry(map_key)
            .or_insert_with(|| broadcast::channel(16).0);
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