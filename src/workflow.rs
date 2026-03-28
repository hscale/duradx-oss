// Workflow engine: registration, execution, handle management, recovery replay.
//
// Phase 3 Tasks 17-23 implementation:
// - Task 17: WorkflowStatus, WorkflowStatusType, StepInfo, WorkflowOption
// - Task 18: WorkflowContext (per-workflow state)
// - Task 19: Workflow registration (DashMap-based registry)
// - Task 21: run_workflow() execution
// - Task 22: WorkflowHandle trait + LocalWorkflowHandle + PollingWorkflowHandle
// - Task 23: Application version (SHA-256 of binary)

use crate::db::queries::operation::RecordChildWorkflowInput;
use crate::db::queries::patch::{PatchCheckResult, PatchInput};
use crate::db::SystemDatabase;
use crate::error::{DuradxError, Result};
use crate::queue::{QueueRegistry, WorkflowQueue};
use crate::serialization;
use dashmap::DashMap;
use serde::{Deserialize, Serialize};
use std::fmt;
use std::future::Future;
use std::pin::Pin;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, info, warn};
use uuid::Uuid;

// ---------------------------------------------------------------------------
// Status types (Task 17)
// ---------------------------------------------------------------------------

/// Status of a workflow execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WorkflowStatusType {
    Pending,
    Enqueued,
    Success,
    Error,
    Cancelled,
    MaxRecoveryAttemptsExceeded,
}

impl WorkflowStatusType {
    pub const PENDING: &'static str = "PENDING";
    pub const ENQUEUED: &'static str = "ENQUEUED";
    pub const SUCCESS: &'static str = "SUCCESS";
    pub const ERROR: &'static str = "ERROR";
    pub const CANCELLED: &'static str = "CANCELLED";
    pub const MAX_RECOVERY_ATTEMPTS_EXCEEDED: &'static str = "MAX_RECOVERY_ATTEMPTS_EXCEEDED";

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Pending => Self::PENDING,
            Self::Enqueued => Self::ENQUEUED,
            Self::Success => Self::SUCCESS,
            Self::Error => Self::ERROR,
            Self::Cancelled => Self::CANCELLED,
            Self::MaxRecoveryAttemptsExceeded => Self::MAX_RECOVERY_ATTEMPTS_EXCEEDED,
        }
    }

    pub fn from_str_db(s: &str) -> Option<Self> {
        match s {
            "PENDING" => Some(Self::Pending),
            "ENQUEUED" => Some(Self::Enqueued),
            "SUCCESS" => Some(Self::Success),
            "ERROR" => Some(Self::Error),
            "CANCELLED" => Some(Self::Cancelled),
            "MAX_RECOVERY_ATTEMPTS_EXCEEDED" => Some(Self::MaxRecoveryAttemptsExceeded),
            _ => None,
        }
    }
}

impl fmt::Display for WorkflowStatusType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Full status record for a workflow, matching the `workflow_status` DB table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStatus {
    pub id: String,
    pub status: String,
    pub name: String,
    pub authenticated_user: Option<String>,
    pub assumed_role: Option<String>,
    pub authenticated_roles: Option<String>,
    pub request: Option<String>,
    pub output: Option<String>,
    pub error: Option<String>,
    pub executor_id: Option<String>,
    pub created_at: i64,
    pub updated_at: i64,
    pub application_version: Option<String>,
    pub application_id: Option<String>,
    pub class_name: Option<String>,
    pub config_name: Option<String>,
    pub recovery_attempts: i64,
    pub queue_name: Option<String>,
    pub workflow_timeout_ms: Option<i64>,
    pub workflow_deadline_epoch_ms: Option<i64>,
    pub inputs: Option<String>,
    pub started_at_epoch_ms: Option<i64>,
    pub deduplication_id: Option<String>,
    pub priority: i32,
    pub queue_partition_key: Option<String>,
    pub forked_from: Option<String>,
    pub parent_workflow_id: Option<String>,
}

/// Information about a single step within a workflow execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepInfo {
    pub workflow_uuid: String,
    pub function_id: i32,
    pub function_name: String,
    pub output: Option<String>,
    pub error: Option<String>,
    pub child_workflow_id: Option<String>,
    pub started_at_epoch_ms: Option<i64>,
    pub completed_at_epoch_ms: Option<i64>,
    /// Path-based step ID for DAG/dynamic workflows (None for sequential).
    pub step_id_text: Option<String>,
}

// ---------------------------------------------------------------------------
// Workflow options (Task 17)
// ---------------------------------------------------------------------------

/// Options for configuring a workflow execution.
#[derive(Debug, Clone)]
pub enum WorkflowOption {
    WithWorkflowID(String),
    WithQueue(String),
    WithTimeout(Duration),
    WithDeduplicationID(String),
    WithPriority(i32),
    WithQueuePartitionKey(String),
    WithAuthenticatedUser(String),
    WithAssumedRole(String),
    WithAuthenticatedRoles(Vec<String>),
    WithApplicationVersion(String),
    /// Mark this execution as a recovery attempt (increments recovery_attempts counter).
    AsRecovery,
}

/// Resolved options after applying all WorkflowOption variants.
#[derive(Debug, Clone, Default)]
pub(crate) struct WorkflowParams {
    pub workflow_id: Option<String>,
    pub workflow_name: String,
    pub queue_name: Option<String>,
    pub timeout: Option<Duration>,
    pub deduplication_id: Option<String>,
    pub priority: i32,
    pub queue_partition_key: Option<String>,
    pub authenticated_user: Option<String>,
    pub assumed_role: Option<String>,
    pub authenticated_roles: Option<Vec<String>>,
    pub application_version: Option<String>,
    pub max_retries: i32,
    pub is_dequeue: bool,
    pub is_recovery: bool,
    pub already_encoded_input: bool,
}

impl WorkflowParams {
    pub(crate) fn apply(&mut self, opt: &WorkflowOption) {
        match opt {
            WorkflowOption::WithWorkflowID(id) => self.workflow_id = Some(id.clone()),
            WorkflowOption::WithQueue(q) => self.queue_name = Some(q.clone()),
            WorkflowOption::WithTimeout(t) => self.timeout = Some(*t),
            WorkflowOption::WithDeduplicationID(id) => self.deduplication_id = Some(id.clone()),
            WorkflowOption::WithPriority(p) => self.priority = *p,
            WorkflowOption::AsRecovery => self.is_recovery = true,
            WorkflowOption::WithQueuePartitionKey(k) => {
                self.queue_partition_key = Some(k.clone());
            }
            WorkflowOption::WithAuthenticatedUser(u) => {
                self.authenticated_user = Some(u.clone());
            }
            WorkflowOption::WithAssumedRole(r) => self.assumed_role = Some(r.clone()),
            WorkflowOption::WithAuthenticatedRoles(r) => {
                self.authenticated_roles = Some(r.clone());
            }
            WorkflowOption::WithApplicationVersion(v) => {
                self.application_version = Some(v.clone());
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Type-erased workflow function (Task 19)
// ---------------------------------------------------------------------------

/// A type-erased, boxed async workflow function.
///
/// Takes a `WorkflowContext` and a serialized (encoded) input string,
/// and returns a serialized output string or error.
pub type WorkflowFn = Arc<
    dyn Fn(WorkflowContext, Option<String>) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send>>
        + Send
        + Sync,
>;

/// Entry in the workflow registry.
#[derive(Clone)]
pub struct WorkflowRegistryEntry {
    pub func: WorkflowFn,
    pub max_retries: i32,
    /// Custom display name (may differ from FQN).
    pub name: String,
    /// Fully-qualified function name used as the registry key.
    pub fqn: String,
    /// Cron schedule expression (empty for non-scheduled workflows).
    pub cron_schedule: String,
}

impl fmt::Debug for WorkflowRegistryEntry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WorkflowRegistryEntry")
            .field("name", &self.name)
            .field("fqn", &self.fqn)
            .field("max_retries", &self.max_retries)
            .field("cron_schedule", &self.cron_schedule)
            .finish()
    }
}

/// Thread-safe workflow registry (DashMap for concurrent read-mostly access).
pub type WorkflowRegistry = DashMap<String, WorkflowRegistryEntry>;

/// Maps custom names to FQNs for lookup when the caller only knows the custom name.
pub type WorkflowNameMap = DashMap<String, String>;

// ---------------------------------------------------------------------------
// Workflow registration (Task 19)
// ---------------------------------------------------------------------------

/// Register a workflow function into the registry.
///
/// Panics if the duradx context has already been launched, or if a workflow
/// with the same FQN or custom name is already registered.
pub fn register_workflow_fn(
    registry: &WorkflowRegistry,
    name_map: &WorkflowNameMap,
    launched: &AtomicBool,
    fqn: &str,
    func: WorkflowFn,
    max_retries: i32,
    custom_name: Option<&str>,
) {
    if launched.load(Ordering::Acquire) {
        panic!("Cannot register workflow after duradx has launched");
    }

    let display_name = custom_name.unwrap_or(fqn).to_string();

    let entry = WorkflowRegistryEntry {
        func,
        max_retries,
        name: display_name.clone(),
        fqn: fqn.to_string(),
        cron_schedule: String::new(),
    };

    // Atomic insert — panics on duplicate
    if registry.contains_key(fqn) {
        panic!("Conflicting workflow registration: {fqn}");
    }
    registry.insert(fqn.to_string(), entry);

    // Store name -> FQN mapping
    let map_key = if custom_name.is_some() {
        display_name.clone()
    } else {
        fqn.to_string()
    };

    if name_map.contains_key(&map_key) {
        panic!("Conflicting workflow name registration: {map_key}");
    }
    name_map.insert(map_key, fqn.to_string());
}

/// Convenience wrapper for registering a typed workflow function.
///
/// The function signature is `async fn(WorkflowContext, P) -> Result<R>` where
/// P and R are serializable. The wrapper handles encode/decode of inputs and outputs.
pub fn register_workflow<P, R, F, Fut>(
    registry: &WorkflowRegistry,
    name_map: &WorkflowNameMap,
    launched: &AtomicBool,
    fqn: &str,
    func: F,
    max_retries: i32,
    custom_name: Option<&str>,
) where
    P: serde::de::DeserializeOwned + Send + 'static,
    R: serde::Serialize + Send + 'static,
    F: Fn(WorkflowContext, P) -> Fut + Send + Sync + 'static,
    Fut: Future<Output = Result<R>> + Send + 'static,
{
    let func = Arc::new(func);

    let erased: WorkflowFn = Arc::new(move |ctx, encoded_input| {
        let func = func.clone();
        Box::pin(async move {
            let input: P = match &encoded_input {
                Some(s) => serialization::decode(s)?,
                None => serialization::decode_nil()?,
            };
            let result = func(ctx, input).await?;
            let encoded = serialization::encode(&result)?;
            Ok(Some(encoded))
        })
    });

    register_workflow_fn(registry, name_map, launched, fqn, erased, max_retries, custom_name);
}

// ---------------------------------------------------------------------------
// Per-workflow state (Task 18)
// ---------------------------------------------------------------------------

/// Mutable per-workflow execution state, shared between the workflow function
/// and child-step / child-workflow calls via `Arc`.
pub(crate) struct WorkflowState {
    pub workflow_id: String,
    pub step_id: AtomicI32,
    pub is_within_step: AtomicBool,
    /// Parent workflow ID if this is a child workflow.
    pub parent_workflow_id: Option<String>,
}

impl WorkflowState {
    pub fn new(workflow_id: String, parent_workflow_id: Option<String>) -> Self {
        Self {
            workflow_id,
            step_id: AtomicI32::new(0),
            is_within_step: AtomicBool::new(false),
            parent_workflow_id,
        }
    }

    /// Advance the step counter and return the new value.
    pub fn next_step_id(&self) -> i32 {
        self.step_id.fetch_add(1, Ordering::SeqCst) + 1
    }

    /// Get the current step counter value.
    pub fn current_step_id(&self) -> i32 {
        self.step_id.load(Ordering::SeqCst)
    }
}

/// Per-workflow execution context passed to workflow functions.
///
/// Holds references to the shared duradx state (system DB, registry, config)
/// plus per-workflow mutable state (step counter, workflow ID).
///
/// Cloneable (Arc-based) so it can be passed into child tasks.
#[derive(Clone)]
pub struct WorkflowContext {
    pub(crate) state: Arc<WorkflowState>,
    pub(crate) system_db: Arc<SystemDatabase>,
    pub(crate) registry: Arc<WorkflowRegistry>,
    pub(crate) name_map: Arc<WorkflowNameMap>,
    pub(crate) queue_registry: Arc<QueueRegistry>,
    pub(crate) cancel: CancellationToken,
    pub(crate) application_version: String,
    pub(crate) application_id: String,
    pub(crate) executor_id: String,
    pub(crate) enable_patching: bool,
}

impl WorkflowContext {
    /// The unique ID of this workflow execution.
    pub fn workflow_id(&self) -> &str {
        &self.state.workflow_id
    }

    /// Current step counter value.
    pub fn step_id(&self) -> i32 {
        self.state.current_step_id()
    }

    /// Whether this workflow is a child of another workflow.
    pub fn is_child_workflow(&self) -> bool {
        self.state.parent_workflow_id.is_some()
    }

    /// Parent workflow ID (if this is a child workflow).
    pub fn parent_workflow_id(&self) -> Option<&str> {
        self.state.parent_workflow_id.as_deref()
    }

    /// Access the system database for direct queries.
    pub fn system_db(&self) -> &SystemDatabase {
        &self.system_db
    }

    /// The cancellation token for this workflow.
    pub fn cancellation_token(&self) -> &CancellationToken {
        &self.cancel
    }

    pub fn application_version(&self) -> &str {
        &self.application_version
    }

    pub fn application_id(&self) -> &str {
        &self.application_id
    }

    pub fn executor_id(&self) -> &str {
        &self.executor_id
    }

    /// List all registered workflows. When `scheduled_only` is true, only
    /// workflows with a non-empty cron schedule are returned.
    pub fn list_registered_workflows(&self, scheduled_only: bool) -> Vec<WorkflowRegistryEntry> {
        self.registry
            .iter()
            .filter_map(|entry| {
                let e = entry.value();
                if scheduled_only && e.cron_schedule.is_empty() {
                    return None;
                }
                Some(WorkflowRegistryEntry {
                    func: e.func.clone(),
                    max_retries: e.max_retries,
                    name: e.name.clone(),
                    fqn: e.fqn.clone(),
                    cron_schedule: e.cron_schedule.clone(),
                })
            })
            .collect()
    }

    /// List all registered workflow queues.
    pub fn list_registered_queues(&self) -> Vec<WorkflowQueue> {
        self.queue_registry.list()
    }

    /// Advance step ID and return new value. Called before each step/child-workflow.
    pub(crate) fn next_step_id(&self) -> i32 {
        self.state.next_step_id()
    }

    /// Mark that we are inside a step (prevents spawning child workflows from steps).
    pub(crate) fn enter_step(&self) {
        self.state.is_within_step.store(true, Ordering::SeqCst);
    }

    /// Mark that we have exited a step.
    pub(crate) fn exit_step(&self) {
        self.state.is_within_step.store(false, Ordering::SeqCst);
    }

    /// Check if we are currently inside a step.
    pub(crate) fn is_within_step(&self) -> bool {
        self.state.is_within_step.load(Ordering::SeqCst)
    }

    // ---------------------------------------------------------------------------
    // Patching (Task 72 / Task 73)
    // ---------------------------------------------------------------------------

    const PATCH_PREFIX: &'static str = "DURADX.patch-";

    /// Check if the current workflow should use patched code.
    ///
    /// Returns `true` when the patched code path should run:
    /// - New/unvisited step: inserts a patch marker and returns `true`.
    /// - Re-execution of patched workflow: marker already present, returns `true`.
    /// - Re-execution of original (pre-patch) workflow: different name recorded,
    ///   returns `false` so the old code path runs unmodified.
    ///
    /// The call consumes one step ID slot (same as a regular step).
    pub async fn patch(&self, patch_name: &str) -> Result<bool> {
        if !self.enable_patching {
            return Err(DuradxError::PatchingNotEnabled);
        }
        if patch_name.is_empty() {
            return Err(DuradxError::Internal(
                "patch name cannot be empty".into(),
            ));
        }
        if self.is_within_step() {
            return Err(DuradxError::Internal(
                "patch() cannot be called within a step".into(),
            ));
        }

        let prefixed = format!("{}{}", Self::PATCH_PREFIX, patch_name);
        // peek at the upcoming step ID without consuming it yet
        let upcoming_step = self.state.current_step_id() + 1;

        let input = PatchInput {
            workflow_id: self.state.workflow_id.clone(),
            step_id: upcoming_step,
            patch_name: prefixed,
        };

        let patched = self.system_db.patch(&input).await?;

        // Consume the step ID slot regardless of the outcome so that the step
        // history stays consistent on replay.
        self.state.next_step_id();

        Ok(patched)
    }

    /// Allow removing patches from code while preserving correct replay history
    /// for workflows that were executing before the patch was deprecated.
    ///
    /// If the patch marker is present at the current step, the step ID is
    /// advanced to skip over it (so old patched workflows replay correctly).
    /// If no marker is found the call is a no-op (already deprecated or never
    /// applied to this workflow).
    pub async fn deprecate_patch(&self, patch_name: &str) -> Result<()> {
        if !self.enable_patching {
            return Err(DuradxError::PatchingNotEnabled);
        }
        if patch_name.is_empty() {
            return Err(DuradxError::Internal(
                "patch name cannot be empty".into(),
            ));
        }
        if self.is_within_step() {
            return Err(DuradxError::Internal(
                "deprecate_patch() cannot be called within a step".into(),
            ));
        }

        let prefixed = format!("{}{}", Self::PATCH_PREFIX, patch_name);
        let upcoming_step = self.state.current_step_id() + 1;

        let input = PatchInput {
            workflow_id: self.state.workflow_id.clone(),
            step_id: upcoming_step,
            patch_name: prefixed.clone(),
        };

        match self.system_db.does_patch_exist(&input).await? {
            PatchCheckResult::Matches => {
                // Patch marker present — advance step to skip over it.
                self.state.next_step_id();
            }
            PatchCheckResult::NotFound | PatchCheckResult::Mismatched { .. } => {
                // Not present or a different function was recorded — no-op.
            }
        }

        Ok(())
    }
}

// ---------------------------------------------------------------------------
// SubWorkflowConfig
// ---------------------------------------------------------------------------

/// Configuration for sub-workflow execution, providing independent control
/// over input, retries, timeout, cancellation propagation, and queue routing.
#[derive(Debug, Clone)]
pub struct SubWorkflowConfig {
    /// Serialized input for the sub-workflow.
    pub input: Option<String>,
    /// Independent max retries (does not inherit from parent).
    pub max_retries: Option<i32>,
    /// Independent timeout (does not inherit from parent).
    pub timeout: Option<Duration>,
    /// Whether to cancel this sub-workflow when the parent is cancelled.
    /// Default: `true`.
    pub cancel_on_parent_cancel: bool,
    /// Route the sub-workflow to a specific queue.
    pub queue: Option<String>,
}

impl Default for SubWorkflowConfig {
    fn default() -> Self {
        Self {
            input: None,
            max_retries: None,
            timeout: None,
            cancel_on_parent_cancel: true,
            queue: None,
        }
    }
}

// ---------------------------------------------------------------------------
// WorkflowContext: child workflow spawning
// ---------------------------------------------------------------------------

impl WorkflowContext {
    /// Spawn a child workflow using a `SubWorkflowConfig`.
    ///
    /// This is a convenience wrapper around `run_workflow` that builds the
    /// appropriate `WorkflowOption` vec from the config fields.
    pub async fn run_subworkflow(
        &self,
        workflow_name: &str,
        config: SubWorkflowConfig,
    ) -> Result<Box<dyn WorkflowHandle>> {
        let mut opts = Vec::new();

        if let Some(timeout) = config.timeout {
            opts.push(WorkflowOption::WithTimeout(timeout));
        }
        if let Some(queue) = config.queue {
            opts.push(WorkflowOption::WithQueue(queue));
        }

        self.run_workflow(workflow_name, config.input, &opts).await
    }

    /// Spawn a child workflow from within a running workflow.
    ///
    /// - Prevents calling from within a step (non-deterministic).
    /// - Advances the parent step ID so each child invocation gets a unique slot.
    /// - On replay, returns a polling handle for the already-recorded child.
    /// - On first execution, delegates to the free `run_workflow` which also
    ///   records the parent→child relationship in the same DB transaction.
    ///
    /// `workflow_name` must match the registered name or FQN of the target
    /// workflow function.
    pub async fn run_workflow(
        &self,
        workflow_name: &str,
        encoded_input: Option<String>,
        opts: &[WorkflowOption],
    ) -> Result<Box<dyn WorkflowHandle>> {
        if self.is_within_step() {
            return Err(DuradxError::StepExecution(format!(
                "cannot spawn child workflow '{}' from within a step (parent workflow '{}')",
                workflow_name,
                self.workflow_id()
            )));
        }

        // Advance the step ID — this slot is consumed whether or not we replay.
        self.next_step_id();

        run_workflow(
            &self.system_db,
            &self.registry,
            &self.name_map,
            &self.queue_registry,
            &self.cancel,
            &self.application_version,
            &self.application_id,
            &self.executor_id,
            self.enable_patching,
            workflow_name,
            encoded_input,
            opts,
            Some(&*self.state),
        )
        .await
    }

    /// Typed variant of `run_workflow` — serializes `input` and wraps the
    /// returned handle in a `TypedWorkflowHandle<R>`.
    pub async fn run_workflow_typed<P, R>(
        &self,
        workflow_name: &str,
        input: P,
        opts: &[WorkflowOption],
    ) -> Result<TypedWorkflowHandle<R>>
    where
        P: serde::Serialize + Send,
        R: serde::de::DeserializeOwned + Send + 'static,
    {
        let encoded = crate::serialization::encode(&input)?;
        let handle = self.run_workflow(workflow_name, Some(encoded), opts).await?;
        Ok(TypedWorkflowHandle::new(handle))
    }
}

// ---------------------------------------------------------------------------
// WorkflowContext: workflow lifecycle management (from within a workflow)
// ---------------------------------------------------------------------------

impl WorkflowContext {
    /// Cancel a workflow by ID.
    ///
    /// When called from within a workflow, this is checkpointed as a step
    /// ("DURADX.cancelWorkflow") so the cancellation is idempotent on replay.
    pub async fn cancel_workflow(&self, workflow_id: &str) -> Result<()> {
        use crate::step::StepConfig;
        let db = self.system_db.clone();
        let wf_id = workflow_id.to_string();
        self.run_as_step(
            "DURADX.cancelWorkflow",
            &StepConfig::default(),
            || {
                let db = db.clone();
                let wf_id = wf_id.clone();
                async move { db.cancel_workflow(&wf_id).await }
            },
        )
        .await
    }

    /// Resume a CANCELLED or MAX_RECOVERY_ATTEMPTS_EXCEEDED workflow.
    ///
    /// Checkpointed as "DURADX.resumeWorkflow" when called from within a workflow.
    /// Returns a polling handle for the resumed workflow.
    pub async fn resume_workflow(&self, workflow_id: &str) -> Result<Box<dyn WorkflowHandle>> {
        use crate::step::StepConfig;
        let db = self.system_db.clone();
        let wf_id = workflow_id.to_string();
        self.run_as_step(
            "DURADX.resumeWorkflow",
            &StepConfig::default(),
            || {
                let db = db.clone();
                let wf_id = wf_id.clone();
                async move { db.resume_workflow(&wf_id).await }
            },
        )
        .await?;
        Ok(polling_handle(self.system_db.clone(), workflow_id.to_string()))
    }

    /// Fork a workflow from a given step.
    ///
    /// Checkpointed as "DURADX.forkWorkflow" when called from within a workflow.
    /// Returns a polling handle for the forked workflow.
    pub async fn fork_workflow(
        &self,
        params: crate::recovery::ForkWorkflowParams,
    ) -> Result<Box<dyn WorkflowHandle>> {
        use crate::db::queries::workflow::ForkWorkflowInput;
        use crate::step::StepConfig;
        let db = self.system_db.clone();
        let db_input = ForkWorkflowInput {
            original_workflow_id: params.original_workflow_id.clone(),
            forked_workflow_id: params.forked_workflow_id.clone(),
            start_step: params.start_step,
            application_version: params.application_version.clone(),
        };
        let forked_id: String = self
            .run_as_step(
                "DURADX.forkWorkflow",
                &StepConfig::default(),
                || {
                    let db = db.clone();
                    let input = db_input.clone();
                    async move { db.fork_workflow(&input).await }
                },
            )
            .await?;
        Ok(polling_handle(self.system_db.clone(), forked_id))
    }

    /// List workflows matching the given filters.
    ///
    /// Checkpointed as "DURADX.listWorkflows" when called from within a workflow.
    pub async fn list_workflows(
        &self,
        input: crate::db::queries::workflow::ListWorkflowsInput,
    ) -> Result<Vec<WorkflowStatus>> {
        use crate::step::StepConfig;
        let db = self.system_db.clone();
        self.run_as_step(
            "DURADX.listWorkflows",
            &StepConfig::default(),
            || {
                let db = db.clone();
                let input = input.clone();
                async move { db.list_workflows(&input).await }
            },
        )
        .await
    }

    /// Retrieve a handle to an existing workflow by ID.
    ///
    /// Verifies the workflow exists (checkpointed as "DURADX.retrieveWorkflow")
    /// and returns a polling handle. Returns an error if the workflow is not found.
    pub async fn retrieve_workflow(&self, workflow_id: &str) -> Result<Box<dyn WorkflowHandle>> {
        use crate::db::queries::workflow::ListWorkflowsInput;
        use crate::step::StepConfig;
        let db = self.system_db.clone();
        let wf_id = workflow_id.to_string();
        let statuses: Vec<WorkflowStatus> = self
            .run_as_step(
                "DURADX.retrieveWorkflow",
                &StepConfig::default(),
                || {
                    let db = db.clone();
                    let wf_id = wf_id.clone();
                    async move {
                        let input = ListWorkflowsInput {
                            workflow_ids: vec![wf_id],
                            ..Default::default()
                        };
                        db.list_workflows(&input).await
                    }
                },
            )
            .await?;
        if statuses.is_empty() {
            return Err(DuradxError::NonExistentWorkflow {
                workflow_id: workflow_id.to_string(),
            });
        }
        Ok(polling_handle(self.system_db.clone(), workflow_id.to_string()))
    }

    /// Get the execution steps for a workflow.
    ///
    /// Checkpointed as "DURADX.getWorkflowSteps" when called from within a workflow.
    pub async fn get_workflow_steps(&self, workflow_id: &str) -> Result<Vec<StepInfo>> {
        use crate::db::queries::operation::GetWorkflowStepsInput;
        use crate::step::StepConfig;
        let db = self.system_db.clone();
        let wf_id = workflow_id.to_string();
        self.run_as_step(
            "DURADX.getWorkflowSteps",
            &StepConfig::default(),
            || {
                let db = db.clone();
                let wf_id = wf_id.clone();
                async move {
                    db.get_workflow_steps(&GetWorkflowStepsInput {
                        workflow_id: wf_id,
                        load_output: true,
                    })
                    .await
                }
            },
        )
        .await
    }
}

// ---------------------------------------------------------------------------
// WorkflowHandle (Task 22)
// ---------------------------------------------------------------------------

/// Outcome of a workflow execution (sent through the oneshot channel).
pub(crate) struct WorkflowOutcome {
    pub output: Option<String>,
    pub error: Option<String>,
}

// ---------------------------------------------------------------------------
// GetResultOptions (GAP-G)
// ---------------------------------------------------------------------------

/// Options for controlling how `get_result` waits for a workflow result.
pub struct GetResultOptions {
    /// Maximum time to wait for the result. `None` means wait indefinitely.
    pub timeout: Option<Duration>,
    /// Interval between DB polls (only relevant for `PollingWorkflowHandle`).
    pub polling_interval: Duration,
}

impl Default for GetResultOptions {
    fn default() -> Self {
        Self {
            timeout: None,
            polling_interval: Duration::from_secs(1),
        }
    }
}

/// Functional option for configuring `get_result_raw_with_opts`.
pub type GetResultOption = Box<dyn FnOnce(&mut GetResultOptions) + Send>;

/// Set a maximum timeout for waiting on a workflow result.
pub fn with_handle_timeout(timeout: Duration) -> GetResultOption {
    Box::new(move |opts: &mut GetResultOptions| {
        opts.timeout = Some(timeout);
    })
}

/// Set the polling interval for DB-backed workflow handles.
pub fn with_handle_polling_interval(interval: Duration) -> GetResultOption {
    Box::new(move |opts: &mut GetResultOptions| {
        opts.polling_interval = interval;
    })
}

/// Build a `GetResultOptions` from a slice of functional options.
fn build_get_result_options(opts: Vec<GetResultOption>) -> GetResultOptions {
    let mut options = GetResultOptions::default();
    for opt in opts {
        opt(&mut options);
    }
    options
}

/// Handle to a running or completed workflow.
pub trait WorkflowHandle: Send + Sync {
    /// Get the workflow ID.
    fn get_workflow_id(&self) -> &str;

    /// Wait for the workflow to complete and return the raw (encoded) output.
    /// Returns `(output, error)` where at most one is `Some`.
    fn get_result_raw(
        &mut self,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + '_>>;

    /// Wait for the workflow to complete with configurable timeout and polling interval.
    fn get_result_raw_with_opts(
        &mut self,
        opts: Vec<GetResultOption>,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + '_>> {
        let _ = opts;
        self.get_result_raw()
    }

    /// Query the current status of this workflow without waiting for completion.
    ///
    /// Returns `DuradxError::NonExistentWorkflow` if the workflow ID is not found.
    fn get_status_raw(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<WorkflowStatus>> + Send + '_>>;
}

/// Handle backed by a local tokio task (the workflow is running in this process).
pub struct LocalWorkflowHandle {
    workflow_id: String,
    system_db: Arc<SystemDatabase>,
    rx: Option<oneshot::Receiver<WorkflowOutcome>>,
    /// Cached result after first await.
    cached_output: Option<Option<String>>,
}

impl LocalWorkflowHandle {
    pub(crate) fn new(
        workflow_id: String,
        system_db: Arc<SystemDatabase>,
        rx: oneshot::Receiver<WorkflowOutcome>,
    ) -> Self {
        Self {
            workflow_id,
            system_db,
            rx: Some(rx),
            cached_output: None,
        }
    }
}

impl LocalWorkflowHandle {
    /// Internal await logic shared by both `get_result_raw` and the opts variant.
    async fn await_result(&mut self) -> Result<Option<String>> {
        if let Some(cached) = &self.cached_output {
            return Ok(cached.clone());
        }

        let rx = self.rx.take().ok_or_else(|| {
            DuradxError::Internal("workflow result already consumed".into())
        })?;

        let outcome = rx.await.map_err(|_| {
            DuradxError::Internal(format!(
                "workflow {} task dropped without sending result",
                self.workflow_id
            ))
        })?;

        if let Some(err_str) = outcome.error {
            return Err(DuradxError::WorkflowError { message: err_str });
        }

        self.cached_output = Some(outcome.output.clone());
        Ok(outcome.output)
    }
}

impl WorkflowHandle for LocalWorkflowHandle {
    fn get_workflow_id(&self) -> &str {
        &self.workflow_id
    }

    fn get_result_raw(
        &mut self,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + '_>> {
        Box::pin(async move { self.await_result().await })
    }

    fn get_result_raw_with_opts(
        &mut self,
        opts: Vec<GetResultOption>,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + '_>> {
        let options = build_get_result_options(opts);
        Box::pin(async move {
            match options.timeout {
                Some(t) => tokio::time::timeout(t, self.await_result())
                    .await
                    .map_err(|_| {
                        DuradxError::Timeout(format!(
                            "workflow {} result timed out after {:?}",
                            self.workflow_id, t
                        ))
                    })?,
                None => self.await_result().await,
            }
        })
    }

    fn get_status_raw(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<WorkflowStatus>> + Send + '_>> {
        Box::pin(async move {
            use crate::db::queries::workflow::ListWorkflowsInput;
            let statuses = self
                .system_db
                .list_workflows(&ListWorkflowsInput {
                    workflow_ids: vec![self.workflow_id.clone()],
                    ..Default::default()
                })
                .await?;
            statuses.into_iter().next().ok_or_else(|| DuradxError::NonExistentWorkflow {
                workflow_id: self.workflow_id.clone(),
            })
        })
    }
}

/// Handle that polls the database for the workflow result (used for child
/// workflows that were already recorded, or workflows on other executors).
pub struct PollingWorkflowHandle {
    workflow_id: String,
    system_db: Arc<SystemDatabase>,
    poll_interval: Duration,
    cached_output: Option<Option<String>>,
}

impl PollingWorkflowHandle {
    pub fn new(
        workflow_id: String,
        system_db: Arc<SystemDatabase>,
        poll_interval: Duration,
    ) -> Self {
        Self {
            workflow_id,
            system_db,
            poll_interval,
            cached_output: None,
        }
    }
}

impl PollingWorkflowHandle {
    /// Internal polling loop parameterized by interval and optional timeout.
    async fn poll_loop(
        &mut self,
        interval: Duration,
        timeout: Option<Duration>,
    ) -> Result<Option<String>> {
        if let Some(cached) = &self.cached_output {
            return Ok(cached.clone());
        }

        let fut = async {
            loop {
                let result = self
                    .system_db
                    .await_workflow_result(&self.workflow_id, Some(interval))
                    .await;

                match result {
                    Ok(output) => {
                        self.cached_output = Some(output.clone());
                        return Ok(output);
                    }
                    Err(DuradxError::AwaitedWorkflowCancelled { .. }) => {
                        return Err(DuradxError::AwaitedWorkflowCancelled {
                            workflow_id: self.workflow_id.clone(),
                        });
                    }
                    Err(DuradxError::MaxRecoveryAttempts { .. }) => {
                        return Err(DuradxError::MaxRecoveryAttempts {
                            workflow_id: self.workflow_id.clone(),
                        });
                    }
                    Err(e) if e.is_retryable() => {
                        warn!(
                            workflow_id = %self.workflow_id,
                            error = %e,
                            "retryable error polling workflow result"
                        );
                        tokio::time::sleep(interval).await;
                        continue;
                    }
                    Err(e) => return Err(e),
                }
            }
        };

        match timeout {
            Some(t) => tokio::time::timeout(t, fut).await.map_err(|_| {
                DuradxError::Timeout(format!(
                    "workflow {} result timed out after {:?}",
                    self.workflow_id, t
                ))
            })?,
            None => fut.await,
        }
    }
}

impl WorkflowHandle for PollingWorkflowHandle {
    fn get_workflow_id(&self) -> &str {
        &self.workflow_id
    }

    fn get_result_raw(
        &mut self,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + '_>> {
        Box::pin(async move { self.poll_loop(self.poll_interval, None).await })
    }

    fn get_result_raw_with_opts(
        &mut self,
        opts: Vec<GetResultOption>,
    ) -> Pin<Box<dyn Future<Output = Result<Option<String>>> + Send + '_>> {
        let options = build_get_result_options(opts);
        let interval = options.polling_interval;
        let timeout = options.timeout;
        Box::pin(async move { self.poll_loop(interval, timeout).await })
    }

    fn get_status_raw(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<WorkflowStatus>> + Send + '_>> {
        Box::pin(async move {
            use crate::db::queries::workflow::ListWorkflowsInput;
            let statuses = self
                .system_db
                .list_workflows(&ListWorkflowsInput {
                    workflow_ids: vec![self.workflow_id.clone()],
                    ..Default::default()
                })
                .await?;
            statuses.into_iter().next().ok_or_else(|| DuradxError::NonExistentWorkflow {
                workflow_id: self.workflow_id.clone(),
            })
        })
    }
}

/// Create a `PollingWorkflowHandle` for a workflow that is already running or enqueued.
///
/// Useful in recovery scenarios where we don't have a local channel for the result
/// but want to await the workflow's outcome via DB polling.
pub fn polling_handle(
    system_db: Arc<SystemDatabase>,
    workflow_id: String,
) -> Box<dyn WorkflowHandle> {
    Box::new(PollingWorkflowHandle::new(
        workflow_id,
        system_db,
        Duration::from_millis(500),
    ))
}

/// Typed wrapper around any `WorkflowHandle` that decodes the output to type `R`.
pub struct TypedWorkflowHandle<R> {
    inner: Box<dyn WorkflowHandle>,
    _marker: std::marker::PhantomData<R>,
}

impl<R> TypedWorkflowHandle<R>
where
    R: serde::de::DeserializeOwned + Send + 'static,
{
    pub fn new(inner: Box<dyn WorkflowHandle>) -> Self {
        Self {
            inner,
            _marker: std::marker::PhantomData,
        }
    }

    pub fn get_workflow_id(&self) -> &str {
        self.inner.get_workflow_id()
    }

    /// Query the current status of this workflow without waiting for completion.
    pub async fn get_status(&self) -> Result<WorkflowStatus> {
        self.inner.get_status_raw().await
    }

    /// Wait for the workflow to complete and decode the output to type `R`.
    pub async fn get_result(&mut self) -> Result<R> {
        let raw = self.inner.get_result_raw().await?;
        match raw {
            Some(encoded) => serialization::decode(&encoded),
            None => serialization::decode_nil(),
        }
    }

    /// Wait for the workflow to complete with configurable options,
    /// then decode the output to type `R`.
    pub async fn get_result_with_opts(&mut self, opts: Vec<GetResultOption>) -> Result<R> {
        let raw = self.inner.get_result_raw_with_opts(opts).await?;
        match raw {
            Some(encoded) => serialization::decode(&encoded),
            None => serialization::decode_nil(),
        }
    }
}

// ---------------------------------------------------------------------------
// Workflow execution (Task 21)
// ---------------------------------------------------------------------------

/// Insert workflow status, spawn the workflow task, and return a handle.
///
/// This is the core execution path for `RunWorkflow`. It:
/// 1. Resolves workflow options (ID, queue, timeout, etc.)
/// 2. Serializes the input
/// 3. Inserts a `workflow_status` row (PENDING or ENQUEUED)
/// 4. Spawns a tokio task that executes the registered function
/// 5. Updates the outcome (SUCCESS/ERROR) in the DB on completion
/// 6. Returns a `LocalWorkflowHandle` (or `PollingWorkflowHandle` for conflicts)
pub async fn run_workflow(
    system_db: &Arc<SystemDatabase>,
    registry: &Arc<WorkflowRegistry>,
    name_map: &Arc<WorkflowNameMap>,
    queue_registry: &Arc<QueueRegistry>,
    cancel: &CancellationToken,
    application_version: &str,
    application_id: &str,
    executor_id: &str,
    enable_patching: bool,
    workflow_name: &str,
    encoded_input: Option<String>,
    opts: &[WorkflowOption],
    parent_state: Option<&WorkflowState>,
) -> Result<Box<dyn WorkflowHandle>> {
    // Build params
    let mut params = WorkflowParams {
        workflow_name: workflow_name.to_string(),
        application_version: Some(application_version.to_string()),
        ..Default::default()
    };
    for opt in opts {
        params.apply(opt);
    }

    // Look up registry entry (by FQN or custom name)
    let entry = lookup_registry_entry(registry, name_map, &params.workflow_name)?;

    if entry.max_retries > 0 && params.max_retries == 0 {
        params.max_retries = entry.max_retries;
    }
    // Use the entry's display name if different
    if !entry.name.is_empty() {
        params.workflow_name = entry.name.clone();
    }

    // Validate queue/partition constraints
    validate_queue_params(&params)?;

    // If this is a child workflow, check replay: has this step already spawned a child?
    if let Some(parent) = parent_state {
        let existing = system_db
            .check_child_workflow(&parent.workflow_id, parent.current_step_id())
            .await
            .map_err(|e| {
                DuradxError::WorkflowExecution {
                    workflow_id: parent.workflow_id.clone(),
                    message: format!(
                        "check_child_workflow failed at step {}: {}",
                        parent.current_step_id(),
                        e
                    ),
                }
            })?;
        if let Some(child_id) = existing {
            debug!(
                parent_workflow_id = %parent.workflow_id,
                step_id = parent.current_step_id(),
                child_workflow_id = %child_id,
                "child workflow already recorded, returning polling handle"
            );
            return Ok(Box::new(PollingWorkflowHandle::new(
                child_id,
                system_db.clone(),
                Duration::from_secs(1),
            )));
        }
    }

    // Generate workflow ID
    let workflow_id = match &params.workflow_id {
        Some(id) => id.clone(),
        None => {
            if let Some(parent) = parent_state {
                let step_id = parent.current_step_id();
                format!("{}-{}", parent.workflow_id, step_id)
            } else {
                Uuid::new_v4().to_string()
            }
        }
    };

    let status_type = if params.queue_name.is_some() {
        WorkflowStatusType::Enqueued
    } else {
        WorkflowStatusType::Pending
    };

    let now_ms = chrono::Utc::now().timestamp_millis();

    let wf_status = WorkflowStatus {
        id: workflow_id.clone(),
        status: status_type.as_str().to_string(),
        name: params.workflow_name.clone(),
        authenticated_user: params.authenticated_user.clone(),
        assumed_role: params.assumed_role.clone(),
        authenticated_roles: params
            .authenticated_roles
            .as_ref()
            .map(|r| serde_json::to_string(r).unwrap_or_default()),
        request: None,
        output: None,
        error: None,
        executor_id: Some(executor_id.to_string()),
        created_at: now_ms,
        updated_at: now_ms,
        application_version: params.application_version.clone(),
        application_id: Some(application_id.to_string()),
        class_name: None,
        config_name: None,
        recovery_attempts: 0,
        queue_name: params.queue_name.clone(),
        workflow_timeout_ms: params.timeout.map(|t| t.as_millis() as i64),
        workflow_deadline_epoch_ms: None,
        inputs: encoded_input.clone(),
        started_at_epoch_ms: Some(now_ms),
        deduplication_id: params.deduplication_id.clone(),
        priority: params.priority,
        queue_partition_key: params.queue_partition_key.clone(),
        forked_from: None,
        parent_workflow_id: parent_state.map(|p| p.workflow_id.clone()),
    };

    // Insert workflow status into the database (requires a transaction)
    let mut tx = system_db
        .pool()
        .begin()
        .await
        .map_err(|e| DuradxError::Database(e))?;

    let insert = system_db
        .insert_workflow_status(
            &mut tx,
            crate::db::queries::workflow::InsertWorkflowInput {
                status: wf_status.clone(),
                max_retries: params.max_retries,
                owner_xid: None,
                increment_attempts: params.is_dequeue || params.is_recovery,
            },
        )
        .await
        .map_err(|e| {
            error!(workflow_id = %workflow_id, error = %e, "failed to insert workflow status");
            e
        })?;

    // If this is a child workflow, record the parent→child relationship in the same tx.
    if let Some(parent) = parent_state {
        let child_record = RecordChildWorkflowInput {
            parent_workflow_id: parent.workflow_id.clone(),
            child_workflow_id: workflow_id.clone(),
            step_id: parent.current_step_id(),
            step_name: params.workflow_name.clone(),
            step_id_text: None,
        };
        system_db
            .record_child_workflow_tx(&mut tx, &child_record)
            .await
            .map_err(|e| {
                error!(
                    parent_workflow_id = %parent.workflow_id,
                    child_workflow_id = %workflow_id,
                    error = %e,
                    "failed to record child workflow relationship"
                );
                e
            })?;
        debug!(
            parent_workflow_id = %parent.workflow_id,
            child_workflow_id = %workflow_id,
            step_id = parent.current_step_id(),
            "recorded child workflow relationship"
        );
    }

    tx.commit().await.map_err(|e| DuradxError::Database(e))?;

    // If the returned status is already terminal, the workflow previously completed.
    // Return a polling handle instead of re-executing.
    let returned_status = insert.status.as_str();
    if returned_status == WorkflowStatusType::SUCCESS
        || returned_status == WorkflowStatusType::ERROR
        || returned_status == WorkflowStatusType::CANCELLED
        || returned_status == WorkflowStatusType::MAX_RECOVERY_ATTEMPTS_EXCEEDED
    {
        info!(
            workflow_id = %workflow_id,
            status = %returned_status,
            "workflow already completed, returning polling handle"
        );
        return Ok(Box::new(PollingWorkflowHandle::new(
            workflow_id,
            system_db.clone(),
            Duration::from_secs(1),
        )));
    }

    // If enqueued (has a queue), don't spawn now — the queue runner will pick it up.
    if status_type == WorkflowStatusType::Enqueued {
        debug!(workflow_id = %workflow_id, queue = ?params.queue_name, "workflow enqueued");
        return Ok(Box::new(PollingWorkflowHandle::new(
            workflow_id,
            system_db.clone(),
            Duration::from_secs(1),
        )));
    }

    // Spawn the workflow task
    let (tx, rx) = oneshot::channel::<WorkflowOutcome>();

    let wf_ctx = WorkflowContext {
        state: Arc::new(WorkflowState::new(
            workflow_id.clone(),
            parent_state.map(|p| p.workflow_id.clone()),
        )),
        system_db: system_db.clone(),
        registry: registry.clone(),
        name_map: name_map.clone(),
        queue_registry: queue_registry.clone(),
        cancel: cancel.child_token(),
        application_version: application_version.to_string(),
        application_id: application_id.to_string(),
        executor_id: executor_id.to_string(),
        enable_patching,
    };

    let func = entry.func.clone();
    let db = system_db.clone();
    let wf_id = workflow_id.clone();
    let input_clone = encoded_input;

    tokio::spawn(async move {
        let result = func(wf_ctx, input_clone).await;

        let (output, error_str) = match &result {
            Ok(output) => (output.clone(), None),
            Err(e) => (None, Some(e.to_string())),
        };

        // Update workflow outcome in the database
        let update_status = if error_str.is_some() {
            WorkflowStatusType::Error
        } else {
            WorkflowStatusType::Success
        };

        let update_result = db
            .update_workflow_outcome(
                &crate::db::queries::workflow::UpdateWorkflowOutcomeInput {
                    workflow_id: wf_id.clone(),
                    status: update_status.as_str().to_string(),
                    output: output.clone(),
                    error: error_str.clone(),
                },
            )
            .await;

        if let Err(e) = update_result {
            error!(
                workflow_id = %wf_id,
                error = %e,
                "failed to update workflow outcome in DB"
            );
        }

        // Send result through the channel (ignore error if receiver dropped)
        let _ = tx.send(WorkflowOutcome {
            output,
            error: error_str,
        });
    });

    Ok(Box::new(LocalWorkflowHandle::new(workflow_id, system_db.clone(), rx)))
}

// ---------------------------------------------------------------------------
// Application version (Task 23)
// ---------------------------------------------------------------------------

/// Compute the application version as a SHA-256 hash of the current binary.
///
/// Falls back to `"unknown"` if the binary cannot be read. The config can
/// override this with a fixed version string.
pub fn compute_application_version(config_override: Option<&str>) -> String {
    if let Some(v) = config_override {
        return v.to_string();
    }

    match std::env::current_exe() {
        Ok(path) => match std::fs::read(&path) {
            Ok(bytes) => {
                use sha2::{Digest, Sha256};
                let hash = Sha256::digest(&bytes);
                format!("{:x}", hash)
            }
            Err(e) => {
                warn!(error = %e, "failed to read binary for version hash");
                "unknown".to_string()
            }
        },
        Err(e) => {
            warn!(error = %e, "failed to get current exe path");
            "unknown".to_string()
        }
    }
}

// ---------------------------------------------------------------------------
// Internal helpers
// ---------------------------------------------------------------------------

fn lookup_registry_entry(
    registry: &WorkflowRegistry,
    name_map: &WorkflowNameMap,
    name: &str,
) -> Result<WorkflowRegistryEntry> {
    // Try direct FQN lookup
    if let Some(entry) = registry.get(name) {
        return Ok(entry.value().clone());
    }

    // Try custom name -> FQN lookup
    if let Some(fqn) = name_map.get(name) {
        if let Some(entry) = registry.get(fqn.value()) {
            return Ok(entry.value().clone());
        }
    }

    Err(DuradxError::NonExistentWorkflow {
        workflow_id: name.to_string(),
    })
}

fn validate_queue_params(params: &WorkflowParams) -> Result<()> {
    if params.queue_partition_key.is_some() && params.queue_name.is_none() {
        return Err(DuradxError::WorkflowExecution {
            workflow_id: String::new(),
            message: "partition key provided but queue name is missing".into(),
        });
    }

    if params.queue_partition_key.is_some() && params.deduplication_id.is_some() {
        return Err(DuradxError::WorkflowExecution {
            workflow_id: String::new(),
            message: "partition key and deduplication ID cannot be used together".into(),
        });
    }

    Ok(())
}