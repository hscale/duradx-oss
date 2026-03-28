// DuradxContext - Central runtime state for DuraDX.
//
// Phase 3, Task 20: This is the top-level struct that owns the shared state
// needed by all workflow executions: system DB, workflow registry, config,
// cancellation token, notification hub, and executor metadata.
//
// Lifecycle: new() -> register workflows -> launch() -> [run workflows] -> shutdown()

use crate::config::{Config, ProcessedConfig};
use crate::dag::DagWorkflow;
use crate::declarative::{DeclarativeWorkflowEngine, WorkflowDefinition, load_file};
use crate::db::listener::{self, NotificationHub};
use crate::db::SystemDatabase;
use crate::debouncer::{internal_debouncer_workflow, DebouncerInput, INTERNAL_DEBOUNCER_WF_NAME};
use crate::error::{DuradxError, Result};
use crate::queue::{QueueRegistry, QueueRunner, WorkflowQueue};
use crate::scheduler::WorkflowScheduler;
use crate::recovery::{self, ForkWorkflowParams};
use crate::workflow::{
    self, WorkflowContext, WorkflowFn, WorkflowHandle, WorkflowNameMap, WorkflowOption,
    WorkflowRegistry, WorkflowRegistryEntry, WorkflowStatus, StepInfo,
};
use crate::client::ListWorkflowsOption;
use crate::db::queries::workflow::ListWorkflowsInput;
use dashmap::DashMap;
use std::future::Future;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::{debug, info, warn};

/// Central runtime state for DuraDX.
///
/// All fields are behind `Arc` so the context can be cheaply cloned and shared
/// across tasks. The lifecycle is:
///
/// 1. `DuradxContext::new(config)` — create context, connect to DB, run migrations
/// 2. Register workflows via `register_workflow()`
/// 3. `launch()` — start notification listener, mark ready
/// 4. `run_workflow()` — execute workflows
/// 5. `shutdown()` — cancel all workflows, wait for completion
pub struct DuradxContext {
    inner: Arc<DuradxContextInner>,
}

struct DuradxContextInner {
    config: ProcessedConfig,
    system_db: Arc<SystemDatabase>,
    registry: Arc<WorkflowRegistry>,
    name_map: Arc<WorkflowNameMap>,
    notification_hub: NotificationHub,
    cancel: CancellationToken,
    launched: AtomicBool,
    application_version: String,
    application_id: String,
    executor_id: String,

    /// Set of workflow IDs currently running on this executor.
    active_workflow_ids: DashMap<String, ()>,

    /// Background task handles (listener loop, poller, etc.) — joined on shutdown.
    background_tasks: tokio::sync::Mutex<Vec<JoinHandle<()>>>,

    /// Registry of all workflow queues registered before launch.
    queue_registry: Arc<QueueRegistry>,

    /// Scheduled workflows registered before launch.
    scheduler: tokio::sync::Mutex<WorkflowScheduler>,
}

impl Clone for DuradxContext {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

impl DuradxContext {
    /// Create a new duradx context from configuration.
    ///
    /// This connects to the database, runs migrations, and detects CockroachDB.
    /// Call `launch()` after registering workflows to start background tasks.
    pub async fn new(config: Config) -> Result<Self> {
        let processed = config.process()?;

        // SystemDatabase::new handles pool creation, migration, and CockroachDB detection.
        let system_db = Arc::new(SystemDatabase::new(&processed).await?);

        let executor_id = processed.executor_id.clone();
        let application_version = processed.application_version.clone();
        let application_id = processed.app_name.clone();

        info!(
            executor_id = %executor_id,
            application_version = %application_version,
            application_id = %application_id,
            "duradx context created"
        );

        let inner = Arc::new(DuradxContextInner {
            scheduler: tokio::sync::Mutex::new(WorkflowScheduler::new()),
            config: processed,
            system_db,
            registry: Arc::new(DashMap::new()),
            name_map: Arc::new(DashMap::new()),
            notification_hub: NotificationHub::new(),
            cancel: CancellationToken::new(),
            launched: AtomicBool::new(false),
            application_version,
            application_id,
            executor_id,
            active_workflow_ids: DashMap::new(),
            background_tasks: tokio::sync::Mutex::new(Vec::new()),
            queue_registry: Arc::new(QueueRegistry::new()),
        });

        Ok(Self { inner })
    }

    // -----------------------------------------------------------------------
    // Registration (pre-launch only)
    // -----------------------------------------------------------------------

    /// Register a workflow queue.
    ///
    /// Must be called before `launch()`. Subsequent calls with the same queue name
    /// will overwrite the previous registration (with a warning).
    pub fn register_queue(&self, queue: WorkflowQueue) {
        if self.is_launched() {
            warn!(queue_name = %queue.name, "register_queue called after launch — ignored");
            return;
        }
        self.inner.queue_registry.register(queue);
    }

    /// Register a workflow to run on a cron schedule.
    ///
    /// `cron_expr` must be a 7-field cron expression (sec min hour dom month dow year).
    /// Must be called before `launch()`.
    pub async fn schedule_workflow(&self, workflow_name: impl Into<String>, cron_expr: &str) {
        if self.is_launched() {
            warn!("schedule_workflow called after launch — ignored");
            return;
        }
        self.inner.scheduler.lock().await.register(workflow_name, cron_expr);
    }

    /// Restrict which queues this process polls.
    ///
    /// After calling `listen_queues`, only the specified queues (plus the
    /// internal duradx queue) will be polled by this executor. All others are
    /// ignored. Must be called before `launch()`.
    pub fn listen_queues(&self, queues: &[&WorkflowQueue]) {
        if self.is_launched() {
            warn!("listen_queues called after launch — ignored");
            return;
        }
        let names: Vec<&str> = queues.iter().map(|q| q.name.as_str()).collect();
        self.inner.queue_registry.set_listen_filter(&names);
    }

    /// Register a typed workflow function.
    ///
    /// Must be called before `launch()`. Panics if called after launch or
    /// if a workflow with the same name is already registered.
    pub fn register_workflow<P, R, F, Fut>(
        &self,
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
        workflow::register_workflow(
            &self.inner.registry,
            &self.inner.name_map,
            &self.inner.launched,
            fqn,
            func,
            max_retries,
            custom_name,
        );
    }

    /// Register a raw (type-erased) workflow function.
    pub fn register_workflow_fn(
        &self,
        fqn: &str,
        func: WorkflowFn,
        max_retries: i32,
        custom_name: Option<&str>,
    ) {
        workflow::register_workflow_fn(
            &self.inner.registry,
            &self.inner.name_map,
            &self.inner.launched,
            fqn,
            func,
            max_retries,
            custom_name,
        );
    }

    /// Register a DAG workflow.
    ///
    /// Validates the graph (cycles, missing deps, duplicates), then registers it as
    /// a standard workflow function that internally runs the DAG scheduler.
    pub fn register_dag_workflow(
        &self,
        dag: DagWorkflow,
        max_retries: i32,
    ) -> Result<()> {
        dag.validate()?;

        let dag_name = dag.name.clone();
        let dag = Arc::new(dag);

        // Get the declarative engine's handlers for executing node steps
        let engine = DeclarativeWorkflowEngine::new();
        let handlers = engine.handlers().clone();
        let handlers = Arc::new(handlers);

        let erased: WorkflowFn = Arc::new(move |wf_ctx: WorkflowContext, input: Option<String>| {
            let dag = dag.clone();
            let handlers = handlers.clone();
            Box::pin(async move {
                let input_value: serde_json::Value = match input {
                    Some(s) => serde_json::from_str(&s).unwrap_or(serde_json::Value::Null),
                    None => serde_json::Value::Null,
                };
                let result = crate::dag::scheduler::execute_dag(
                    &wf_ctx, &dag, input_value, &handlers,
                )
                .await?;
                let encoded = crate::serialization::encode(&result)?;
                Ok(Some(encoded))
            })
        });

        workflow::register_workflow_fn(
            &self.inner.registry,
            &self.inner.name_map,
            &self.inner.launched,
            &dag_name,
            erased,
            max_retries,
            None,
        );

        Ok(())
    }

    // -----------------------------------------------------------------------
    // Launch
    // -----------------------------------------------------------------------

    /// Start background tasks and mark the context as launched.
    ///
    /// Migrations have already been run by `new()`. After this call, no more
    /// workflows can be registered, and `run_workflow()` becomes available.
    pub async fn launch(&self) -> Result<()> {
        if self.inner.launched.load(Ordering::Acquire) {
            return Err(DuradxError::AlreadyLaunched);
        }

        // Start notification listener (or poller for CockroachDB)
        let mut bg = self.inner.background_tasks.lock().await;

        let hub = self.inner.notification_hub.clone();
        let cancel = self.inner.cancel.clone();

        if self.inner.system_db.is_sqlite() {
            // SQLite uses polling-based notification; no LISTEN/NOTIFY listener needed.
            debug!("skipping notification listener (SQLite mode)");
        } else if self.inner.system_db.is_cockroach() {
            let handle = listener::spawn_poller(hub, Duration::from_secs(1), cancel);
            bg.push(handle);
            debug!("started notification poller (CockroachDB mode)");
        } else {
            let pool = self.inner.system_db.pool().clone();
            let handle = listener::spawn_listener(pool, hub, cancel);
            bg.push(handle);
            debug!("started notification listener (LISTEN/NOTIFY)");
        }

        // Recover pending workflows from previous executor runs.
        let executor_id = self.inner.executor_id.clone();
        let recovery_handles = recovery::recover_pending_workflows(
            &self.inner.system_db,
            &self.inner.registry,
            &self.inner.name_map,
            &self.inner.queue_registry,
            &self.inner.cancel,
            &self.inner.application_version,
            &self.inner.application_id,
            &executor_id,
            &[executor_id.as_str()],
        )
        .await;

        match recovery_handles {
            Ok(handles) => {
                info!(count = handles.len(), "duradx recovery: recovered pending workflows");
            }
            Err(e) => {
                warn!(error = %e, "duradx recovery: error recovering pending workflows (non-fatal)");
            }
        }

        // Start queue runner — polls all registered queues for enqueued workflows.
        let queue_runner = QueueRunner::start(
            self.inner.queue_registry.clone(),
            self.inner.system_db.clone(),
            self.inner.registry.clone(),
            self.inner.name_map.clone(),
            self.inner.executor_id.clone(),
            self.inner.application_version.clone(),
            self.inner.cancel.clone(),
        );
        for handle in queue_runner.into_handles() {
            bg.push(handle);
        }
        debug!("started queue runner");

        // Auto-register internal debouncer workflow (idempotent).
        workflow::register_workflow(
            &self.inner.registry,
            &self.inner.name_map,
            &self.inner.launched,
            INTERNAL_DEBOUNCER_WF_NAME,
            |ctx: WorkflowContext, input: DebouncerInput| {
                internal_debouncer_workflow(ctx, input)
            },
            0,
            None,
        );

        // Launch scheduled workflows.
        {
            let mut sched = self.inner.scheduler.lock().await;
            if sched.has_entries() {
                // Sync registered schedules to scheduler_state table
                for (name, cron) in sched.registered_schedules() {
                    if let Err(e) = self.inner.system_db.upsert_schedule(&name, &cron, &name).await {
                        warn!("Failed to sync schedule '{}' to DB: {}", name, e);
                    }
                }
                // Load paused state from DB
                if let Ok(db_schedules) = self.inner.system_db.list_schedules().await {
                    let paused = sched.paused_set();
                    for row in db_schedules {
                        if row.paused {
                            paused.insert(row.name);
                        }
                    }
                }

                sched.launch(
                    self.inner.system_db.clone(),
                    self.inner.registry.clone(),
                    self.inner.name_map.clone(),
                    self.inner.queue_registry.clone(),
                    self.inner.cancel.clone(),
                    self.inner.application_version.clone(),
                    self.inner.application_id.clone(),
                    self.inner.executor_id.clone(),
                );
                debug!("started workflow scheduler");
            }
        }

        self.inner.launched.store(true, Ordering::Release);
        info!("duradx launched");
        Ok(())
    }

    /// Returns true if `launch()` has been called successfully.
    pub fn is_launched(&self) -> bool {
        self.inner.launched.load(Ordering::Acquire)
    }

    // -----------------------------------------------------------------------
    // Workflow lifecycle management (cancel / resume / fork)
    // -----------------------------------------------------------------------

    /// Cancel a workflow by ID.
    ///
    /// Sets the workflow's status to CANCELLED. If the workflow is already in
    /// a terminal state (SUCCESS, ERROR, CANCELLED) it is left unchanged.
    pub async fn cancel_workflow(&self, workflow_id: &str) -> Result<()> {
        recovery::cancel_workflow(&self.inner.system_db, workflow_id).await
    }

    /// Resume a CANCELLED or MAX_RECOVERY_ATTEMPTS_EXCEEDED workflow.
    ///
    /// Resets the workflow to ENQUEUED on the internal queue (clears recovery
    /// attempt counter). Returns a polling handle to await the outcome.
    pub async fn resume_workflow(&self, workflow_id: &str) -> Result<Box<dyn WorkflowHandle>> {
        recovery::resume_workflow(&self.inner.system_db, workflow_id).await
    }

    /// Fork a workflow: copy its state up to `start_step`, create a new
    /// workflow execution, and return a polling handle.
    pub async fn fork_workflow(&self, params: ForkWorkflowParams) -> Result<Box<dyn WorkflowHandle>> {
        recovery::fork_workflow(&self.inner.system_db, params).await
    }

    /// List workflows matching the given filter options.
    pub async fn list_workflows(&self, opts: &[ListWorkflowsOption]) -> Result<Vec<WorkflowStatus>> {
        let mut input = ListWorkflowsInput::default();
        for opt in opts {
            opt(&mut input);
        }
        self.inner.system_db.list_workflows(&input).await
    }

    /// Retrieve a handle to an existing workflow by ID.
    ///
    /// Verifies the workflow exists and returns a polling handle.
    /// Returns an error if the workflow is not found.
    pub async fn retrieve_workflow(&self, workflow_id: &str) -> Result<Box<dyn WorkflowHandle>> {
        let input = ListWorkflowsInput {
            workflow_ids: vec![workflow_id.to_string()],
            ..Default::default()
        };
        let statuses = self.inner.system_db.list_workflows(&input).await?;
        if statuses.is_empty() {
            return Err(DuradxError::NonExistentWorkflow {
                workflow_id: workflow_id.to_string(),
            });
        }
        Ok(workflow::polling_handle(self.inner.system_db.clone(), workflow_id.to_string()))
    }

    /// Get the execution steps for a workflow by ID.
    pub async fn get_workflow_steps(&self, workflow_id: &str) -> Result<Vec<StepInfo>> {
        use crate::db::queries::operation::GetWorkflowStepsInput;
        self.inner
            .system_db
            .get_workflow_steps(&GetWorkflowStepsInput {
                workflow_id: workflow_id.to_string(),
                load_output: true,
            })
            .await
    }

    // -----------------------------------------------------------------------
    // Workflow execution
    // -----------------------------------------------------------------------

    /// Start a workflow by name with a pre-encoded (serialized) input.
    ///
    /// Returns a `WorkflowHandle` that can be used to await the result.
    pub async fn run_workflow(
        &self,
        workflow_name: &str,
        encoded_input: Option<String>,
        opts: &[WorkflowOption],
    ) -> Result<Box<dyn WorkflowHandle>> {
        if !self.is_launched() {
            return Err(DuradxError::NotLaunched);
        }

        let handle = workflow::run_workflow(
            &self.inner.system_db,
            &self.inner.registry,
            &self.inner.name_map,
            &self.inner.queue_registry,
            &self.inner.cancel,
            &self.inner.application_version,
            &self.inner.application_id,
            &self.inner.executor_id,
            self.inner.config.enable_patching,
            workflow_name,
            encoded_input,
            opts,
            None, // no parent state for top-level workflows
        )
        .await?;

        // Track active workflow
        let wf_id = handle.get_workflow_id().to_string();
        self.inner.active_workflow_ids.insert(wf_id, ());

        Ok(handle)
    }

    /// Start a typed workflow with automatic serialization of input/output.
    pub async fn run_workflow_typed<P, R>(
        &self,
        workflow_name: &str,
        input: P,
        opts: &[WorkflowOption],
    ) -> Result<workflow::TypedWorkflowHandle<R>>
    where
        P: serde::Serialize + Send + 'static,
        R: serde::de::DeserializeOwned + Send + 'static,
    {
        let encoded = crate::serialization::encode(&input)?;
        let handle = self.run_workflow(workflow_name, Some(encoded), opts).await?;
        Ok(workflow::TypedWorkflowHandle::new(handle))
    }

    // -----------------------------------------------------------------------
    // Accessors
    // -----------------------------------------------------------------------

    pub fn system_db(&self) -> &Arc<SystemDatabase> {
        &self.inner.system_db
    }

    pub fn notification_hub(&self) -> &NotificationHub {
        &self.inner.notification_hub
    }

    pub fn cancellation_token(&self) -> &CancellationToken {
        &self.inner.cancel
    }

    pub fn config(&self) -> &ProcessedConfig {
        &self.inner.config
    }

    pub fn executor_id(&self) -> &str {
        &self.inner.executor_id
    }

    pub fn application_version(&self) -> &str {
        &self.inner.application_version
    }

    pub fn application_id(&self) -> &str {
        &self.inner.application_id
    }

    pub fn registry(&self) -> &Arc<WorkflowRegistry> {
        &self.inner.registry
    }

    pub fn queue_registry(&self) -> &Arc<QueueRegistry> {
        &self.inner.queue_registry
    }

    /// Access the workflow scheduler (for admin endpoints).
    pub fn scheduler(&self) -> &tokio::sync::Mutex<WorkflowScheduler> {
        &self.inner.scheduler
    }

    /// List all registered workflows. When `scheduled_only` is true, only
    /// workflows with a non-empty cron schedule are returned.
    pub fn list_registered_workflows(&self, scheduled_only: bool) -> Vec<WorkflowRegistryEntry> {
        self.inner
            .registry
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
        self.inner.queue_registry.list()
    }

    pub fn name_map(&self) -> &Arc<WorkflowNameMap> {
        &self.inner.name_map
    }

    pub fn active_workflow_count(&self) -> usize {
        self.inner.active_workflow_ids.len()
    }

    /// Remove a workflow from the active set (called when a workflow completes).
    pub(crate) fn mark_workflow_complete(&self, workflow_id: &str) {
        self.inner.active_workflow_ids.remove(workflow_id);
    }

    // -----------------------------------------------------------------------
    // Shutdown
    // -----------------------------------------------------------------------

    /// Gracefully shut down the duradx context.
    ///
    /// 1. Cancels the cancellation token (signals all workflows & background tasks)
    /// 2. Waits for background tasks to finish (with timeout)
    /// 3. Closes the database pool
    pub async fn shutdown(&self) {
        self.shutdown_with_timeout(Duration::from_secs(30)).await;
    }

    /// Shutdown with a custom timeout for waiting on background tasks.
    pub async fn shutdown_with_timeout(&self, timeout: Duration) {
        info!("duradx shutting down");

        // Signal cancellation
        self.inner.cancel.cancel();

        // Wait for background tasks
        let mut bg = self.inner.background_tasks.lock().await;
        for handle in bg.drain(..) {
            let result = tokio::time::timeout(timeout, handle).await;
            match result {
                Ok(Ok(())) => {}
                Ok(Err(e)) => warn!(error = %e, "background task panicked during shutdown"),
                Err(_) => warn!("background task did not finish within timeout"),
            }
        }

        // Close the database pool
        self.inner.system_db.pool().close().await;

        info!(
            remaining_active = self.inner.active_workflow_ids.len(),
            "duradx shutdown complete"
        );
    }

    // -----------------------------------------------------------------------
    // Declarative Workflow Support
    // -----------------------------------------------------------------------

    /// Register a declarative workflow from a WorkflowDefinition.
    ///
    /// This is a convenience method that creates a DeclarativeWorkflowEngine,
    /// validates the definition, and registers it with this context.
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// let def = duradx::declarative::load_yaml(yaml_content)?;
    /// ctx.register_declarative_workflow(def)?;
    /// ```
    pub fn register_declarative_workflow(&self, def: WorkflowDefinition) -> Result<()> {
        let engine = DeclarativeWorkflowEngine::new();
        engine.register_workflow(self, def)
    }

    /// Load and register a declarative workflow from a YAML or JSON file.
    ///
    /// The file format is auto-detected based on extension (.yaml, .yml, .json).
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// ctx.load_declarative_workflow("workflows/my-workflow.yaml")?;
    /// ```
    pub fn load_declarative_workflow(&self, path: impl AsRef<std::path::Path>) -> Result<String> {
        let def = load_file(path)?;
        let name = def.name.clone();
        self.register_declarative_workflow(def)?;
        Ok(name)
    }

    /// Load and register multiple declarative workflows from a directory.
    ///
    /// Scans the directory for .yaml, .yml, and .json files and registers
    /// each as a workflow.
    ///
    /// # Example
    ///
    /// ```rust,ignore
    /// let registered = ctx.load_declarative_workflows_from_dir("workflows/")?;
    /// println!("Registered {} workflows", registered.len());
    /// ```
    pub fn load_declarative_workflows_from_dir(
        &self,
        dir: impl AsRef<std::path::Path>,
    ) -> Result<Vec<String>> {
        let dir = dir.as_ref();
        let mut registered = Vec::new();

        let entries = std::fs::read_dir(dir).map_err(|e| {
            DuradxError::Initialization(format!("failed to read directory '{}': {}", dir.display(), e))
        })?;

        for entry in entries {
            let entry = entry.map_err(|e| {
                DuradxError::Initialization(format!("failed to read directory entry: {}", e))
            })?;

            let path = entry.path();
            if let Some(ext) = path.extension() {
                let ext = ext.to_string_lossy().to_lowercase();
                if ext == "yaml" || ext == "yml" || ext == "json" {
                    let name = self.load_declarative_workflow(&path)?;
                    registered.push(name);
                }
            }
        }

        Ok(registered)
    }
}