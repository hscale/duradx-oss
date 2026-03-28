// Database backend abstraction layer.
//
// Defines the `DatabaseBackend` trait that any storage backend must implement
// to work with duradx. The PostgreSQL backend is the default implementation;
// SQLite is available via the `sqlite` feature flag.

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
use crate::error::Result;
use crate::workflow::{StepInfo, WorkflowStatus, WorkflowStatusType};
use async_trait::async_trait;

// ---------------------------------------------------------------------------
// DatabaseBackend trait
// ---------------------------------------------------------------------------

/// Core storage operations required by duradx.
///
/// Any storage backend (PostgreSQL, SQLite, etc.) must implement this trait.
/// All methods are async and take `&self` — the backend is expected to manage
/// its own connection pool internally.
#[async_trait]
pub trait DatabaseBackend: Send + Sync {
    // -----------------------------------------------------------------------
    // Schema / lifecycle
    // -----------------------------------------------------------------------

    /// Run pending migrations and verify schema is ready.
    async fn migrate(&self) -> Result<()>;

    /// Return the schema/namespace name used by this backend.
    fn schema(&self) -> &str;

    // -----------------------------------------------------------------------
    // Workflow status
    // -----------------------------------------------------------------------

    /// Insert or retrieve a workflow status row.
    ///
    /// On first call for a workflow ID, inserts with the provided status.
    /// On replay (same ID already exists), returns the stored row without mutation.
    /// The backend is responsible for wrapping this in a transaction internally.
    async fn insert_workflow_status(
        &self,
        input: InsertWorkflowInput,
    ) -> Result<InsertWorkflowResult>;

    /// Update a workflow's terminal outcome (SUCCESS, ERROR, CANCELLED).
    async fn update_workflow_outcome(&self, input: &UpdateWorkflowOutcomeInput) -> Result<()>;

    /// List workflows matching the provided filter.
    async fn list_workflows(&self, input: &ListWorkflowsInput) -> Result<Vec<WorkflowStatus>>;

    /// Cancel a workflow by ID.
    ///
    /// No-op if already in SUCCESS, ERROR, or CANCELLED state.
    async fn cancel_workflow(&self, workflow_id: &str) -> Result<()>;

    /// Resume a previously cancelled or failed workflow by re-enqueueing it.
    ///
    /// No-op if already in SUCCESS or ERROR state.
    async fn resume_workflow(&self, workflow_id: &str) -> Result<()>;

    /// Fork a workflow from a given step, creating a new workflow with copied state.
    ///
    /// Returns the new workflow ID.
    async fn fork_workflow(&self, input: &ForkWorkflowInput) -> Result<String>;

    /// Cancel all workflows started before the cutoff epoch (milliseconds).
    async fn cancel_all_before(&self, cutoff_epoch_ms: i64) -> Result<()>;

    /// Garbage-collect completed workflows older than the cutoff.
    async fn garbage_collect_workflows(&self, input: &GarbageCollectInput) -> Result<u64>;

    /// Fetch aggregate metrics for workflow statuses within a time range.
    ///
    /// Both parameters are Unix epoch milliseconds.
    async fn get_metrics(&self, start_epoch_ms: i64, end_epoch_ms: i64) -> Result<Vec<MetricData>>;

    /// Get the current status type for a workflow by ID.
    ///
    /// Returns `None` if the workflow does not exist.
    async fn get_workflow_status_type(
        &self,
        workflow_id: &str,
    ) -> Result<Option<WorkflowStatusType>>;

    /// Poll until a workflow reaches a terminal state and return its output.
    ///
    /// Returns the serialized output on SUCCESS/ERROR, or an error on CANCELLED
    /// or MAX_RECOVERY_ATTEMPTS_EXCEEDED. Uses `poll_interval` for retry cadence.
    async fn await_workflow_result(
        &self,
        workflow_id: &str,
        poll_interval: Option<std::time::Duration>,
    ) -> Result<Option<String>>;

    // -----------------------------------------------------------------------
    // Operation checkpoints (steps)
    // -----------------------------------------------------------------------

    /// Record the output of a completed step.
    ///
    /// On unique-key conflict (replay), silently succeeds — the stored result
    /// will be returned by `check_operation_execution` instead.
    async fn record_operation_result(&self, input: &RecordOperationResultInput) -> Result<()>;

    /// Record that a child workflow was started from a step.
    async fn record_child_workflow(&self, input: &RecordChildWorkflowInput) -> Result<()>;

    /// Record the result of a child workflow once it completes.
    async fn record_child_get_result(&self, input: &RecordChildGetResultInput) -> Result<()>;

    /// Check if a step was already executed and return its stored result.
    ///
    /// Returns `None` on first run, `Some(RecordedResult)` on replay.
    async fn check_operation_execution(
        &self,
        input: &CheckOperationExecutionInput,
    ) -> Result<Option<RecordedResult>>;

    /// Check if a child workflow record exists for the given step.
    async fn check_child_workflow(
        &self,
        parent_workflow_id: &str,
        step_id: i32,
    ) -> Result<Option<String>>;

    /// List all step records for a workflow (used by timeline/detail view).
    async fn get_workflow_steps(&self, input: &GetWorkflowStepsInput) -> Result<Vec<StepInfo>>;

    // -----------------------------------------------------------------------
    // Queue
    // -----------------------------------------------------------------------

    /// Dequeue and lock workflows ready for execution.
    ///
    /// For PostgreSQL this uses `SELECT … FOR UPDATE SKIP LOCKED`.
    /// For SQLite, uses a transaction with advisory locking emulation.
    async fn dequeue_workflows(
        &self,
        input: &DequeueWorkflowsInput,
    ) -> Result<Vec<DequeuedWorkflow>>;

    /// Release the executor assignment for a workflow (e.g. after crash/restart).
    async fn clear_queue_assignment(&self, workflow_id: &str) -> Result<()>;

    /// List partition keys present in the queue for the given queue name.
    async fn get_queue_partitions(&self, queue_name: &str) -> Result<Vec<String>>;

    // -----------------------------------------------------------------------
    // Notifications (send / recv)
    // -----------------------------------------------------------------------

    /// Write a notification payload for a destination workflow.
    async fn send_notification(&self, input: &SendNotificationInput) -> Result<()>;

    /// Consume (read and delete) a notification for a destination workflow topic.
    ///
    /// Returns `None` if no notification is available yet.
    async fn consume_notification(
        &self,
        input: &ConsumeNotificationInput,
    ) -> Result<Option<String>>;

    /// Check whether a notification exists without consuming it.
    async fn check_notification_exists(
        &self,
        input: &CheckNotificationExistsInput,
    ) -> Result<bool>;

    // -----------------------------------------------------------------------
    // Events (set / get)
    // -----------------------------------------------------------------------

    /// Set a durable event value for a workflow key.
    async fn set_event(&self, input: &SetEventInput) -> Result<()>;

    /// Get a previously set durable event value.
    ///
    /// Returns `None` if the event has not been set yet.
    async fn get_event(&self, input: &GetEventInput) -> Result<Option<String>>;

    // -----------------------------------------------------------------------
    // Streams
    // -----------------------------------------------------------------------

    /// Append a value to a durable stream.
    async fn write_stream(&self, input: &WriteStreamInput) -> Result<()>;

    /// Read values from a durable stream starting at a sequence position.
    async fn read_stream(&self, input: &ReadStreamInput) -> Result<ReadStreamResult>;

    // -----------------------------------------------------------------------
    // Durable sleep
    // -----------------------------------------------------------------------

    /// Record a durable sleep checkpoint so it survives process restart.
    async fn record_sleep(&self, input: &RecordSleepInput) -> Result<()>;

    /// Check if a sleep checkpoint exists and return its recorded end time.
    ///
    /// Returns `None` if not yet recorded (first run).
    async fn check_sleep(&self, input: &CheckSleepInput) -> Result<Option<RecordedSleep>>;

    // -----------------------------------------------------------------------
    // Patch (schema evolution inside a live workflow)
    // -----------------------------------------------------------------------

    /// Check whether a patch marker already exists for the given step.
    ///
    /// Returns `NotFound`, `Matches`, or `Mismatched` depending on what is
    /// recorded in operation_outputs for that workflow/step.
    async fn does_patch_exist(&self, input: &PatchInput) -> Result<PatchCheckResult>;

    /// Insert a patch marker into operation_outputs.
    async fn insert_patch_marker(&self, input: &PatchInput) -> Result<()>;

    /// Combined check-and-insert for patches.
    ///
    /// Returns `true` if the patched code path should run, `false` if the
    /// original (pre-patch) code path should run.
    async fn patch(&self, input: &PatchInput) -> Result<bool>;

    // -----------------------------------------------------------------------
    // In-process signaling (not DB rows — backed by DashMap + broadcast)
    // -----------------------------------------------------------------------

    /// Notify in-process waiters that a workflow result is available.
    ///
    /// For PostgreSQL this is triggered by LISTEN/NOTIFY.
    /// For SQLite this is triggered by the polling loop.
    fn notify_workflow_result(&self, workflow_id: &str);

    /// Notify in-process waiters that a workflow event was set.
    fn notify_workflow_event(&self, workflow_id: &str, key: &str);

    /// Subscribe to workflow result notifications for a given workflow ID.
    /// Returns a broadcast receiver that fires when the workflow completes.
    fn register_workflow_notification(
        &self,
        workflow_id: &str,
    ) -> tokio::sync::broadcast::Receiver<()>;

    /// Unsubscribe from workflow result notifications.
    fn unregister_workflow_notification(&self, workflow_id: &str);

    /// Subscribe to workflow event notifications for a given workflow ID + key.
    fn register_workflow_event(
        &self,
        workflow_id: &str,
        key: &str,
    ) -> tokio::sync::broadcast::Receiver<()>;

    /// Unsubscribe from workflow event notifications.
    fn unregister_workflow_event(&self, workflow_id: &str, key: &str);

    /// Mark a workflow for re-polling (used when a NOTIFY race is detected).
    fn mark_notification_repoll(&self, workflow_id: &str);

    /// Check and clear the repoll flag for a workflow notification.
    fn take_notification_repoll(&self, workflow_id: &str) -> bool;

    /// Mark a workflow event key for re-polling.
    fn mark_event_repoll(&self, workflow_id: &str, key: &str);

    /// Check and clear the repoll flag for a workflow event.
    fn take_event_repoll(&self, workflow_id: &str, key: &str) -> bool;
}

// ---------------------------------------------------------------------------
// BackendKind — selects which backend to construct at startup
// ---------------------------------------------------------------------------

/// Which database backend to use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackendKind {
    /// PostgreSQL. Enabled by default.
    #[cfg(feature = "postgres")]
    Postgres,

    /// CockroachDB (Postgres wire protocol, no LISTEN/NOTIFY). Enabled with `features = ["cockroachdb"]`.
    #[cfg(feature = "cockroachdb")]
    CockroachDb,

    /// SQLite (embedded, zero-config). Enabled with `features = ["sqlite"]`.
    #[cfg(feature = "sqlite")]
    Sqlite,

    /// RocksDB (embedded key-value store). Enabled with `features = ["rocksdb"]`.
    #[cfg(feature = "rocksdb")]
    RocksDb,

    /// FoundationDB (distributed key-value store). Enabled with `features = ["foundationdb"]`.
    #[cfg(feature = "foundationdb")]
    FoundationDb,
}

impl BackendKind {
    /// Infer the backend kind from a connection URL string.
    ///
    /// - `cockroachdb://…` → `CockroachDb`
    /// - `postgres://…` or `postgresql://…` → `Postgres`
    /// - `sqlite://…` or `sqlite::memory:` → `Sqlite`
    /// - `rocksdb://…` → `RocksDb`
    /// - `fdb://…` → `FoundationDb`
    pub fn from_url(url: &str) -> Option<Self> {
        let lower = url.to_lowercase();

        if lower.starts_with("cockroachdb://") {
            #[cfg(feature = "cockroachdb")]
            return Some(Self::CockroachDb);
            #[cfg(not(feature = "cockroachdb"))]
            return None;
        }
        if lower.starts_with("postgres://") || lower.starts_with("postgresql://") {
            #[cfg(feature = "postgres")]
            return Some(Self::Postgres);
            #[cfg(not(feature = "postgres"))]
            return None;
        }
        if lower.starts_with("sqlite://") || lower.starts_with("sqlite::") {
            #[cfg(feature = "sqlite")]
            return Some(Self::Sqlite);
            #[cfg(not(feature = "sqlite"))]
            return None;
        }
        if lower.starts_with("rocksdb://") {
            #[cfg(feature = "rocksdb")]
            return Some(Self::RocksDb);
            #[cfg(not(feature = "rocksdb"))]
            return None;
        }
        if lower.starts_with("fdb://") {
            #[cfg(feature = "foundationdb")]
            return Some(Self::FoundationDb);
            #[cfg(not(feature = "foundationdb"))]
            return None;
        }
        None
    }
}