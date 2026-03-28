// PostgreSQL database backend for duradx.
//
// Wraps `SystemDatabase` and implements the `DatabaseBackend` trait so the
// rest of the engine can use either Postgres or SQLite transparently.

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
use crate::error::Result;
use crate::workflow::{StepInfo, WorkflowStatus, WorkflowStatusType};
use async_trait::async_trait;
use std::sync::Arc;
use std::time::Duration;
use tracing::warn;

// ---------------------------------------------------------------------------
// PostgresBackend
// ---------------------------------------------------------------------------

/// PostgreSQL storage backend.
///
/// Thin wrapper around `Arc<SystemDatabase>` that implements `DatabaseBackend`.
/// All method calls delegate directly to the existing `SystemDatabase` query
/// implementations.
pub struct PostgresBackend {
    db: Arc<SystemDatabase>,
}

impl PostgresBackend {
    /// Create a `PostgresBackend` from an existing `SystemDatabase` handle.
    pub fn new(db: Arc<SystemDatabase>) -> Self {
        Self { db }
    }
}

// ---------------------------------------------------------------------------
// DatabaseBackend implementation
// ---------------------------------------------------------------------------

#[async_trait]
impl DatabaseBackend for PostgresBackend {
    // --- Schema / lifecycle ---

    async fn migrate(&self) -> Result<()> {
        // Migrations are run during SystemDatabase::new(); this is a no-op
        // for the Postgres backend. Exposed so callers can trigger re-migration
        // if needed (e.g. after a reset).
        Ok(())
    }

    fn schema(&self) -> &str {
        self.db.schema()
    }

    // --- Workflow status ---

    async fn insert_workflow_status(
        &self,
        input: InsertWorkflowInput,
    ) -> Result<InsertWorkflowResult> {
        let mut tx = self.db.pool().begin().await?;
        let result = self.db.insert_workflow_status(&mut tx, input).await?;
        tx.commit().await?;
        Ok(result)
    }

    async fn update_workflow_outcome(&self, input: &UpdateWorkflowOutcomeInput) -> Result<()> {
        self.db.update_workflow_outcome(input).await
    }

    async fn list_workflows(&self, input: &ListWorkflowsInput) -> Result<Vec<WorkflowStatus>> {
        self.db.list_workflows(input).await
    }

    async fn cancel_workflow(&self, workflow_id: &str) -> Result<()> {
        self.db.cancel_workflow(workflow_id).await
    }

    async fn resume_workflow(&self, workflow_id: &str) -> Result<()> {
        self.db.resume_workflow(workflow_id).await
    }

    async fn fork_workflow(&self, input: &ForkWorkflowInput) -> Result<String> {
        self.db.fork_workflow(input).await
    }

    async fn cancel_all_before(&self, cutoff_epoch_ms: i64) -> Result<()> {
        self.db.cancel_all_before(cutoff_epoch_ms).await
    }

    async fn garbage_collect_workflows(&self, input: &GarbageCollectInput) -> Result<u64> {
        self.db.garbage_collect_workflows(input).await
    }

    async fn get_metrics(&self, start_epoch_ms: i64, end_epoch_ms: i64) -> Result<Vec<MetricData>> {
        self.db.get_metrics(start_epoch_ms, end_epoch_ms).await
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
        let rows = self.db.list_workflows(&input).await?;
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
        self.db.await_workflow_result(workflow_id, poll_interval).await
    }

    // --- Operation checkpoints ---

    async fn record_operation_result(&self, input: &RecordOperationResultInput) -> Result<()> {
        self.db.record_operation_result(input).await
    }

    async fn record_child_workflow(&self, input: &RecordChildWorkflowInput) -> Result<()> {
        self.db.record_child_workflow(input).await
    }

    async fn record_child_get_result(&self, input: &RecordChildGetResultInput) -> Result<()> {
        self.db.record_child_get_result(input).await
    }

    async fn check_operation_execution(
        &self,
        input: &CheckOperationExecutionInput,
    ) -> Result<Option<RecordedResult>> {
        self.db.check_operation_execution(input).await
    }

    async fn check_child_workflow(
        &self,
        parent_workflow_id: &str,
        step_id: i32,
    ) -> Result<Option<String>> {
        self.db.check_child_workflow(parent_workflow_id, step_id).await
    }

    async fn get_workflow_steps(&self, input: &GetWorkflowStepsInput) -> Result<Vec<StepInfo>> {
        self.db.get_workflow_steps(input).await
    }

    // --- Queue ---

    async fn dequeue_workflows(
        &self,
        input: &DequeueWorkflowsInput,
    ) -> Result<Vec<DequeuedWorkflow>> {
        self.db.dequeue_workflows(input).await
    }

    async fn clear_queue_assignment(&self, workflow_id: &str) -> Result<()> {
        // Discard the bool return — callers only need to know it succeeded.
        self.db.clear_queue_assignment(workflow_id).await?;
        Ok(())
    }

    async fn get_queue_partitions(&self, queue_name: &str) -> Result<Vec<String>> {
        self.db.get_queue_partitions(queue_name).await
    }

    // --- Notifications ---

    async fn send_notification(&self, input: &SendNotificationInput) -> Result<()> {
        self.db.send_notification(input).await
    }

    async fn consume_notification(
        &self,
        input: &ConsumeNotificationInput,
    ) -> Result<Option<String>> {
        self.db.consume_notification(input).await
    }

    async fn check_notification_exists(
        &self,
        input: &CheckNotificationExistsInput,
    ) -> Result<bool> {
        self.db.check_notification_exists(input).await
    }

    // --- Events ---

    async fn set_event(&self, input: &SetEventInput) -> Result<()> {
        self.db.set_event(input).await
    }

    async fn get_event(&self, input: &GetEventInput) -> Result<Option<String>> {
        self.db.get_event(input).await
    }

    // --- Streams ---

    async fn write_stream(&self, input: &WriteStreamInput) -> Result<()> {
        self.db.write_stream(input).await
    }

    async fn read_stream(&self, input: &ReadStreamInput) -> Result<ReadStreamResult> {
        self.db.read_stream(input).await
    }

    // --- Durable sleep ---

    async fn record_sleep(&self, input: &RecordSleepInput) -> Result<()> {
        self.db.record_sleep(input).await
    }

    async fn check_sleep(&self, input: &CheckSleepInput) -> Result<Option<RecordedSleep>> {
        self.db.check_sleep(input).await
    }

    // --- Patch ---

    async fn does_patch_exist(&self, input: &PatchInput) -> Result<PatchCheckResult> {
        self.db.does_patch_exist(input).await
    }

    async fn insert_patch_marker(&self, input: &PatchInput) -> Result<()> {
        self.db.insert_patch_marker(input).await
    }

    async fn patch(&self, input: &PatchInput) -> Result<bool> {
        self.db.patch(input).await
    }

    // --- In-process signaling ---

    fn notify_workflow_result(&self, workflow_id: &str) {
        if let Some(sender) = self.db.workflow_notifications.get(workflow_id) {
            let _ = sender.send(());
        }
    }

    fn notify_workflow_event(&self, workflow_id: &str, key: &str) {
        let map_key = format!("{workflow_id}::{key}");
        if let Some(sender) = self.db.workflow_events.get(&map_key) {
            let _ = sender.send(());
        }
    }

    fn register_workflow_notification(
        &self,
        workflow_id: &str,
    ) -> tokio::sync::broadcast::Receiver<()> {
        self.db.register_workflow_notification(workflow_id)
    }

    fn unregister_workflow_notification(&self, workflow_id: &str) {
        self.db.unregister_workflow_notification(workflow_id);
    }

    fn register_workflow_event(
        &self,
        workflow_id: &str,
        key: &str,
    ) -> tokio::sync::broadcast::Receiver<()> {
        self.db.register_workflow_event(workflow_id, key)
    }

    fn unregister_workflow_event(&self, workflow_id: &str, key: &str) {
        self.db.unregister_workflow_event(workflow_id, key);
    }

    fn mark_notification_repoll(&self, workflow_id: &str) {
        self.db
            .workflow_notification_repoll
            .insert(workflow_id.to_string(), ());
    }

    fn take_notification_repoll(&self, workflow_id: &str) -> bool {
        self.db
            .workflow_notification_repoll
            .remove(workflow_id)
            .is_some()
    }

    fn mark_event_repoll(&self, workflow_id: &str, key: &str) {
        let map_key = format!("{workflow_id}::{key}");
        self.db.workflow_events_repoll.insert(map_key, ());
    }

    fn take_event_repoll(&self, workflow_id: &str, key: &str) -> bool {
        let map_key = format!("{workflow_id}::{key}");
        self.db.workflow_events_repoll.remove(&map_key).is_some()
    }
}