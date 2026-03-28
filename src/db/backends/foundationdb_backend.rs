// FoundationDB database backend for duradx.
//
// Enabled via `features = ["foundationdb"]` in Cargo.toml.
// Provides a distributed key-value alternative to PostgreSQL using
// FoundationDB with key prefix namespacing as logical tables.
//
// URL scheme: fdb:///path/to/cluster.file  or  fdb://  (uses default cluster file)
//
// Key namespaces (prefixes):
//   wf/   - workflow status rows (JSON)
//   op/   - step checkpoint records (JSON)
//   nt/   - pending notifications (JSON)
//   ev/   - workflow event values (JSON)
//   qu/   - queue entries ordered by priority+time (JSON)
//   st/   - durable append-only stream entries (JSON)
//   sl/   - durable sleep records (JSON)
//   pk/   - workflow patch markers (JSON)
//   mt/   - schema metadata
//
// Concurrency model: FoundationDB handles MVCC and serializable transactions
// natively. All mutating operations use `db.run()` which auto-retries on
// conflict. Read-only operations use snapshot reads for performance.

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
use foundationdb::{api::FdbApiBuilder, Database, RangeOption};
use futures_util::TryStreamExt;
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Notify;
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Key prefix constants
// ---------------------------------------------------------------------------

const PFX_META: &str = "mt/";
const PFX_WORKFLOW: &str = "wf/";
const PFX_OPERATION: &str = "op/";
const PFX_NOTIFICATION: &str = "nt/";
const PFX_EVENT: &str = "ev/";
const PFX_QUEUE: &str = "qu/";
const PFX_STREAM: &str = "st/";
const PFX_SLEEP: &str = "sl/";
const PFX_PATCH: &str = "pk/";

const CURRENT_SCHEMA_VERSION: u64 = 1;
const SCHEMA_VERSION_KEY: &str = "mt/schema_version";

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before epoch")
        .as_millis() as i64
}

fn fdb_err(msg: String) -> DuradxError {
    DuradxError::Internal(msg)
}

fn json_err(e: serde_json::Error) -> DuradxError {
    DuradxError::Serialization(e.to_string())
}

/// Return the FDB range end key for a given prefix (prefix with trailing 0xFF).
fn prefix_end(prefix: &str) -> Vec<u8> {
    let mut end = prefix.as_bytes().to_vec();
    end.push(0xFF);
    end
}

/// Parse cluster file path from a `fdb://` URL.
fn parse_fdb_url(url: &str) -> Option<String> {
    let stripped = url.strip_prefix("fdb://")?;
    if stripped.is_empty() {
        None
    } else {
        Some(stripped.to_string())
    }
}

// ---------------------------------------------------------------------------
// Internal row types (private storage format)
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize, Clone)]
struct WorkflowStatusRow {
    workflow_id: String,
    workflow_name: String,
    status: String,
    executor_id: Option<String>,
    application_version: Option<String>,
    application_id: Option<String>,
    queue_name: Option<String>,
    class_name: Option<String>,
    config_name: Option<String>,
    authenticated_user: Option<String>,
    assumed_role: Option<String>,
    authenticated_roles: Option<String>,
    recovery_attempts: i64,
    max_retries: i32,
    owner_xid: Option<String>,
    created_at_epoch_ms: i64,
    updated_at_epoch_ms: i64,
    started_at_epoch_ms: Option<i64>,
    output: Option<String>,
    error: Option<String>,
    inputs: Option<String>,
    workflow_timeout_ms: Option<i64>,
    workflow_deadline_epoch_ms: Option<i64>,
    deduplication_id: Option<String>,
    priority: i32,
    queue_partition_key: Option<String>,
    forked_from: Option<String>,
    parent_workflow_id: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct OperationRow {
    workflow_id: String,
    step_id: i32,
    step_name: String,
    output: Option<String>,
    error: Option<String>,
    child_workflow_id: Option<String>,
    #[serde(default)]
    is_child_get_result: bool,
    started_at_epoch_ms: i64,
    completed_at_epoch_ms: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct NotificationRow {
    destination_id: String,
    topic: String,
    message: Option<String>,
    created_at_epoch_ms: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct EventRow {
    workflow_id: String,
    function_id: i32,
    key: String,
    value: Option<String>,
    created_at_epoch_ms: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct QueueRow {
    id: String,
    workflow_id: String,
    workflow_name: String,
    queue_name: Option<String>,
    executor_id: Option<String>,
    priority: i32,
    deduplication_id: Option<String>,
    partition_key: Option<String>,
    inputs: Option<String>,
    created_at_epoch_ms: i64,
    updated_at_epoch_ms: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct StreamRow {
    workflow_id: String,
    key: String,
    seq: i64,
    value: Option<String>,
    closed: bool,
    created_at_epoch_ms: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct SleepRow {
    workflow_id: String,
    step_id: i32,
    end_time_epoch_ms: i64,
    created_at_epoch_ms: i64,
}

#[derive(Debug, Serialize, Deserialize, Clone)]
struct PatchRow {
    workflow_id: String,
    step_id: i32,
    patch_name: String,
    created_at_epoch_ms: i64,
}

// ---------------------------------------------------------------------------
// FoundationDbBackend
// ---------------------------------------------------------------------------

/// FoundationDB storage backend.
///
/// Uses a flat key-value namespace with prefix-based logical tables.
/// All values are JSON-encoded. LISTEN/NOTIFY is replaced by a polling loop.
pub struct FoundationDbBackend {
    db: Database,
    pub(crate) schema: String,
    pub(crate) launched: AtomicBool,
    pub(crate) notification_shutdown: Notify,
    pub(crate) workflow_notifications: DashMap<String, tokio::sync::broadcast::Sender<()>>,
    pub(crate) workflow_notification_repoll: DashMap<String, ()>,
    pub(crate) workflow_events: DashMap<String, tokio::sync::broadcast::Sender<()>>,
    pub(crate) workflow_events_repoll: DashMap<String, ()>,
    // Keep the FDB network alive for the lifetime of this backend.
    _network: foundationdb::api::NetworkAutoStop,
}

impl FoundationDbBackend {
    pub fn new(url: &str, schema: &str) -> Result<Self> {
        let cluster_file = parse_fdb_url(url);

        // Boot the FDB network thread. This must be done exactly once per process.
        let network = unsafe {
            FdbApiBuilder::default()
                .build()
                .map_err(|e| DuradxError::Initialization(format!("fdb api init failed: {e}")))?
                .boot()
        }
        .map_err(|e| DuradxError::Initialization(format!("fdb network start failed: {e}")))?;

        let db = match cluster_file {
            Some(ref path) => Database::new(Some(path.as_str()))
                .map_err(|e| DuradxError::Initialization(format!("fdb open failed: {e}")))?,
            None => Database::default()
                .map_err(|e| DuradxError::Initialization(format!("fdb open failed: {e}")))?,
        };

        info!(url, "FoundationDB backend opened");

        Ok(Self {
            db,
            schema: schema.to_string(),
            launched: AtomicBool::new(false),
            notification_shutdown: Notify::new(),
            workflow_notifications: DashMap::new(),
            workflow_notification_repoll: DashMap::new(),
            workflow_events: DashMap::new(),
            workflow_events_repoll: DashMap::new(),
            _network: network,
        })
    }

    // --- Low-level helpers ---

    async fn fdb_get(&self, key: &str) -> Result<Option<Vec<u8>>> {
        let key_bytes = key.as_bytes().to_vec();
        let db = &self.db;
        let result = db
            .run(|trx, _| {
                let key_bytes = key_bytes.clone();
                async move {
                    let val = trx.get(&key_bytes, false).await?;
                    Ok(val.map(|v| v.to_vec()))
                }
            })
            .await
            .map_err(|e| fdb_err(format!("fdb get: {e}")))?;
        Ok(result)
    }

    async fn fdb_set(&self, key: &str, value: &[u8]) -> Result<()> {
        let key_bytes = key.as_bytes().to_vec();
        let value_bytes = value.to_vec();
        let db = &self.db;
        db.run(|trx, _| {
            let key_bytes = key_bytes.clone();
            let value_bytes = value_bytes.clone();
            async move {
                trx.set(&key_bytes, &value_bytes);
                Ok(())
            }
        })
        .await
        .map_err(|e| fdb_err(format!("fdb set: {e}")))?;
        Ok(())
    }

    async fn fdb_delete(&self, key: &str) -> Result<()> {
        let key_bytes = key.as_bytes().to_vec();
        let db = &self.db;
        db.run(|trx, _| {
            let key_bytes = key_bytes.clone();
            async move {
                trx.clear(&key_bytes);
                Ok(())
            }
        })
        .await
        .map_err(|e| fdb_err(format!("fdb clear: {e}")))?;
        Ok(())
    }

    async fn fdb_get_json<T: for<'de> Deserialize<'de>>(&self, key: &str) -> Result<Option<T>> {
        match self.fdb_get(key).await? {
            None => Ok(None),
            Some(bytes) => {
                let val: T = serde_json::from_slice(&bytes).map_err(json_err)?;
                Ok(Some(val))
            }
        }
    }

    async fn fdb_set_json<T: Serialize>(&self, key: &str, value: &T) -> Result<()> {
        let bytes = serde_json::to_vec(value).map_err(json_err)?;
        self.fdb_set(key, &bytes).await
    }

    /// Prefix scan: returns all (key_str, parsed_value) pairs where key starts with `prefix`.
    async fn fdb_prefix_scan<T: for<'de> Deserialize<'de>>(
        &self,
        prefix: &str,
    ) -> Result<Vec<(String, T)>> {
        let begin = prefix.as_bytes().to_vec();
        let end = prefix_end(prefix);
        let db = &self.db;

        let kvs = db
            .run(|trx, _| {
                let begin = begin.clone();
                let end = end.clone();
                async move {
                    let range_opt = RangeOption::from((begin.as_slice(), end.as_slice()));
                    let mut stream = trx.get_ranges_keyvalues(range_opt, false);
                    let mut result: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
                    while let Some(kv) = stream.try_next().await? {
                        result.push((kv.key().to_vec(), kv.value().to_vec()));
                    }
                    Ok(result)
                }
            })
            .await
            .map_err(|e| fdb_err(format!("fdb prefix_scan: {e}")))?;

        let mut results = Vec::new();
        for (k, v) in kvs {
            let key_str = String::from_utf8_lossy(&k).to_string();
            let val: T = serde_json::from_slice(&v).map_err(json_err)?;
            results.push((key_str, val));
        }
        Ok(results)
    }

    /// Start the polling loop for in-process signaling (replaces LISTEN/NOTIFY).
    pub fn start_polling_loop(self: &std::sync::Arc<Self>, cancel: CancellationToken) {
        if self.launched.swap(true, Ordering::SeqCst) {
            return;
        }
        let backend = std::sync::Arc::clone(self);
        tokio::spawn(async move {
            let interval = Duration::from_millis(500);
            loop {
                tokio::select! {
                    _ = cancel.cancelled() => break,
                    _ = tokio::time::sleep(interval) => {}
                }

                // Fire completion notifications.
                let wf_ids: Vec<String> = backend
                    .workflow_notifications
                    .iter()
                    .map(|e| e.key().clone())
                    .collect();

                for wf_id in wf_ids {
                    let key = Self::wf_key(&wf_id);
                    if let Ok(Some(row)) =
                        backend.fdb_get_json::<WorkflowStatusRow>(&key).await
                    {
                        if matches!(
                            row.status.as_str(),
                            "SUCCESS" | "ERROR" | "CANCELLED" | "MAX_RECOVERY_ATTEMPTS_EXCEEDED"
                        ) {
                            if let Some(sender) = backend.workflow_notifications.get(&wf_id) {
                                let _ = sender.send(());
                            }
                        }
                    }
                }

                // Fire event notifications.
                let ev_keys: Vec<String> = backend
                    .workflow_events
                    .iter()
                    .map(|e| e.key().clone())
                    .collect();

                for map_key in ev_keys {
                    if let Some((wf_id, key)) = map_key.split_once("::") {
                        let ev_key = Self::event_key(wf_id, key);
                        if let Ok(Some(_)) = backend.fdb_get(&ev_key).await {
                            if let Some(sender) = backend.workflow_events.get(&map_key) {
                                let _ = sender.send(());
                            }
                        }
                    }
                }
            }
            info!("FoundationDB polling loop stopped");
        });
    }

    // --- Key helpers ---

    fn wf_key(workflow_id: &str) -> String {
        format!("{PFX_WORKFLOW}{workflow_id}")
    }

    fn op_key(workflow_id: &str, step_id: i32) -> String {
        format!("{PFX_OPERATION}{workflow_id}/{step_id:08}")
    }

    fn op_child_result_key(workflow_id: &str, step_id: i32) -> String {
        format!("{PFX_OPERATION}{workflow_id}/{step_id:08}/child_result")
    }

    fn op_prefix(workflow_id: &str) -> String {
        format!("{PFX_OPERATION}{workflow_id}/")
    }

    fn queue_key(priority: i32, created_ms: i64, id: &str) -> String {
        let prio_inv = 99999i64.saturating_sub(priority as i64).max(0);
        format!("{PFX_QUEUE}{prio_inv:08}/{created_ms:016}/{id}")
    }

    fn stream_key(workflow_id: &str, stream_key: &str, seq: i64) -> String {
        format!("{PFX_STREAM}{workflow_id}/{stream_key}/{seq:016}")
    }

    fn stream_prefix(workflow_id: &str, stream_key: &str) -> String {
        format!("{PFX_STREAM}{workflow_id}/{stream_key}/")
    }

    fn sleep_key(workflow_id: &str, step_id: i32) -> String {
        format!("{PFX_SLEEP}{workflow_id}/{step_id:08}")
    }

    fn patch_key(workflow_id: &str, step_id: i32) -> String {
        format!("{PFX_PATCH}{workflow_id}/{step_id:08}")
    }

    fn notif_key(destination_id: &str, topic: &str) -> String {
        format!("{PFX_NOTIFICATION}{destination_id}/{topic}")
    }

    fn event_key(workflow_id: &str, key: &str) -> String {
        format!("{PFX_EVENT}{workflow_id}/{key}")
    }

    fn row_to_workflow_status(row: WorkflowStatusRow) -> WorkflowStatus {
        WorkflowStatus {
            id: row.workflow_id,
            status: row.status,
            name: row.workflow_name,
            authenticated_user: row.authenticated_user,
            assumed_role: row.assumed_role,
            authenticated_roles: row.authenticated_roles,
            request: None,
            output: row.output,
            error: row.error,
            executor_id: row.executor_id,
            created_at: row.created_at_epoch_ms,
            updated_at: row.updated_at_epoch_ms,
            application_version: row.application_version,
            application_id: row.application_id,
            class_name: row.class_name,
            config_name: row.config_name,
            recovery_attempts: row.recovery_attempts,
            queue_name: row.queue_name,
            workflow_timeout_ms: row.workflow_timeout_ms,
            workflow_deadline_epoch_ms: row.workflow_deadline_epoch_ms,
            inputs: row.inputs,
            started_at_epoch_ms: row.started_at_epoch_ms,
            deduplication_id: row.deduplication_id,
            priority: row.priority,
            queue_partition_key: row.queue_partition_key,
            forked_from: row.forked_from,
            parent_workflow_id: row.parent_workflow_id,
        }
    }

    /// Atomically set-if-absent using a single FDB transaction.
    /// Returns the existing value bytes if the key already exists, or None if newly inserted.
    async fn fdb_set_if_absent(&self, key: &str, value: &[u8]) -> Result<Option<Vec<u8>>> {
        let key_bytes = key.as_bytes().to_vec();
        let value_bytes = value.to_vec();
        let db = &self.db;
        let existing = db
            .run(|trx, _| {
                let key_bytes = key_bytes.clone();
                let value_bytes = value_bytes.clone();
                async move {
                    let existing = trx.get(&key_bytes, false).await?;
                    if existing.is_none() {
                        trx.set(&key_bytes, &value_bytes);
                    }
                    Ok(existing.map(|v| v.to_vec()))
                }
            })
            .await
            .map_err(|e| fdb_err(format!("fdb set_if_absent: {e}")))?;
        Ok(existing)
    }
}

// ---------------------------------------------------------------------------
// DatabaseBackend implementation
// ---------------------------------------------------------------------------

#[async_trait]
impl DatabaseBackend for FoundationDbBackend {
    // --- Schema / lifecycle ---

    async fn migrate(&self) -> Result<()> {
        let version: u64 = match self.fdb_get(SCHEMA_VERSION_KEY).await? {
            None => 0,
            Some(bytes) => {
                let s = String::from_utf8_lossy(&bytes);
                s.parse::<u64>().unwrap_or(0)
            }
        };

        if version < CURRENT_SCHEMA_VERSION {
            self.fdb_set(
                SCHEMA_VERSION_KEY,
                CURRENT_SCHEMA_VERSION.to_string().as_bytes(),
            )
            .await?;
            info!(
                from = version,
                to = CURRENT_SCHEMA_VERSION,
                "FoundationDB schema migrated"
            );
        }
        Ok(())
    }

    fn schema(&self) -> &str {
        &self.schema
    }

    // --- Workflow status ---

    async fn insert_workflow_status(
        &self,
        input: InsertWorkflowInput,
    ) -> Result<InsertWorkflowResult> {
        let wf = &input.status;
        let key = Self::wf_key(&wf.id);
        let now = now_ms();

        let new_row = WorkflowStatusRow {
            workflow_id: wf.id.clone(),
            workflow_name: wf.name.clone(),
            status: wf.status.clone(),
            executor_id: wf.executor_id.clone(),
            application_version: wf.application_version.clone(),
            application_id: wf.application_id.clone(),
            queue_name: wf.queue_name.clone(),
            class_name: wf.class_name.clone(),
            config_name: wf.config_name.clone(),
            authenticated_user: wf.authenticated_user.clone(),
            assumed_role: wf.assumed_role.clone(),
            authenticated_roles: wf.authenticated_roles.clone(),
            recovery_attempts: 0,
            max_retries: input.max_retries,
            owner_xid: input.owner_xid.clone(),
            created_at_epoch_ms: now,
            updated_at_epoch_ms: now,
            started_at_epoch_ms: None,
            output: None,
            error: None,
            inputs: wf.inputs.clone(),
            workflow_timeout_ms: wf.workflow_timeout_ms,
            workflow_deadline_epoch_ms: wf.workflow_deadline_epoch_ms,
            deduplication_id: wf.deduplication_id.clone(),
            priority: wf.priority,
            queue_partition_key: wf.queue_partition_key.clone(),
            forked_from: wf.forked_from.clone(),
            parent_workflow_id: wf.parent_workflow_id.clone(),
        };

        let new_bytes = serde_json::to_vec(&new_row).map_err(json_err)?;
        let existing = self.fdb_set_if_absent(&key, &new_bytes).await?;

        if let Some(existing_bytes) = existing {
            // Already exists — return existing row
            let existing_row: WorkflowStatusRow =
                serde_json::from_slice(&existing_bytes).map_err(json_err)?;
            return Ok(InsertWorkflowResult {
                attempts: existing_row.recovery_attempts as i32,
                status: existing_row.status,
                name: existing_row.workflow_name,
                queue_name: existing_row.queue_name,
                timeout: existing_row
                    .workflow_timeout_ms
                    .map(|ms| Duration::from_millis(ms as u64)),
                workflow_deadline: existing_row.workflow_deadline_epoch_ms,
                owner_xid: existing_row.owner_xid.unwrap_or_default(),
            });
        }

        // Newly inserted — also enqueue
        let queue_id = Uuid::new_v4().to_string();
        let queue_row = QueueRow {
            id: queue_id.clone(),
            workflow_id: wf.id.clone(),
            workflow_name: wf.name.clone(),
            queue_name: wf.queue_name.clone(),
            executor_id: None,
            priority: wf.priority,
            deduplication_id: wf.deduplication_id.clone(),
            partition_key: wf.queue_partition_key.clone(),
            inputs: wf.inputs.clone(),
            created_at_epoch_ms: now,
            updated_at_epoch_ms: now,
        };
        let qkey = Self::queue_key(queue_row.priority, now, &queue_id);
        self.fdb_set_json(&qkey, &queue_row).await?;

        Ok(InsertWorkflowResult {
            attempts: if input.increment_attempts { 1 } else { 0 },
            status: new_row.status,
            name: wf.name.clone(),
            queue_name: wf.queue_name.clone(),
            timeout: wf
                .workflow_timeout_ms
                .map(|ms| Duration::from_millis(ms as u64)),
            workflow_deadline: wf.workflow_deadline_epoch_ms,
            owner_xid: input.owner_xid.unwrap_or_default(),
        })
    }

    async fn update_workflow_outcome(&self, input: &UpdateWorkflowOutcomeInput) -> Result<()> {
        let key = Self::wf_key(&input.workflow_id);
        let mut row: WorkflowStatusRow = self
            .fdb_get_json(&key)
            .await?
            .ok_or_else(|| {
                DuradxError::NotFound(format!("workflow not found: {}", input.workflow_id))
            })?;

        row.status = input.status.clone();
        row.output = input.output.clone();
        row.error = input.error.clone();
        row.updated_at_epoch_ms = now_ms();

        self.fdb_set_json(&key, &row).await?;
        Ok(())
    }

    async fn list_workflows(&self, input: &ListWorkflowsInput) -> Result<Vec<WorkflowStatus>> {
        let all: Vec<(String, WorkflowStatusRow)> =
            self.fdb_prefix_scan(PFX_WORKFLOW).await?;
        let mut results: Vec<WorkflowStatus> = Vec::new();

        for (_, row) in all {
            // Filter by workflow_ids
            if !input.workflow_ids.is_empty() && !input.workflow_ids.contains(&row.workflow_id) {
                continue;
            }
            // Filter by workflow_id_prefix
            if !input.workflow_id_prefix.is_empty()
                && !input
                    .workflow_id_prefix
                    .iter()
                    .any(|p| row.workflow_id.starts_with(p.as_str()))
            {
                continue;
            }
            // Filter by name
            if !input.workflow_name.is_empty()
                && !input.workflow_name.contains(&row.workflow_name)
            {
                continue;
            }
            // Filter by queue
            if !input.queue_name.is_empty() {
                let row_queue = row.queue_name.as_deref().unwrap_or("");
                if !input.queue_name.iter().any(|q| q.as_str() == row_queue) {
                    continue;
                }
            }
            // Filter by status
            if !input.status.is_empty() && !input.status.contains(&row.status) {
                continue;
            }
            // Filter by start/end time
            if let Some(start) = input.start_time {
                if row.created_at_epoch_ms < start {
                    continue;
                }
            }
            if let Some(end) = input.end_time {
                if row.created_at_epoch_ms > end {
                    continue;
                }
            }
            // Filter by executor
            if !input.executor_ids.is_empty() {
                let row_exec = row.executor_id.as_deref().unwrap_or("");
                if !input.executor_ids.iter().any(|e| e.as_str() == row_exec) {
                    continue;
                }
            }
            // Filter by application_version
            if !input.application_version.is_empty() {
                let row_ver = row.application_version.as_deref().unwrap_or("");
                if !input.application_version.iter().any(|v| v.as_str() == row_ver) {
                    continue;
                }
            }
            // Filter by authenticated_user
            if !input.authenticated_user.is_empty() {
                let row_user = row.authenticated_user.as_deref().unwrap_or("");
                if !input.authenticated_user.iter().any(|u| u.as_str() == row_user) {
                    continue;
                }
            }
            // Filter by deduplication_id
            if !input.deduplication_id.is_empty() {
                let row_dedup = row.deduplication_id.as_deref().unwrap_or("");
                if !input.deduplication_id.iter().any(|d| d.as_str() == row_dedup) {
                    continue;
                }
            }

            results.push(Self::row_to_workflow_status(row));
        }

        // Sort
        if input.sort_desc {
            results.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        } else {
            results.sort_by(|a, b| a.created_at.cmp(&b.created_at));
        }

        // Apply offset/limit
        if let Some(offset) = input.offset {
            let skip = offset.max(0) as usize;
            if skip >= results.len() {
                results.clear();
            } else {
                results = results.into_iter().skip(skip).collect();
            }
        }
        if let Some(limit) = input.limit {
            results.truncate(limit.max(0) as usize);
        }

        Ok(results)
    }

    async fn cancel_workflow(&self, workflow_id: &str) -> Result<()> {
        let key = Self::wf_key(workflow_id);
        if let Some(mut row) = self.fdb_get_json::<WorkflowStatusRow>(&key).await? {
            if !matches!(row.status.as_str(), "SUCCESS" | "ERROR" | "CANCELLED") {
                row.status = "CANCELLED".to_string();
                row.updated_at_epoch_ms = now_ms();
                self.fdb_set_json(&key, &row).await?;
            }
        }
        Ok(())
    }

    async fn resume_workflow(&self, workflow_id: &str) -> Result<()> {
        let key = Self::wf_key(workflow_id);
        if let Some(mut row) = self.fdb_get_json::<WorkflowStatusRow>(&key).await? {
            if row.status == "CANCELLED" || row.status == "ERROR" {
                row.status = "PENDING".to_string();
                row.updated_at_epoch_ms = now_ms();
                self.fdb_set_json(&key, &row).await?;

                // Re-enqueue
                let queue_id = Uuid::new_v4().to_string();
                let now = now_ms();
                let queue_row = QueueRow {
                    id: queue_id.clone(),
                    workflow_id: row.workflow_id.clone(),
                    workflow_name: row.workflow_name.clone(),
                    queue_name: row.queue_name.clone(),
                    executor_id: None,
                    priority: row.priority,
                    deduplication_id: row.deduplication_id.clone(),
                    partition_key: row.queue_partition_key.clone(),
                    inputs: row.inputs.clone(),
                    created_at_epoch_ms: now,
                    updated_at_epoch_ms: now,
                };
                let qkey = Self::queue_key(queue_row.priority, now, &queue_id);
                self.fdb_set_json(&qkey, &queue_row).await?;
            }
        }
        Ok(())
    }

    async fn fork_workflow(&self, input: &ForkWorkflowInput) -> Result<String> {
        let src_key = Self::wf_key(&input.original_workflow_id);
        let src_row: WorkflowStatusRow = self
            .fdb_get_json(&src_key)
            .await?
            .ok_or_else(|| {
                DuradxError::NotFound(format!(
                    "fork source not found: {}",
                    input.original_workflow_id
                ))
            })?;

        let new_id = input
            .forked_workflow_id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());
        let now = now_ms();
        let mut new_row = src_row.clone();
        new_row.workflow_id = new_id.clone();
        new_row.status = "PENDING".to_string();
        new_row.recovery_attempts = 0;
        new_row.created_at_epoch_ms = now;
        new_row.updated_at_epoch_ms = now;
        new_row.output = None;
        new_row.error = None;
        new_row.started_at_epoch_ms = None;
        new_row.forked_from = Some(input.original_workflow_id.clone());
        if let Some(ref ver) = input.application_version {
            new_row.application_version = Some(ver.clone());
        }

        self.fdb_set_json(&Self::wf_key(&new_id), &new_row).await?;

        // Copy operation outputs up to start_step
        let src_ops: Vec<(String, OperationRow)> = self
            .fdb_prefix_scan(&Self::op_prefix(&input.original_workflow_id))
            .await?;
        for (_, mut op) in src_ops {
            if op.step_id < input.start_step {
                op.workflow_id = new_id.clone();
                self.fdb_set_json(&Self::op_key(&new_id, op.step_id), &op)
                    .await?;
            }
        }

        // Enqueue the forked workflow
        let queue_id = Uuid::new_v4().to_string();
        let queue_row = QueueRow {
            id: queue_id.clone(),
            workflow_id: new_id.clone(),
            workflow_name: new_row.workflow_name.clone(),
            queue_name: new_row.queue_name.clone(),
            executor_id: None,
            priority: new_row.priority,
            deduplication_id: None,
            partition_key: None,
            inputs: new_row.inputs.clone(),
            created_at_epoch_ms: now,
            updated_at_epoch_ms: now,
        };
        self.fdb_set_json(&Self::queue_key(0, now, &queue_id), &queue_row)
            .await?;

        Ok(new_id)
    }

    async fn cancel_all_before(&self, cutoff_epoch_ms: i64) -> Result<()> {
        let all: Vec<(String, WorkflowStatusRow)> =
            self.fdb_prefix_scan(PFX_WORKFLOW).await?;
        for (key, mut row) in all {
            if row.created_at_epoch_ms < cutoff_epoch_ms
                && !matches!(
                    row.status.as_str(),
                    "SUCCESS" | "ERROR" | "CANCELLED" | "MAX_RECOVERY_ATTEMPTS_EXCEEDED"
                )
            {
                row.status = "CANCELLED".to_string();
                row.updated_at_epoch_ms = now_ms();
                self.fdb_set_json(&key, &row).await?;
            }
        }
        Ok(())
    }

    async fn garbage_collect_workflows(&self, input: &GarbageCollectInput) -> Result<u64> {
        let all: Vec<(String, WorkflowStatusRow)> =
            self.fdb_prefix_scan(PFX_WORKFLOW).await?;
        let mut deleted: u64 = 0;
        let cutoff = input.cutoff_epoch_ms.unwrap_or(0);

        for (key, row) in all {
            let is_terminal = matches!(
                row.status.as_str(),
                "SUCCESS" | "ERROR" | "CANCELLED" | "MAX_RECOVERY_ATTEMPTS_EXCEEDED"
            );
            if is_terminal && row.updated_at_epoch_ms < cutoff {
                self.fdb_delete(&key).await?;
                // Delete associated operations
                let ops: Vec<(String, OperationRow)> = self
                    .fdb_prefix_scan(&Self::op_prefix(&row.workflow_id))
                    .await?;
                for (op_key, _) in ops {
                    self.fdb_delete(&op_key).await?;
                }
                deleted += 1;
            }
        }
        Ok(deleted)
    }

    async fn get_metrics(
        &self,
        start_epoch_ms: i64,
        end_epoch_ms: i64,
    ) -> Result<Vec<MetricData>> {
        let all: Vec<(String, WorkflowStatusRow)> =
            self.fdb_prefix_scan(PFX_WORKFLOW).await?;
        let mut counts: std::collections::HashMap<String, f64> =
            std::collections::HashMap::new();

        for (_, row) in all {
            if row.created_at_epoch_ms >= start_epoch_ms
                && row.created_at_epoch_ms <= end_epoch_ms
            {
                let metric_name = format!(
                    "workflow_executions{{name=\"{}\",status=\"{}\"}}",
                    row.workflow_name, row.status
                );
                *counts.entry(metric_name).or_insert(0.0) += 1.0;
            }
        }

        let metrics: Vec<MetricData> = counts
            .into_iter()
            .map(|(metric_name, value)| MetricData {
                metric_name,
                metric_type: "counter".to_string(),
                value,
            })
            .collect();
        Ok(metrics)
    }

    async fn get_workflow_status_type(
        &self,
        workflow_id: &str,
    ) -> Result<Option<WorkflowStatusType>> {
        let key = Self::wf_key(workflow_id);
        match self.fdb_get_json::<WorkflowStatusRow>(&key).await? {
            None => Ok(None),
            Some(row) => {
                let status_type = WorkflowStatusType::from_str_db(&row.status);
                if status_type.is_none() {
                    warn!(workflow_id, status = %row.status, "unknown workflow status string");
                }
                Ok(status_type)
            }
        }
    }

    async fn await_workflow_result(
        &self,
        workflow_id: &str,
        poll_interval: Option<Duration>,
    ) -> Result<Option<String>> {
        let interval = poll_interval.unwrap_or(Duration::from_millis(200));
        loop {
            let key = Self::wf_key(workflow_id);
            if let Some(row) = self.fdb_get_json::<WorkflowStatusRow>(&key).await? {
                match row.status.as_str() {
                    "SUCCESS" => return Ok(row.output),
                    "ERROR" => {
                        return Err(DuradxError::WorkflowError {
                            message: row
                                .error
                                .unwrap_or_else(|| "workflow failed".to_string()),
                        })
                    }
                    "CANCELLED" => {
                        return Err(DuradxError::Cancelled {
                            workflow_id: workflow_id.to_string(),
                        })
                    }
                    "MAX_RECOVERY_ATTEMPTS_EXCEEDED" => {
                        return Err(DuradxError::MaxRecoveryAttempts {
                            workflow_id: workflow_id.to_string(),
                        })
                    }
                    _ => {}
                }
            }
            tokio::time::sleep(interval).await;
        }
    }

    // --- Operation checkpoints ---

    async fn record_operation_result(&self, input: &RecordOperationResultInput) -> Result<()> {
        let key = Self::op_key(&input.workflow_id, input.step_id);
        let row = OperationRow {
            workflow_id: input.workflow_id.clone(),
            step_id: input.step_id,
            step_name: input.step_name.clone(),
            output: input.output.clone(),
            error: input.error.clone(),
            child_workflow_id: None,
            is_child_get_result: false,
            started_at_epoch_ms: input.started_at_epoch_ms,
            completed_at_epoch_ms: input.completed_at_epoch_ms,
        };
        let bytes = serde_json::to_vec(&row).map_err(json_err)?;
        // Idempotent: set-if-absent
        self.fdb_set_if_absent(&key, &bytes).await?;
        Ok(())
    }

    async fn record_child_workflow(&self, input: &RecordChildWorkflowInput) -> Result<()> {
        let key = Self::op_key(&input.parent_workflow_id, input.step_id);
        let now = now_ms();
        let row = OperationRow {
            workflow_id: input.parent_workflow_id.clone(),
            step_id: input.step_id,
            step_name: input.step_name.clone(),
            output: None,
            error: None,
            child_workflow_id: Some(input.child_workflow_id.clone()),
            is_child_get_result: false,
            started_at_epoch_ms: now,
            completed_at_epoch_ms: now,
        };
        let bytes = serde_json::to_vec(&row).map_err(json_err)?;
        self.fdb_set_if_absent(&key, &bytes).await?;
        Ok(())
    }

    async fn record_child_get_result(&self, input: &RecordChildGetResultInput) -> Result<()> {
        let key = Self::op_child_result_key(&input.parent_workflow_id, input.step_id);
        let row = OperationRow {
            workflow_id: input.parent_workflow_id.clone(),
            step_id: input.step_id,
            step_name: "child_get_result".to_string(),
            output: input.output.clone(),
            error: input.error.clone(),
            child_workflow_id: None,
            is_child_get_result: true,
            started_at_epoch_ms: input.started_at_epoch_ms,
            completed_at_epoch_ms: input.completed_at_epoch_ms,
        };
        let bytes = serde_json::to_vec(&row).map_err(json_err)?;
        self.fdb_set_if_absent(&key, &bytes).await?;
        Ok(())
    }

    async fn check_operation_execution(
        &self,
        input: &CheckOperationExecutionInput,
    ) -> Result<Option<RecordedResult>> {
        let key = Self::op_key(&input.workflow_id, input.step_id);
        match self.fdb_get_json::<OperationRow>(&key).await? {
            None => Ok(None),
            Some(row) => Ok(Some(RecordedResult {
                output: row.output,
                error: row.error,
            })),
        }
    }

    async fn check_child_workflow(
        &self,
        parent_workflow_id: &str,
        step_id: i32,
    ) -> Result<Option<String>> {
        let key = Self::op_key(parent_workflow_id, step_id);
        match self.fdb_get_json::<OperationRow>(&key).await? {
            None => Ok(None),
            Some(row) => Ok(row.child_workflow_id),
        }
    }

    async fn get_workflow_steps(&self, input: &GetWorkflowStepsInput) -> Result<Vec<StepInfo>> {
        let prefix = Self::op_prefix(&input.workflow_id);
        let ops: Vec<(String, OperationRow)> = self.fdb_prefix_scan(&prefix).await?;

        let steps: Vec<StepInfo> = ops
            .into_iter()
            .filter(|(_, row)| !row.is_child_get_result)
            .map(|(_, row)| StepInfo {
                workflow_uuid: row.workflow_id,
                function_id: row.step_id,
                function_name: row.step_name,
                output: row.output,
                error: row.error,
                child_workflow_id: row.child_workflow_id,
                started_at_epoch_ms: Some(row.started_at_epoch_ms),
                completed_at_epoch_ms: Some(row.completed_at_epoch_ms),
            })
            .collect();
        Ok(steps)
    }

    // --- Queue ---

    async fn dequeue_workflows(
        &self,
        input: &DequeueWorkflowsInput,
    ) -> Result<Vec<DequeuedWorkflow>> {
        let all_queue: Vec<(String, QueueRow)> =
            self.fdb_prefix_scan(PFX_QUEUE).await?;
        let mut dequeued: Vec<DequeuedWorkflow> = Vec::new();
        let limit = input.queue.max_tasks_per_iteration as usize;

        for (queue_key, queue_row) in all_queue {
            if dequeued.len() >= limit {
                break;
            }

            // Only take entries for the right queue
            let row_queue = queue_row.queue_name.as_deref().unwrap_or("");
            if row_queue != input.queue.name.as_str() {
                continue;
            }

            // Skip if already assigned to an executor
            if queue_row.executor_id.is_some() {
                continue;
            }

            // Check that workflow is still PENDING
            let wf_key = Self::wf_key(&queue_row.workflow_id);
            let wf_row = match self.fdb_get_json::<WorkflowStatusRow>(&wf_key).await? {
                None => continue,
                Some(r) => r,
            };
            if wf_row.status != "PENDING" {
                self.fdb_delete(&queue_key).await?;
                continue;
            }

            // Partition check
            if let Some(ref partition) = input.queue_partition_key {
                if queue_row.partition_key.as_deref() != Some(partition.as_str()) {
                    continue;
                }
            }

            // Assign executor
            let mut updated_queue = queue_row.clone();
            updated_queue.executor_id = Some(input.executor_id.clone());
            updated_queue.updated_at_epoch_ms = now_ms();
            self.fdb_set_json(&queue_key, &updated_queue).await?;

            // Update workflow status to EXECUTING
            let mut updated_wf = wf_row.clone();
            updated_wf.status = "EXECUTING".to_string();
            updated_wf.executor_id = Some(input.executor_id.clone());
            updated_wf.application_version = Some(input.application_version.clone());
            updated_wf.updated_at_epoch_ms = now_ms();
            updated_wf.started_at_epoch_ms = Some(now_ms());
            self.fdb_set_json(&wf_key, &updated_wf).await?;

            dequeued.push(DequeuedWorkflow {
                id: queue_row.workflow_id,
                name: queue_row.workflow_name,
                input: wf_row.inputs,
            });
        }

        Ok(dequeued)
    }

    async fn clear_queue_assignment(&self, workflow_id: &str) -> Result<()> {
        let all_queue: Vec<(String, QueueRow)> =
            self.fdb_prefix_scan(PFX_QUEUE).await?;
        for (key, mut row) in all_queue {
            if row.workflow_id == workflow_id {
                row.executor_id = None;
                row.updated_at_epoch_ms = now_ms();
                self.fdb_set_json(&key, &row).await?;
                break;
            }
        }
        Ok(())
    }

    async fn get_queue_partitions(&self, queue_name: &str) -> Result<Vec<String>> {
        let all_queue: Vec<(String, QueueRow)> =
            self.fdb_prefix_scan(PFX_QUEUE).await?;
        let mut partitions: Vec<String> = all_queue
            .into_iter()
            .filter(|(_, r)| r.queue_name.as_deref().unwrap_or("") == queue_name)
            .filter_map(|(_, r)| r.partition_key)
            .collect::<std::collections::HashSet<_>>()
            .into_iter()
            .collect();
        partitions.sort();
        Ok(partitions)
    }

    // --- Notifications ---

    async fn send_notification(&self, input: &SendNotificationInput) -> Result<()> {
        let key = Self::notif_key(&input.destination_id, &input.topic);
        let row = NotificationRow {
            destination_id: input.destination_id.clone(),
            topic: input.topic.clone(),
            message: input.message.clone(),
            created_at_epoch_ms: now_ms(),
        };
        let bytes = serde_json::to_vec(&row).map_err(json_err)?;
        self.fdb_set_if_absent(&key, &bytes).await?;
        Ok(())
    }

    async fn consume_notification(
        &self,
        input: &ConsumeNotificationInput,
    ) -> Result<Option<String>> {
        let key = Self::notif_key(&input.destination_id, &input.topic);
        // Read and delete atomically
        let key_bytes = key.as_bytes().to_vec();
        let db = &self.db;
        let result = db
            .run(|trx, _| {
                let key_bytes = key_bytes.clone();
                async move {
                    let val = trx.get(&key_bytes, false).await?;
                    if val.is_some() {
                        trx.clear(&key_bytes);
                    }
                    Ok(val.map(|v| v.to_vec()))
                }
            })
            .await
            .map_err(|e| fdb_err(format!("fdb consume_notification: {e}")))?;

        match result {
            None => Ok(None),
            Some(bytes) => {
                let row: NotificationRow = serde_json::from_slice(&bytes).map_err(json_err)?;
                Ok(row.message)
            }
        }
    }

    async fn check_notification_exists(
        &self,
        input: &CheckNotificationExistsInput,
    ) -> Result<bool> {
        let key = Self::notif_key(&input.destination_id, &input.topic);
        Ok(self.fdb_get(&key).await?.is_some())
    }

    // --- Events ---

    async fn set_event(&self, input: &SetEventInput) -> Result<()> {
        let key = Self::event_key(&input.workflow_id, &input.key);
        let row = EventRow {
            workflow_id: input.workflow_id.clone(),
            function_id: input.function_id,
            key: input.key.clone(),
            value: input.value.clone(),
            created_at_epoch_ms: now_ms(),
        };
        self.fdb_set_json(&key, &row).await?;
        Ok(())
    }

    async fn get_event(&self, input: &GetEventInput) -> Result<Option<String>> {
        let key = Self::event_key(&input.workflow_id, &input.key);
        match self.fdb_get_json::<EventRow>(&key).await? {
            None => Ok(None),
            Some(row) => Ok(row.value),
        }
    }

    // --- Streams ---

    async fn write_stream(&self, input: &WriteStreamInput) -> Result<()> {
        let prefix = Self::stream_prefix(&input.workflow_id, &input.key);
        let entries: Vec<(String, StreamRow)> = self.fdb_prefix_scan(&prefix).await?;

        let is_closed = entries.iter().any(|(_, r)| r.closed);
        if is_closed {
            return Err(DuradxError::WorkflowError {
                message: format!(
                    "stream '{}' closed for workflow {}",
                    input.key, input.workflow_id
                ),
            });
        }

        let seq = entries.len() as i64;
        let skey = Self::stream_key(&input.workflow_id, &input.key, seq);
        let is_sentinel = input.value.as_deref() == Some(DURADX_STREAM_CLOSED_SENTINEL);

        let row = StreamRow {
            workflow_id: input.workflow_id.clone(),
            key: input.key.clone(),
            seq,
            value: input.value.clone(),
            closed: is_sentinel,
            created_at_epoch_ms: now_ms(),
        };
        self.fdb_set_json(&skey, &row).await?;
        Ok(())
    }

    async fn read_stream(&self, input: &ReadStreamInput) -> Result<ReadStreamResult> {
        let prefix = Self::stream_prefix(&input.workflow_id, &input.key);
        let entries: Vec<(String, StreamRow)> = self.fdb_prefix_scan(&prefix).await?;

        let start_seq = input.from_offset as i64;
        let mut stream_entries: Vec<StreamEntry> = Vec::new();
        let mut is_closed = false;

        for (_, row) in entries {
            if row.closed {
                is_closed = true;
                continue;
            }
            if row.seq >= start_seq {
                stream_entries.push(StreamEntry {
                    value: row.value.unwrap_or_default(),
                    offset: row.seq as i32,
                });
            }
        }

        Ok(ReadStreamResult {
            entries: stream_entries,
            closed: is_closed,
        })
    }

    // --- Durable sleep ---

    async fn record_sleep(&self, input: &RecordSleepInput) -> Result<()> {
        let key = Self::sleep_key(&input.workflow_id, input.step_id);
        let row = SleepRow {
            workflow_id: input.workflow_id.clone(),
            step_id: input.step_id,
            end_time_epoch_ms: input.end_time.timestamp_millis(),
            created_at_epoch_ms: now_ms(),
        };
        let bytes = serde_json::to_vec(&row).map_err(json_err)?;
        self.fdb_set_if_absent(&key, &bytes).await?;
        Ok(())
    }

    async fn check_sleep(&self, input: &CheckSleepInput) -> Result<Option<RecordedSleep>> {
        let key = Self::sleep_key(&input.workflow_id, input.step_id);
        match self.fdb_get_json::<SleepRow>(&key).await? {
            None => Ok(None),
            Some(row) => {
                let end_time = DateTime::from_timestamp_millis(row.end_time_epoch_ms)
                    .unwrap_or_else(Utc::now);
                Ok(Some(RecordedSleep { end_time }))
            }
        }
    }

    // --- Patch ---

    async fn does_patch_exist(&self, input: &PatchInput) -> Result<PatchCheckResult> {
        let key = Self::patch_key(&input.workflow_id, input.step_id);
        match self.fdb_get_json::<PatchRow>(&key).await? {
            None => Ok(PatchCheckResult::NotFound),
            Some(row) if row.patch_name == input.patch_name => Ok(PatchCheckResult::Matches),
            Some(row) => Ok(PatchCheckResult::Mismatched {
                recorded_name: row.patch_name,
            }),
        }
    }

    async fn insert_patch_marker(&self, input: &PatchInput) -> Result<()> {
        let key = Self::patch_key(&input.workflow_id, input.step_id);
        let row = PatchRow {
            workflow_id: input.workflow_id.clone(),
            step_id: input.step_id,
            patch_name: input.patch_name.clone(),
            created_at_epoch_ms: now_ms(),
        };
        self.fdb_set_json(&key, &row).await?;
        Ok(())
    }

    async fn patch(&self, input: &PatchInput) -> Result<bool> {
        let key = Self::patch_key(&input.workflow_id, input.step_id);
        match self.fdb_get(&key).await? {
            None => {
                self.insert_patch_marker(input).await?;
                Ok(true)
            }
            Some(_) => Ok(false),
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