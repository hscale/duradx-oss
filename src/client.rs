//! External client for interacting with duradx workflows without running the runtime.
//!
//! `Client` connects directly to the system database and exposes the same
//! management surface as `DuradxContext` but without launching an executor.
//! Suitable for external tools, CLIs, and side-processes that need to enqueue,
//! inspect, or control workflows.

use std::sync::Arc;
use std::time::Duration;

use tokio::sync::mpsc;
use uuid::Uuid;

use crate::config::ProcessedConfig;
use crate::db::queries::notification::{GetEventInput, SendNotificationInput, DURADX_NULL_TOPIC};
use crate::db::queries::operation::GetWorkflowStepsInput;
use crate::db::queries::stream::ReadStreamInput;
use crate::db::queries::workflow::{InsertWorkflowInput, ListWorkflowsInput};
use crate::db::SystemDatabase;
use crate::error::{DuradxError, Result};
use crate::recovery::ForkWorkflowParams;
use crate::serialization::{decode, encode};
use crate::stream::StreamValue;
use crate::workflow::{polling_handle, StepInfo, WorkflowHandle, WorkflowStatus};
use crate::workflow::WorkflowStatusType;

// ---------------------------------------------------------------------------
// now_ms helper (local)
// ---------------------------------------------------------------------------

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

// ---------------------------------------------------------------------------
// Config
// ---------------------------------------------------------------------------

/// Configuration for an external `Client`.
#[derive(Debug, Clone)]
pub struct ClientConfig {
    /// PostgreSQL connection URL. Required if `system_db_pool` is not provided.
    pub database_url: Option<String>,
    /// Pre-built sqlx pool. Takes precedence over `database_url`.
    pub system_db_pool: Option<sqlx::PgPool>,
    /// Schema name (defaults to `"duradx"`).
    pub database_schema: String,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            database_url: None,
            system_db_pool: None,
            database_schema: "duradx".to_string(),
        }
    }
}

impl ClientConfig {
    pub fn new(database_url: impl Into<String>) -> Self {
        Self {
            database_url: Some(database_url.into()),
            ..Default::default()
        }
    }

    pub fn with_schema(mut self, schema: impl Into<String>) -> Self {
        self.database_schema = schema.into();
        self
    }
}

// ---------------------------------------------------------------------------
// EnqueueOption
// ---------------------------------------------------------------------------

/// Options for `Client::enqueue()`.
#[derive(Debug, Clone, Default)]
pub struct EnqueueOptions {
    pub workflow_id: Option<String>,
    pub application_version: Option<String>,
    pub deduplication_id: Option<String>,
    pub priority: Option<i32>,
    pub workflow_timeout: Option<Duration>,
    pub queue_partition_key: Option<String>,
}

/// Functional option for enqueue.
pub type EnqueueOption = Box<dyn Fn(&mut EnqueueOptions) + Send + Sync>;

pub fn with_enqueue_workflow_id(id: impl Into<String>) -> EnqueueOption {
    let id = id.into();
    Box::new(move |o| o.workflow_id = Some(id.clone()))
}

pub fn with_enqueue_application_version(v: impl Into<String>) -> EnqueueOption {
    let v = v.into();
    Box::new(move |o| o.application_version = Some(v.clone()))
}

pub fn with_enqueue_deduplication_id(id: impl Into<String>) -> EnqueueOption {
    let id = id.into();
    Box::new(move |o| o.deduplication_id = Some(id.clone()))
}

pub fn with_enqueue_priority(priority: i32) -> EnqueueOption {
    Box::new(move |o| o.priority = Some(priority))
}

pub fn with_enqueue_timeout(timeout: Duration) -> EnqueueOption {
    Box::new(move |o| o.workflow_timeout = Some(timeout))
}

pub fn with_enqueue_queue_partition_key(key: impl Into<String>) -> EnqueueOption {
    let key = key.into();
    Box::new(move |o| o.queue_partition_key = Some(key.clone()))
}

// ---------------------------------------------------------------------------
// ListWorkflowsOption
// ---------------------------------------------------------------------------

/// Functional option for `Client::list_workflows()`.
pub type ListWorkflowsOption = Box<dyn Fn(&mut ListWorkflowsInput) + Send + Sync>;

pub fn with_list_workflow_name(name: impl Into<String>) -> ListWorkflowsOption {
    let name = name.into();
    Box::new(move |i| i.workflow_name.push(name.clone()))
}

pub fn with_list_status(status: impl Into<String>) -> ListWorkflowsOption {
    let s = status.into();
    Box::new(move |i| i.status.push(s.clone()))
}

pub fn with_list_limit(limit: i64) -> ListWorkflowsOption {
    Box::new(move |i| i.limit = Some(limit))
}

pub fn with_list_offset(offset: i64) -> ListWorkflowsOption {
    Box::new(move |i| i.offset = Some(offset))
}

pub fn with_list_sort_desc(desc: bool) -> ListWorkflowsOption {
    Box::new(move |i| i.sort_desc = desc)
}

pub fn with_list_load_input(load: bool) -> ListWorkflowsOption {
    Box::new(move |i| i.load_input = load)
}

pub fn with_list_load_output(load: bool) -> ListWorkflowsOption {
    Box::new(move |i| i.load_output = load)
}

pub fn with_list_workflow_ids(ids: Vec<String>) -> ListWorkflowsOption {
    Box::new(move |i| i.workflow_ids = ids.clone())
}

pub fn with_list_start_time(ms: i64) -> ListWorkflowsOption {
    Box::new(move |i| i.start_time = Some(ms))
}

pub fn with_list_end_time(ms: i64) -> ListWorkflowsOption {
    Box::new(move |i| i.end_time = Some(ms))
}

pub fn with_list_app_version(v: impl Into<String>) -> ListWorkflowsOption {
    let v = v.into();
    Box::new(move |i| i.application_version.push(v.clone()))
}

pub fn with_list_user(u: impl Into<String>) -> ListWorkflowsOption {
    let u = u.into();
    Box::new(move |i| i.authenticated_user.push(u.clone()))
}

pub fn with_list_queue_name(q: impl Into<String>) -> ListWorkflowsOption {
    let q = q.into();
    Box::new(move |i| i.queue_name.push(q.clone()))
}

pub fn with_list_queues_only(b: bool) -> ListWorkflowsOption {
    Box::new(move |i| i.queues_only = b)
}

pub fn with_list_executor_ids(ids: Vec<String>) -> ListWorkflowsOption {
    Box::new(move |i| i.executor_ids = ids.clone())
}

pub fn with_list_forked_from(id: impl Into<String>) -> ListWorkflowsOption {
    let id = id.into();
    Box::new(move |i| i.forked_from.push(id.clone()))
}

pub fn with_list_parent_workflow_id(id: impl Into<String>) -> ListWorkflowsOption {
    let id = id.into();
    Box::new(move |i| i.parent_workflow_id.push(id.clone()))
}

pub fn with_list_deduplication_id(id: impl Into<String>) -> ListWorkflowsOption {
    let id = id.into();
    Box::new(move |i| i.deduplication_id.push(id.clone()))
}

pub fn with_list_workflow_id_prefix(p: impl Into<String>) -> ListWorkflowsOption {
    let p = p.into();
    Box::new(move |i| i.workflow_id_prefix.push(p.clone()))
}

// ---------------------------------------------------------------------------
// Client
// ---------------------------------------------------------------------------

/// External duradx client. Connects to the system database without starting an executor.
pub struct Client {
    system_db: Arc<SystemDatabase>,
}

impl Client {
    /// Create a new `Client` from a `ClientConfig`.
    pub async fn new(config: ClientConfig) -> Result<Self> {
        let database_url = config.database_url.unwrap_or_default();

        // Build a minimal ProcessedConfig so SystemDatabase::new can create / migrate.
        let processed = ProcessedConfig {
            app_name: "duradx-client".to_string(),
            database_url,
            system_db_pool: config.system_db_pool,
            database_schema: config.database_schema,
            admin_server: false,
            admin_server_port: 0,
            conductor_url: None,
            conductor_api_key: None,
            application_version: String::new(),
            executor_id: "client".to_string(),
            enable_patching: false,
            max_recovery_attempts: 0,
            api_auth: crate::security::ApiAuth::None,
        };

        let system_db = SystemDatabase::new(&processed).await?;
        Ok(Self {
            system_db: Arc::new(system_db),
        })
    }

    // -----------------------------------------------------------------------
    // enqueue
    // -----------------------------------------------------------------------

    /// Enqueue a workflow for deferred execution.
    ///
    /// The workflow is persisted with `ENQUEUED` status and will be picked up
    /// by the next running duradx executor that listens to `queue_name`.
    pub async fn enqueue(
        &self,
        queue_name: &str,
        workflow_name: &str,
        input: serde_json::Value,
        opts: &[EnqueueOption],
    ) -> Result<Box<dyn WorkflowHandle>> {
        if queue_name.is_empty() {
            return Err(DuradxError::Initialization("queue_name is required".into()));
        }
        if workflow_name.is_empty() {
            return Err(DuradxError::Initialization("workflow_name is required".into()));
        }

        let mut options = EnqueueOptions::default();
        for opt in opts {
            opt(&mut options);
        }

        // Partition key and dedup ID are mutually exclusive.
        if options.queue_partition_key.is_some() && options.deduplication_id.is_some() {
            return Err(DuradxError::Initialization(
                "queue_partition_key and deduplication_id cannot be used together".into(),
            ));
        }

        let workflow_id = options
            .workflow_id
            .clone()
            .unwrap_or_else(|| Uuid::new_v4().to_string());

        let encoded_input = encode(&input)?;

        let deadline_epoch_ms = options.workflow_timeout.map(|t| {
            now_ms() + t.as_millis() as i64
        });

        let timeout_ms = options.workflow_timeout.map(|t| t.as_millis() as i64);

        let status = WorkflowStatus {
            id: workflow_id.clone(),
            status: WorkflowStatusType::ENQUEUED.to_string(),
            name: workflow_name.to_string(),
            queue_name: Some(queue_name.to_string()),
            inputs: Some(encoded_input),
            application_version: options.application_version,
            deduplication_id: options.deduplication_id,
            priority: options.priority.unwrap_or(0),
            queue_partition_key: options.queue_partition_key,
            workflow_timeout_ms: timeout_ms,
            workflow_deadline_epoch_ms: deadline_epoch_ms,
            created_at: now_ms(),
            updated_at: now_ms(),
            authenticated_user: None,
            assumed_role: None,
            authenticated_roles: None,
            request: None,
            output: None,
            error: None,
            executor_id: None,
            application_id: None,
            class_name: None,
            config_name: None,
            recovery_attempts: 0,
            started_at_epoch_ms: None,
            forked_from: None,
            parent_workflow_id: None,
        };

        self.system_db
            .insert_workflow_status_auto(InsertWorkflowInput {
                status,
                max_retries: 0,
                owner_xid: None,
                increment_attempts: false,
            })
            .await?;

        Ok(polling_handle(self.system_db.clone(), workflow_id))
    }

    // -----------------------------------------------------------------------
    // send
    // -----------------------------------------------------------------------

    /// Send a message to a workflow.
    ///
    /// Unlike `WorkflowContext::send()`, this is not checkpointed (no workflow
    /// context exists). The notification is inserted directly.
    pub async fn send<M>(&self, destination_id: &str, message: M, topic: &str) -> Result<()>
    where
        M: serde::Serialize,
    {
        let topic_str = if topic.is_empty() {
            DURADX_NULL_TOPIC
        } else {
            topic
        };
        let encoded = encode(&message)?;
        self.system_db
            .send_notification(&SendNotificationInput {
                destination_id: destination_id.to_string(),
                topic: topic_str.to_string(),
                message: Some(encoded),
            })
            .await
    }

    // -----------------------------------------------------------------------
    // get_event
    // -----------------------------------------------------------------------

    /// Poll for a workflow event until it is set or the timeout elapses.
    ///
    /// Returns `None` on timeout, `Some(value)` when the event is set.
    pub async fn get_event<V>(
        &self,
        workflow_id: &str,
        key: &str,
        timeout: Duration,
    ) -> Result<Option<V>>
    where
        V: serde::de::DeserializeOwned,
    {
        let deadline = tokio::time::Instant::now() + timeout;

        // Subscribe before first check to avoid race.
        let mut event_rx = self.system_db.register_workflow_event(workflow_id, key);

        // Initial DB check.
        let existing = self
            .system_db
            .get_event(&GetEventInput {
                workflow_id: workflow_id.to_string(),
                key: key.to_string(),
            })
            .await?;

        if let Some(raw) = existing {
            return Ok(Some(decode(&raw)?));
        }

        // Poll via notification hub.
        loop {
            let remaining = deadline
                .checked_duration_since(tokio::time::Instant::now())
                .unwrap_or(Duration::ZERO);

            if remaining == Duration::ZERO {
                return Ok(None);
            }

            let sleep = tokio::time::sleep(remaining);
            tokio::pin!(sleep);

            tokio::select! {
                _ = &mut sleep => {
                    return Ok(None);
                }
                _ = event_rx.recv() => {
                    let val = self
                        .system_db
                        .get_event(&GetEventInput {
                            workflow_id: workflow_id.to_string(),
                            key: key.to_string(),
                        })
                        .await?;
                    if let Some(raw) = val {
                        return Ok(Some(decode(&raw)?));
                    }
                    // Spurious — keep waiting.
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // retrieve_workflow
    // -----------------------------------------------------------------------

    /// Return a polling handle for an existing workflow.
    pub async fn retrieve_workflow(&self, workflow_id: &str) -> Result<Box<dyn WorkflowHandle>> {
        let statuses = self
            .system_db
            .list_workflows(&ListWorkflowsInput {
                workflow_ids: vec![workflow_id.to_string()],
                limit: Some(1),
                ..Default::default()
            })
            .await?;

        if statuses.is_empty() {
            return Err(DuradxError::NonExistentWorkflow {
                workflow_id: workflow_id.to_string(),
            });
        }

        Ok(polling_handle(self.system_db.clone(), workflow_id.to_string()))
    }

    // -----------------------------------------------------------------------
    // list_workflows
    // -----------------------------------------------------------------------

    /// List workflows matching the given filter options.
    pub async fn list_workflows(&self, opts: &[ListWorkflowsOption]) -> Result<Vec<WorkflowStatus>> {
        let mut input = ListWorkflowsInput::default();
        for opt in opts {
            opt(&mut input);
        }
        self.system_db.list_workflows(&input).await
    }

    // -----------------------------------------------------------------------
    // cancel_workflow
    // -----------------------------------------------------------------------

    /// Cancel a running or enqueued workflow.
    pub async fn cancel_workflow(&self, workflow_id: &str) -> Result<()> {
        crate::recovery::cancel_workflow(&self.system_db, workflow_id).await
    }

    // -----------------------------------------------------------------------
    // resume_workflow
    // -----------------------------------------------------------------------

    /// Resume a cancelled or max-retries-exceeded workflow.
    pub async fn resume_workflow(&self, workflow_id: &str) -> Result<Box<dyn WorkflowHandle>> {
        crate::recovery::resume_workflow(&self.system_db, workflow_id).await
    }

    // -----------------------------------------------------------------------
    // fork_workflow
    // -----------------------------------------------------------------------

    /// Fork an existing workflow from a given step index.
    pub async fn fork_workflow(&self, params: ForkWorkflowParams) -> Result<Box<dyn WorkflowHandle>> {
        crate::recovery::fork_workflow(&self.system_db, params).await
    }

    // -----------------------------------------------------------------------
    // get_workflow_steps
    // -----------------------------------------------------------------------

    /// Retrieve the recorded steps of a workflow execution.
    pub async fn get_workflow_steps(&self, workflow_id: &str) -> Result<Vec<StepInfo>> {
        self.system_db
            .get_workflow_steps(&GetWorkflowStepsInput {
                workflow_id: workflow_id.to_string(),
                load_output: true,
            })
            .await
    }

    // -----------------------------------------------------------------------
    // read_stream / read_stream_async
    // -----------------------------------------------------------------------

    /// Read all values from a durable stream, blocking until closed or source
    /// workflow becomes inactive.
    pub async fn read_stream<R>(&self, workflow_id: &str, key: &str) -> Result<(Vec<R>, bool)>
    where
        R: serde::de::DeserializeOwned,
    {
        Self::read_stream_inner(&self.system_db, workflow_id, key).await
    }

    /// Return a channel that yields `StreamValue<R>` items as they arrive.
    pub fn read_stream_async<R>(&self, workflow_id: &str, key: &str) -> mpsc::Receiver<StreamValue<R>>
    where
        R: serde::de::DeserializeOwned + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<StreamValue<R>>(16);
        let system_db = self.system_db.clone();
        let workflow_id = workflow_id.to_string();
        let key = key.to_string();

        tokio::spawn(async move {
            match Self::read_stream_inner::<R>(&system_db, &workflow_id, &key).await {
                Ok((values, closed)) => {
                    for v in values {
                        if tx
                            .send(StreamValue {
                                value: Some(v),
                                error: None,
                                closed: false,
                            })
                            .await
                            .is_err()
                        {
                            return;
                        }
                    }
                    if closed {
                        let _ = tx
                            .send(StreamValue {
                                value: None,
                                error: None,
                                closed: true,
                            })
                            .await;
                    }
                }
                Err(e) => {
                    let _ = tx
                        .send(StreamValue {
                            value: None,
                            error: Some(e),
                            closed: false,
                        })
                        .await;
                }
            }
        });

        rx
    }

    async fn read_stream_inner<R>(
        system_db: &Arc<SystemDatabase>,
        workflow_id: &str,
        key: &str,
    ) -> Result<(Vec<R>, bool)>
    where
        R: serde::de::DeserializeOwned,
    {
        let active_statuses = [
            WorkflowStatusType::PENDING.to_string(),
            WorkflowStatusType::ENQUEUED.to_string(),
        ];

        let mut values: Vec<R> = Vec::new();
        let mut offset = 0i32;

        loop {
            let batch = system_db
                .read_stream(&ReadStreamInput {
                    workflow_id: workflow_id.to_string(),
                    key: key.to_string(),
                    from_offset: offset,
                })
                .await?;

            if batch.closed {
                // Drain any remaining entries before the sentinel.
                for entry in &batch.entries {
                    let decoded: R = decode(&entry.value)?;
                    values.push(decoded);
                }
                return Ok((values, true));
            }

            let new_entries = batch.entries.len();
            for entry in batch.entries {
                let decoded: R = decode(&entry.value)?;
                values.push(decoded);
            }

            if new_entries > 0 {
                offset += new_entries as i32;
                continue;
            }

            // No new items — check if source workflow is still active.
            let statuses = system_db
                .list_workflows(&ListWorkflowsInput {
                    workflow_ids: vec![workflow_id.to_string()],
                    limit: Some(1),
                    ..Default::default()
                })
                .await?;

            let is_active = statuses
                .first()
                .map(|s| active_statuses.iter().any(|a| a == &s.status))
                .unwrap_or(false);

            if !is_active {
                // Stream not explicitly closed but source is done.
                return Ok((values, false));
            }

            // Source still running — wait a moment and retry.
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    // -----------------------------------------------------------------------
    // shutdown
    // -----------------------------------------------------------------------

    /// Close the database connection pool and release resources.
    pub async fn shutdown(&self, _timeout: Duration) {
        self.system_db.shutdown(std::time::Duration::from_secs(5)).await;
    }

    // -----------------------------------------------------------------------
    // Accessors
    // -----------------------------------------------------------------------

    pub fn system_db(&self) -> &Arc<SystemDatabase> {
        &self.system_db
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_client_config_default_schema() {
        let config = ClientConfig::new("postgres://localhost/test");
        assert_eq!(config.database_schema, "duradx");
        assert!(config.database_url.is_some());
    }

    #[test]
    fn test_client_config_custom_schema() {
        let config = ClientConfig::new("postgres://localhost/test").with_schema("myschema");
        assert_eq!(config.database_schema, "myschema");
    }

    #[test]
    fn test_enqueue_options_default() {
        let mut opts = EnqueueOptions::default();
        with_enqueue_priority(5)(&mut opts);
        with_enqueue_deduplication_id("dedup-1")(&mut opts);
        assert_eq!(opts.priority, Some(5));
        assert_eq!(opts.deduplication_id.as_deref(), Some("dedup-1"));
    }

    #[test]
    fn test_enqueue_options_workflow_id() {
        let mut opts = EnqueueOptions::default();
        with_enqueue_workflow_id("custom-id")(&mut opts);
        with_enqueue_application_version("v1.2.3")(&mut opts);
        assert_eq!(opts.workflow_id.as_deref(), Some("custom-id"));
        assert_eq!(opts.application_version.as_deref(), Some("v1.2.3"));
    }

    #[test]
    fn test_list_workflows_options() {
        let mut input = ListWorkflowsInput::default();
        with_list_workflow_name("my_workflow")(&mut input);
        with_list_status("PENDING")(&mut input);
        with_list_limit(50)(&mut input);
        with_list_sort_desc(true)(&mut input);
        assert_eq!(input.workflow_name, vec!["my_workflow"]);
        assert_eq!(input.status, vec!["PENDING"]);
        assert_eq!(input.limit, Some(50));
        assert!(input.sort_desc);
    }

    #[test]
    fn test_with_list_start_end_time() {
        let mut input = ListWorkflowsInput::default();
        with_list_start_time(1000)(&mut input);
        with_list_end_time(2000)(&mut input);
        assert_eq!(input.start_time, Some(1000));
        assert_eq!(input.end_time, Some(2000));
    }

    #[test]
    fn test_with_list_app_version() {
        let mut input = ListWorkflowsInput::default();
        with_list_app_version("v1.2.3")(&mut input);
        with_list_app_version("v1.2.4")(&mut input);
        assert_eq!(input.application_version, vec!["v1.2.3", "v1.2.4"]);
    }

    #[test]
    fn test_with_list_user() {
        let mut input = ListWorkflowsInput::default();
        with_list_user("alice")(&mut input);
        with_list_user("bob")(&mut input);
        assert_eq!(input.authenticated_user, vec!["alice", "bob"]);
    }

    #[test]
    fn test_with_list_queue_name() {
        let mut input = ListWorkflowsInput::default();
        with_list_queue_name("my-queue")(&mut input);
        assert_eq!(input.queue_name, vec!["my-queue"]);
    }

    #[test]
    fn test_with_list_queues_only() {
        let mut input = ListWorkflowsInput::default();
        assert!(!input.queues_only);
        with_list_queues_only(true)(&mut input);
        assert!(input.queues_only);
        with_list_queues_only(false)(&mut input);
        assert!(!input.queues_only);
    }

    #[test]
    fn test_with_list_executor_ids() {
        let mut input = ListWorkflowsInput::default();
        with_list_executor_ids(vec!["exec-1".to_string(), "exec-2".to_string()])(&mut input);
        assert_eq!(input.executor_ids, vec!["exec-1", "exec-2"]);
    }

    #[test]
    fn test_with_list_forked_from() {
        let mut input = ListWorkflowsInput::default();
        with_list_forked_from("parent-wf-id")(&mut input);
        assert_eq!(input.forked_from, vec!["parent-wf-id"]);
    }

    #[test]
    fn test_with_list_parent_workflow_id() {
        let mut input = ListWorkflowsInput::default();
        with_list_parent_workflow_id("parent-123")(&mut input);
        assert_eq!(input.parent_workflow_id, vec!["parent-123"]);
    }

    #[test]
    fn test_with_list_deduplication_id() {
        let mut input = ListWorkflowsInput::default();
        with_list_deduplication_id("dedup-abc")(&mut input);
        assert_eq!(input.deduplication_id, vec!["dedup-abc"]);
    }

    #[test]
    fn test_with_list_workflow_id_prefix() {
        let mut input = ListWorkflowsInput::default();
        with_list_workflow_id_prefix("wf-2026-")(&mut input);
        with_list_workflow_id_prefix("wf-2025-")(&mut input);
        assert_eq!(input.workflow_id_prefix, vec!["wf-2026-", "wf-2025-"]);
    }
}