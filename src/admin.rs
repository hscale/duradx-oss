//! Axum-based admin HTTP server (Phase 13).
//!
//! Endpoints mirror the Go `admin_server.go` exactly, plus DuraDX extensions:
//!
//! | Method | Path                           | Description                          |
//! |--------|--------------------------------|--------------------------------------|
//! | GET    | /duradx-healthz                  | Health check                         |
//! | POST   | /duradx-workflow-recovery        | Trigger workflow recovery             |
//! | GET    | /deactivate                    | Deactivate this executor             |
//! | GET    | /duradx-workflow-queues-metadata | List registered queues               |
//! | POST   | /duradx-garbage-collect          | Garbage collect (stub)               |
//! | POST   | /duradx-global-timeout           | Cancel workflows before a cutoff     |
//! | POST   | /workflows                     | List workflows with filters          |
//! | GET    | /workflows/{id}                | Get single workflow                  |
//! | GET    | /workflows/{id}/steps          | List workflow steps                  |
//! | POST   | /workflows/{id}/cancel         | Cancel a workflow                    |
//! | POST   | /workflows/{id}/send           | Send a named event to a workflow     |
//! | POST   | /workflows/{id}/notify         | Send a notification (for recv/approval) |
//! | POST   | /workflows/{id}/resume         | Resume a workflow                    |
//! | POST   | /workflows/{id}/fork           | Fork a workflow                      |
//! | POST   | /queues                        | List queued workflows                |
//! | POST   | /enqueue                       | Enqueue a workflow for execution     |
//! | POST   | /workflow/run                  | Run inline declarative workflow      |
//! | GET    | /workflow/run/{id}             | Poll inline run status               |
//! | GET    | /workflows/{id}/state          | Query workflow state with progress    |
//! | GET    | /workflows/{id}/streams/{key}  | Read stream entries                   |

use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::extract::{Path, Query, State};
use axum::http::{Method, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use serde::{Deserialize, Serialize};
use tokio::net::TcpListener;
use tower_http::cors::{Any, CorsLayer};
use uuid::Uuid;

use tracing::{debug, error, info};

use crate::context::DuradxContext;

use crate::db::queries::events::ListEventsInput;
use crate::db::queries::notification::{SendNotificationInput, SetEventInput};
use crate::db::queries::operation::GetWorkflowStepsInput;
use crate::db::queries::stream::ReadStreamInput;
use crate::db::queries::workflow::{InsertWorkflowInput, ListWorkflowsInput};
use crate::error::DuradxError;
use crate::recovery::{fork_workflow, recover_pending_workflows, resume_workflow, ForkWorkflowParams};
use crate::serialization::encode;
use crate::workflow::{WorkflowStatus, WorkflowStatusType};

// ---------------------------------------------------------------------------
// AdminError — converts DuradxError into HTTP responses
// ---------------------------------------------------------------------------

struct AdminError(DuradxError);

impl IntoResponse for AdminError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            DuradxError::NonExistentWorkflow { .. } => StatusCode::NOT_FOUND,
            DuradxError::Initialization(_) => StatusCode::BAD_REQUEST,
            _ => StatusCode::INTERNAL_SERVER_ERROR,
        };
        (status, self.0.to_string()).into_response()
    }
}

impl From<DuradxError> for AdminError {
    fn from(e: DuradxError) -> Self {
        AdminError(e)
    }
}

type AdminResult<T> = std::result::Result<T, AdminError>;

// ---------------------------------------------------------------------------
// Shared state
// ---------------------------------------------------------------------------

struct AppState {
    ctx: DuradxContext,
    deactivated: AtomicBool,
}

// ---------------------------------------------------------------------------
// Request / response shapes
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize, Default)]
struct ListWorkflowsRequest {
    workflow_uuids: Option<Vec<String>>,
    authenticated_user: Option<String>,
    start_time: Option<i64>,    // epoch ms
    end_time: Option<i64>,      // epoch ms
    status: Option<String>,
    application_version: Option<String>,
    workflow_name: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    sort_desc: Option<bool>,
    workflow_id_prefix: Option<String>,
    load_input: Option<bool>,
    load_output: Option<bool>,
    queue_name: Option<String>,
    exclude_queue_names: Option<Vec<String>>,
}

impl ListWorkflowsRequest {
    fn to_input(&self) -> ListWorkflowsInput {
        let mut input = ListWorkflowsInput::default();

        if let Some(ids) = &self.workflow_uuids {
            input.workflow_ids = ids.clone();
        }
        if let Some(user) = &self.authenticated_user {
            input.authenticated_user = vec![user.clone()];
        }
        if let Some(start) = self.start_time {
            input.start_time = Some(start);
        }
        if let Some(end) = self.end_time {
            input.end_time = Some(end);
        }
        if let Some(s) = &self.status {
            if !s.is_empty() {
                input.status = vec![s.clone()];
            }
        }
        if let Some(v) = &self.application_version {
            input.application_version = vec![v.clone()];
        }
        if let Some(n) = &self.workflow_name {
            input.workflow_name = vec![n.clone()];
        }
        if let Some(l) = self.limit {
            input.limit = Some(l);
        }
        if let Some(o) = self.offset {
            input.offset = Some(o);
        }
        if let Some(d) = self.sort_desc {
            input.sort_desc = d;
        }
        if let Some(prefix) = &self.workflow_id_prefix {
            input.workflow_id_prefix = vec![prefix.clone()];
        }
        if let Some(li) = self.load_input {
            input.load_input = li;
        }
        if let Some(lo) = self.load_output {
            input.load_output = lo;
        }
        if let Some(q) = &self.queue_name {
            input.queue_name = vec![q.clone()];
        }
        if let Some(eq) = &self.exclude_queue_names {
            input.exclude_queue_names = eq.clone();
        }
        input
    }
}

/// Wire all time fields as epoch-ms integers (DuraDX console expectation).
#[derive(Debug, Serialize)]
struct WorkflowResponse {
    #[serde(rename = "WorkflowUUID")]
    workflow_uuid: String,
    #[serde(rename = "Status")]
    status: String,
    #[serde(rename = "WorkflowName")]
    workflow_name: String,
    #[serde(rename = "AuthenticatedUser")]
    authenticated_user: Option<String>,
    #[serde(rename = "AssumedRole")]
    assumed_role: Option<String>,
    #[serde(rename = "AuthenticatedRoles")]
    authenticated_roles: Option<String>,
    #[serde(rename = "Input")]
    input: Option<String>,
    #[serde(rename = "Output")]
    output: Option<String>,
    #[serde(rename = "Error")]
    error: Option<String>,
    #[serde(rename = "ExecutorID")]
    executor_id: Option<String>,
    #[serde(rename = "ApplicationVersion")]
    application_version: Option<String>,
    #[serde(rename = "ApplicationID")]
    application_id: Option<String>,
    #[serde(rename = "Attempts")]
    attempts: i64,
    #[serde(rename = "QueueName")]
    queue_name: Option<String>,
    #[serde(rename = "DeduplicationID")]
    deduplication_id: Option<String>,
    #[serde(rename = "Priority")]
    priority: i32,
    #[serde(rename = "QueuePartitionKey")]
    queue_partition_key: Option<String>,
    #[serde(rename = "CreatedAt")]
    created_at: i64,
    #[serde(rename = "UpdatedAt")]
    updated_at: i64,
    #[serde(rename = "StartedAt")]
    started_at: Option<i64>,
    #[serde(rename = "WorkflowDeadlineEpochMS")]
    workflow_deadline_epoch_ms: Option<i64>,
}

/// Step response matching Go's snake_case format.
#[derive(Debug, Serialize)]
struct StepResponse {
    function_id: i32,
    function_name: String,
    child_workflow_id: Option<String>,
    output: String,
    error: Option<String>,
    started_at_epoch_ms: Option<i64>,
    completed_at_epoch_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    step_id_text: Option<String>,
}

// ---------------------------------------------------------------------------
// Conversion helpers
// ---------------------------------------------------------------------------

fn to_workflow_response(ws: crate::workflow::WorkflowStatus) -> WorkflowResponse {
    WorkflowResponse {
        workflow_uuid: ws.id,
        status: ws.status,
        workflow_name: ws.name,
        authenticated_user: ws.authenticated_user,
        assumed_role: ws.assumed_role,
        authenticated_roles: ws.authenticated_roles,
        input: ws.inputs,
        output: ws.output,
        error: ws.error,
        executor_id: ws.executor_id,
        application_version: ws.application_version,
        application_id: ws.application_id,
        attempts: ws.recovery_attempts,
        queue_name: ws.queue_name,
        deduplication_id: ws.deduplication_id,
        priority: ws.priority,
        queue_partition_key: ws.queue_partition_key,
        created_at: ws.created_at,
        updated_at: ws.updated_at,
        started_at: ws.started_at_epoch_ms,
        workflow_deadline_epoch_ms: ws.workflow_deadline_epoch_ms,
    }
}

fn to_step_response(s: crate::workflow::StepInfo) -> StepResponse {
    StepResponse {
        function_id: s.function_id,
        function_name: s.function_name,
        child_workflow_id: s.child_workflow_id,
        output: s.output.unwrap_or_default(),
        error: s.error,
        started_at_epoch_ms: s.started_at_epoch_ms,
        completed_at_epoch_ms: s.completed_at_epoch_ms,
        step_id_text: s.step_id_text,
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn healthz(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let sched = state.ctx.scheduler().lock().await;
    let schedules = sched.registered_schedules();
    let queues: Vec<String> = state.ctx.queue_registry().list().iter().map(|q| q.name.clone()).collect();

    Json(serde_json::json!({
        "status": "healthy",
        "executor_id": state.ctx.executor_id(),
        "application_version": state.ctx.application_version(),
        "registered_workflows": state.ctx.registry().len(),
        "registered_queues": queues,
        "registered_schedules": schedules.len(),
        "uptime_info": {
            "deactivated": state.deactivated.load(Ordering::Relaxed)
        }
    }))
}

async fn workflow_recovery(
    State(state): State<Arc<AppState>>,
    Json(executor_ids): Json<Vec<String>>,
) -> AdminResult<Json<Vec<String>>> {
    let ctx = &state.ctx;
    let refs: Vec<&str> = executor_ids.iter().map(|s| s.as_str()).collect();

    let handles = recover_pending_workflows(
        ctx.system_db(),
        ctx.registry(),
        ctx.name_map(),
        ctx.queue_registry(),
        ctx.cancellation_token(),
        ctx.application_version(),
        ctx.application_id(),
        ctx.executor_id(),
        &refs,
    )
    .await?;

    let ids: Vec<String> = handles.iter().map(|h| h.get_workflow_id().to_string()).collect();
    info!(count = ids.len(), "Admin recovery triggered");
    Ok(Json(ids))
}

async fn deactivate(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    if state.deactivated.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
        info!(
            executor_id = state.ctx.executor_id(),
            "Deactivating duradx executor via admin endpoint"
        );
        // Signal the context cancellation token so the queue runner stops
        // accepting new work. Running workflows drain naturally.
        state.ctx.cancellation_token().cancel();
    }
    (StatusCode::OK, "deactivated")
}

async fn queues_metadata(State(state): State<Arc<AppState>>) -> impl IntoResponse {
    let queues = state.ctx.queue_registry().list();
    let meta: Vec<serde_json::Value> = queues
        .into_iter()
        .map(|q| {
            serde_json::json!({
                "name": q.name,
                "worker_concurrency": q.worker_concurrency,
                "global_concurrency": q.global_concurrency,
                "priority_enabled": q.priority_enabled,
            })
        })
        .collect();
    Json(meta)
}

#[derive(Debug, Deserialize)]
struct GarbageCollectRequest {
    cutoff_epoch_timestamp_ms: Option<i64>,
    rows_threshold: Option<i32>,
}

async fn garbage_collect(
    State(_state): State<Arc<AppState>>,
    Json(_body): Json<GarbageCollectRequest>,
) -> impl IntoResponse {
    // Garbage collection is not yet implemented — return 204 as in Go stub.
    StatusCode::NO_CONTENT
}

#[derive(Debug, Deserialize)]
struct GlobalTimeoutRequest {
    cutoff_epoch_timestamp_ms: i64,
}

async fn global_timeout(
    State(state): State<Arc<AppState>>,
    Json(body): Json<GlobalTimeoutRequest>,
) -> AdminResult<StatusCode> {
    state
        .ctx
        .system_db()
        .cancel_all_before(body.cutoff_epoch_timestamp_ms)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_workflows(
    State(state): State<Arc<AppState>>,
    body: Option<Json<ListWorkflowsRequest>>,
) -> AdminResult<Json<Vec<WorkflowResponse>>> {
    let req = body.map(|b| b.0).unwrap_or_default();
    let input = req.to_input();

    let workflows = state.ctx.system_db().list_workflows(&input).await?;
    let response: Vec<WorkflowResponse> = workflows.into_iter().map(to_workflow_response).collect();
    Ok(Json(response))
}

async fn get_workflow(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> AdminResult<Json<WorkflowResponse>> {
    let input = ListWorkflowsInput {
        workflow_ids: vec![id.clone()],
        limit: Some(1),
        ..Default::default()
    };
    let mut workflows = state.ctx.system_db().list_workflows(&input).await?;
    if workflows.is_empty() {
        return Err(AdminError(DuradxError::NonExistentWorkflow { workflow_id: id }));
    }
    Ok(Json(to_workflow_response(workflows.remove(0))))
}

async fn get_workflow_steps(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> AdminResult<Json<Vec<StepResponse>>> {
    let steps = state
        .ctx
        .system_db()
        .get_workflow_steps(&GetWorkflowStepsInput {
            workflow_id: id,
            load_output: true,
        })
        .await?;
    let response: Vec<StepResponse> = steps.into_iter().map(to_step_response).collect();
    Ok(Json(response))
}

async fn get_workflow_events(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    query: axum::extract::Query<WorkflowEventsQuery>,
) -> AdminResult<Json<Vec<crate::db::queries::events::WorkflowEvent>>> {
    let events = state
        .ctx
        .system_db()
        .list_workflow_events(&ListEventsInput {
            workflow_uuid: id,
            limit: query.limit,
            offset: query.offset,
        })
        .await?;
    Ok(Json(events))
}

#[derive(Debug, Deserialize, Default)]
struct WorkflowEventsQuery {
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn cancel_workflow(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> AdminResult<StatusCode> {
    state.ctx.system_db().cancel_workflow(&id).await?;
    info!(workflow_id = %id, "Admin cancelled workflow");
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// POST /workflows/{id}/send — deliver a named event to a running workflow
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct SendEventRequest {
    key: String,
    value: serde_json::Value,
}

async fn send_workflow_event(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<SendEventRequest>,
) -> AdminResult<StatusCode> {
    let value_str = serde_json::to_string(&req.value)
        .map_err(|e| AdminError(DuradxError::Internal(format!("failed to serialize event value: {e}"))))?;

    state
        .ctx
        .system_db()
        .set_event(&SetEventInput {
            workflow_id: id.clone(),
            function_id: 0, // external event injection, not tied to a workflow step
            key: req.key.clone(),
            value: Some(value_str),
        })
        .await?;

    info!(workflow_id = %id, key = %req.key, "Admin sent event to workflow");
    Ok(StatusCode::NO_CONTENT)
}

// ---------------------------------------------------------------------------
// POST /workflows/{id}/notify — send a notification message to a running workflow
// ---------------------------------------------------------------------------
// Used by approval steps and other recv()-based communication.
// Unlike /send (which sets key-value events), /notify inserts a notification
// that is consumed by WorkflowContext::recv().

#[derive(Debug, Deserialize)]
struct SendNotifyRequest {
    /// Topic name (must match the topic used in recv()).
    topic: String,
    /// Message payload (serialized and delivered to recv()).
    message: serde_json::Value,
}

async fn send_workflow_notification(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    Json(req): Json<SendNotifyRequest>,
) -> AdminResult<StatusCode> {
    let encoded = crate::serialization::encode(&req.message)
        .map_err(|e| AdminError(DuradxError::Internal(format!("failed to encode message: {e}"))))?;

    state
        .ctx
        .system_db()
        .send_notification(&SendNotificationInput {
            destination_id: id.clone(),
            topic: req.topic.clone(),
            message: Some(encoded),
        })
        .await?;

    // Signal in-process waiters so recv() wakes up immediately.
    // The PG trigger also fires pg_notify, but for same-process delivery
    // we need to poke the DashMap broadcast channel directly.
    if let Some(sender) = state.ctx.system_db().workflow_notifications.get(&id) {
        let _ = sender.send(());
    }

    info!(workflow_id = %id, topic = %req.topic, "Admin sent notification to workflow");
    Ok(StatusCode::NO_CONTENT)
}

async fn resume_workflow_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> AdminResult<StatusCode> {
    resume_workflow(state.ctx.system_db(), &id).await?;
    info!(workflow_id = %id, "Admin resumed workflow");
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Debug, Deserialize, Default)]
struct ForkRequest {
    start_step: Option<i32>,
    new_workflow_id: Option<String>,
    application_version: Option<String>,
}

async fn fork_workflow_handler(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    body: Option<Json<ForkRequest>>,
) -> AdminResult<Json<serde_json::Value>> {
    let req = body.map(|b| b.0).unwrap_or_default();

    let params = ForkWorkflowParams {
        original_workflow_id: id.clone(),
        forked_workflow_id: req.new_workflow_id,
        start_step: req.start_step.unwrap_or(0),
        application_version: req.application_version,
    };

    let handle = fork_workflow(state.ctx.system_db(), params).await?;
    let workflow_id = handle.get_workflow_id();
    info!(original = %id, forked = %workflow_id, "Admin forked workflow");
    Ok(Json(serde_json::json!({"workflow_id": workflow_id})))
}

async fn list_queued_workflows(
    State(state): State<Arc<AppState>>,
    body: Option<Json<ListWorkflowsRequest>>,
) -> AdminResult<Json<Vec<WorkflowResponse>>> {
    let req = body.map(|b| b.0).unwrap_or_default();
    let mut input = req.to_input();

    // Default to ENQUEUED + PENDING if no status filter provided.
    if input.status.is_empty() {
        input.status = vec![
            WorkflowStatusType::ENQUEUED.to_string(),
            WorkflowStatusType::PENDING.to_string(),
        ];
    }
    // Restrict to queued workflows only.
    input.queues_only = true;

    let workflows = state.ctx.system_db().list_workflows(&input).await?;
    let response: Vec<WorkflowResponse> = workflows.into_iter().map(to_workflow_response).collect();
    Ok(Json(response))
}

// ---------------------------------------------------------------------------
// GET /workflows/{id}/streams/{key} — read stream entries
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct ReadStreamQuery {
    #[serde(default)]
    offset: Option<i32>,
    #[serde(default)]
    limit: Option<i32>,
}

async fn get_workflow_stream(
    State(state): State<Arc<AppState>>,
    Path((id, key)): Path<(String, String)>,
    Query(params): Query<ReadStreamQuery>,
) -> AdminResult<Json<Vec<serde_json::Value>>> {
    let offset = params.offset.unwrap_or(0);
    let limit = params.limit.unwrap_or(100);

    let result = state
        .ctx
        .system_db()
        .read_stream(&ReadStreamInput {
            workflow_id: id,
            key,
            from_offset: offset,
        })
        .await?;

    let values: Vec<serde_json::Value> = result
        .entries
        .into_iter()
        .take(limit as usize)
        .map(|entry| {
            // Try to parse the stored value as JSON; fall back to raw string.
            serde_json::from_str::<serde_json::Value>(&entry.value)
                .unwrap_or_else(|_| serde_json::Value::String(entry.value))
        })
        .collect();

    Ok(Json(values))
}

// ---------------------------------------------------------------------------
// POST /enqueue — enqueue a workflow for deferred execution
// ---------------------------------------------------------------------------

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

#[derive(Debug, Deserialize)]
struct EnqueueRequest {
    /// Queue name the workflow will be submitted to.
    queue_name: String,
    /// Registered workflow function name.
    workflow_name: String,
    /// Arbitrary JSON input passed to the workflow function.
    #[serde(default)]
    input: serde_json::Value,
    /// Optional deterministic workflow ID (auto-generated UUID if omitted).
    workflow_id: Option<String>,
    /// Optional deduplication ID to prevent duplicate enqueues.
    deduplication_id: Option<String>,
    /// Optional priority (lower = higher priority, default 0).
    priority: Option<i32>,
    /// Optional timeout in seconds.
    timeout_secs: Option<u64>,
    /// Optional partition key for partitioned queues.
    queue_partition_key: Option<String>,
    /// Optional application version tag.
    application_version: Option<String>,
}

#[derive(Debug, Serialize)]
struct EnqueueResponse {
    workflow_id: String,
    status: String,
    queue_name: String,
}

async fn enqueue_workflow(
    State(state): State<Arc<AppState>>,
    Json(req): Json<EnqueueRequest>,
) -> AdminResult<Json<EnqueueResponse>> {
    if req.queue_name.is_empty() {
        return Err(AdminError(DuradxError::Initialization(
            "queue_name is required".into(),
        )));
    }
    if req.workflow_name.is_empty() {
        return Err(AdminError(DuradxError::Initialization(
            "workflow_name is required".into(),
        )));
    }
    if req.queue_partition_key.is_some() && req.deduplication_id.is_some() {
        return Err(AdminError(DuradxError::Initialization(
            "queue_partition_key and deduplication_id cannot be used together".into(),
        )));
    }

    let workflow_id = req.workflow_id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let encoded_input = encode(&req.input)
        .map_err(|e| AdminError(DuradxError::Initialization(format!("failed to encode input: {e}"))))?;

    let timeout_ms = req.timeout_secs.map(|s| (s * 1000) as i64);
    let deadline_epoch_ms = req.timeout_secs.map(|s| now_ms() + (s * 1000) as i64);

    let status = WorkflowStatus {
        id: workflow_id.clone(),
        status: WorkflowStatusType::ENQUEUED.to_string(),
        name: req.workflow_name.clone(),
        queue_name: Some(req.queue_name.clone()),
        inputs: Some(encoded_input),
        application_version: req.application_version,
        deduplication_id: req.deduplication_id,
        priority: req.priority.unwrap_or(0),
        queue_partition_key: req.queue_partition_key,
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

    state
        .ctx
        .system_db()
        .insert_workflow_status_auto(InsertWorkflowInput {
            status,
            max_retries: 0,
            owner_xid: None,
            increment_attempts: false,
        })
        .await?;

    info!(
        workflow_id = %workflow_id,
        workflow_name = %req.workflow_name,
        queue_name = %req.queue_name,
        "Workflow enqueued via admin API"
    );

    Ok(Json(EnqueueResponse {
        workflow_id,
        status: WorkflowStatusType::ENQUEUED.to_string(),
        queue_name: req.queue_name,
    }))
}

// ---------------------------------------------------------------------------
// GET /workflows/{id}/state — structured workflow state with progress info
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize)]
struct ProgressInfo {
    total_steps: usize,
    completed: usize,
    running: usize,
    pending: usize,
    failed: usize,
    percentage: f64,
}

#[derive(Debug, Serialize)]
struct DagNodeInfo {
    id: String,
    depends_on: Vec<String>,
}

#[derive(Debug, Serialize)]
struct WorkflowStateResponse {
    workflow_id: String,
    name: String,
    workflow_type: String,
    status: String,
    progress: ProgressInfo,
    started_at: Option<i64>,
    elapsed_ms: Option<i64>,
    /// DAG node dependency info (null for sequential workflows).
    dag_nodes: Option<Vec<DagNodeInfo>>,
}

async fn get_workflow_state(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> AdminResult<Json<WorkflowStateResponse>> {
    // Fetch workflow status
    let input = ListWorkflowsInput {
        workflow_ids: vec![id.clone()],
        limit: Some(1),
        ..Default::default()
    };
    let mut workflows = state.ctx.system_db().list_workflows(&input).await?;
    if workflows.is_empty() {
        return Err(AdminError(DuradxError::NonExistentWorkflow {
            workflow_id: id,
        }));
    }
    let wf = workflows.remove(0);

    // Fetch all steps
    let steps = state
        .ctx
        .system_db()
        .get_workflow_steps(&GetWorkflowStepsInput {
            workflow_id: id.clone(),
            load_output: false,
        })
        .await
        .unwrap_or_default();

    // Determine workflow type: if any step has a step_id_text it's a DAG workflow
    let workflow_type = if steps.iter().any(|s| s.step_id_text.is_some()) {
        "dag"
    } else {
        "sequential"
    };

    // Count steps by status
    let total_steps = steps.len();
    let mut completed: usize = 0;
    let mut failed: usize = 0;
    let mut running: usize = 0;
    let mut pending: usize = 0;

    for step in &steps {
        if step.error.is_some() {
            failed += 1;
        } else if step.completed_at_epoch_ms.is_some() {
            completed += 1;
        } else if step.started_at_epoch_ms.is_some() {
            running += 1;
        } else {
            pending += 1;
        }
    }

    let percentage = if total_steps == 0 {
        0.0
    } else {
        (completed as f64 / total_steps as f64) * 100.0
    };

    // Calculate elapsed time
    let elapsed_ms = wf.started_at_epoch_ms.map(|started| now_ms() - started);

    // Extract DAG node dependency info from __dag_meta__ step if this is a DAG workflow
    let dag_nodes = if workflow_type == "dag" {
        extract_dag_nodes(&steps)
    } else {
        None
    };

    // Exclude __dag_meta__ from step counts
    let total_steps = if dag_nodes.is_some() { total_steps.saturating_sub(1) } else { total_steps };
    let completed = if dag_nodes.is_some() { completed.saturating_sub(1) } else { completed };
    let percentage = if total_steps == 0 {
        0.0
    } else {
        (completed as f64 / total_steps as f64) * 100.0
    };

    Ok(Json(WorkflowStateResponse {
        workflow_id: wf.id,
        name: wf.name,
        workflow_type: workflow_type.to_string(),
        status: wf.status,
        progress: ProgressInfo {
            total_steps,
            completed,
            running,
            pending,
            failed,
            percentage,
        },
        started_at: wf.started_at_epoch_ms,
        elapsed_ms,
        dag_nodes,
    }))
}

/// Extract DAG node dependency info from the __dag_meta__ checkpoint step.
fn extract_dag_nodes(steps: &[crate::workflow::StepInfo]) -> Option<Vec<DagNodeInfo>> {
    // Find the __dag_meta__ step by step_id_text
    let meta_step = steps.iter().find(|s| {
        s.step_id_text.as_deref() == Some("__dag_meta__")
    })?;

    let output = meta_step.output.as_ref()?;

    // Output is base64-encoded JSON (duradx wire format)
    let decoded = crate::serialization::decode::<serde_json::Value>(output).ok()?;

    // Parse the array of {id, depends_on} objects
    let arr = decoded.as_array()?;
    let mut nodes = Vec::with_capacity(arr.len());
    for item in arr {
        let id = item.get("id")?.as_str()?.to_string();
        let depends_on = item
            .get("depends_on")
            .and_then(|v| v.as_array())
            .map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect())
            .unwrap_or_default();
        nodes.push(DagNodeInfo { id, depends_on });
    }

    Some(nodes)
}

// ---------------------------------------------------------------------------
// GET /workers — list all registered workers
// ---------------------------------------------------------------------------

async fn list_workers_handler(
    State(state): State<Arc<AppState>>,
) -> AdminResult<Json<Vec<crate::db::queries::worker::WorkerInfo>>> {
    let workers = state.ctx.system_db().list_workers().await?;
    Ok(Json(workers))
}

// ---------------------------------------------------------------------------
// Schedule management
// ---------------------------------------------------------------------------

#[derive(Serialize)]
struct ScheduleResponse {
    name: String,
    workflow_name: String,
    cron_expression: String,
    paused: bool,
    last_run_at: Option<i64>,
    next_run_at: Option<String>,
}

async fn list_schedules_handler(
    State(state): State<Arc<AppState>>,
) -> AdminResult<Json<Vec<ScheduleResponse>>> {
    // Get registered schedules directly from the scheduler (has cron expressions)
    let (registered, paused_set) = {
        let sched = state.ctx.scheduler().lock().await;
        (sched.registered_schedules(), sched.paused_set())
    };

    // Get DB state (paused flags, last_run_at)
    let db_rows = state.ctx.system_db().list_schedules().await.unwrap_or_default();
    let db_map: std::collections::HashMap<String, _> = db_rows.into_iter().map(|r| (r.name.clone(), r)).collect();

    let mut result = Vec::new();
    for (name, cron_expr) in &registered {
        let db_row = db_map.get(name);
        let is_paused = paused_set.contains(name);

        // Parse cron to compute next run time
        let next_run = if !is_paused {
            cron::Schedule::from_str(cron_expr)
                .ok()
                .and_then(|s| s.upcoming(chrono::Utc).next())
                .map(|t| t.to_rfc3339())
        } else {
            None
        };

        result.push(ScheduleResponse {
            name: name.clone(),
            workflow_name: name.clone(),
            cron_expression: cron_expr.clone(),
            paused: is_paused,
            last_run_at: db_row.and_then(|r| r.last_run_at),
            next_run_at: next_run,
        });
    }

    Ok(Json(result))
}

async fn pause_schedule_handler(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> AdminResult<Json<serde_json::Value>> {
    // Verify schedule exists and set paused
    {
        let sched = state.ctx.scheduler().lock().await;
        let registered = sched.registered_schedules();
        if !registered.iter().any(|(n, _)| n == &name) {
            return Err(AdminError(DuradxError::Internal(format!("schedule not found: {name}"))));
        }
        sched.paused_set().insert(name.clone());
    }
    // Persist to DB
    state.ctx.system_db().set_schedule_paused(&name, true).await?;

    Ok(Json(serde_json::json!({"name": name, "paused": true})))
}

async fn resume_schedule_handler(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> AdminResult<Json<serde_json::Value>> {
    {
        let sched = state.ctx.scheduler().lock().await;
        let registered = sched.registered_schedules();
        if !registered.iter().any(|(n, _)| n == &name) {
            return Err(AdminError(DuradxError::Internal(format!("schedule not found: {name}"))));
        }
        sched.paused_set().remove(&name);
    }
    state.ctx.system_db().set_schedule_paused(&name, false).await?;

    Ok(Json(serde_json::json!({"name": name, "paused": false})))
}

async fn trigger_schedule_handler(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
) -> AdminResult<Json<serde_json::Value>> {
    {
        let sched = state.ctx.scheduler().lock().await;
        let registered = sched.registered_schedules();
        if !registered.iter().any(|(n, _)| n == &name) {
            return Err(AdminError(DuradxError::Internal(format!("schedule not found: {name}"))));
        }
    }

    let now = chrono::Utc::now();
    let input_json = crate::serialization::encode(&now)
        .map_err(|e| AdminError(DuradxError::Internal(format!("encode error: {e}"))))?;

    let workflow_id = format!("manual-{}-{}", name, now.to_rfc3339());

    let opts = vec![
        crate::workflow::WorkflowOption::WithWorkflowID(workflow_id.clone()),
        crate::workflow::WorkflowOption::WithQueue(
            crate::queue::DURADX_INTERNAL_QUEUE_NAME.to_string(),
        ),
    ];

    let _ = crate::workflow::run_workflow(
        state.ctx.system_db(),
        state.ctx.registry(),
        state.ctx.name_map(),
        state.ctx.queue_registry(),
        state.ctx.cancellation_token(),
        state.ctx.application_version(),
        state.ctx.application_id(),
        state.ctx.executor_id(),
        false,
        &name,
        Some(input_json),
        &opts,
        None,
    )
    .await?;

    Ok(Json(serde_json::json!({
        "workflow_id": workflow_id,
        "name": name,
        "triggered_at": now.to_rfc3339()
    })))
}

#[derive(Deserialize)]
struct UpdateCronRequest {
    cron_expression: String,
}

async fn update_schedule_cron_handler(
    State(state): State<Arc<AppState>>,
    Path(name): Path<String>,
    Json(body): Json<UpdateCronRequest>,
) -> AdminResult<Json<serde_json::Value>> {
    // Validate the cron expression
    let new_schedule = cron::Schedule::from_str(&body.cron_expression)
        .map_err(|e| AdminError(DuradxError::Internal(format!("invalid cron expression: {e}"))))?;

    // Verify schedule exists and apply override
    {
        let sched = state.ctx.scheduler().lock().await;
        let registered = sched.registered_schedules();
        if !registered.iter().any(|(n, _)| n == &name) {
            return Err(AdminError(DuradxError::Internal(format!("schedule not found: {name}"))));
        }
        sched.cron_overrides().insert(name.clone(), new_schedule);
    }

    // Persist to DB
    state.ctx.system_db().upsert_schedule(&name, &body.cron_expression, &name).await?;

    Ok(Json(serde_json::json!({
        "name": name,
        "cron_expression": body.cron_expression
    })))
}

// ---------------------------------------------------------------------------
// AdminServer
// ---------------------------------------------------------------------------

/// Axum-based admin HTTP server.
pub struct AdminServer {
    port: u16,
    handle: Option<tokio::task::JoinHandle<()>>,
}

impl AdminServer {
    /// Build and start the admin server on `port`.
    pub async fn start(ctx: DuradxContext, port: u16) -> std::io::Result<Self> {
        let state = Arc::new(AppState {
            ctx,
            deactivated: AtomicBool::new(false),
        });

        let cors = CorsLayer::new()
            .allow_methods([Method::GET, Method::POST, Method::PUT, Method::DELETE, Method::OPTIONS])
            .allow_headers(Any)
            .allow_origin(Any);

        let router = Router::new()
            .route("/duradx-healthz", get(healthz))
            .route("/duradx-workflow-recovery", post(workflow_recovery))
            .route("/deactivate", get(deactivate))
            .route("/duradx-workflow-queues-metadata", get(queues_metadata))
            .route("/duradx-garbage-collect", post(garbage_collect))
            .route("/duradx-global-timeout", post(global_timeout))
            .route("/workflows", post(list_workflows))
            .route("/workflows/{id}", get(get_workflow))
            .route("/workflows/{id}/steps", get(get_workflow_steps))
            .route("/workflows/{id}/state", get(get_workflow_state))
            .route("/workflows/{id}/streams/{key}", get(get_workflow_stream))
            .route("/workflows/{id}/events", get(get_workflow_events))
            .route("/workflows/{id}/cancel", post(cancel_workflow))
            .route("/workflows/{id}/send", post(send_workflow_event))
            .route("/workflows/{id}/notify", post(send_workflow_notification))
            .route("/workflows/{id}/resume", post(resume_workflow_handler))
            .route("/workflows/{id}/fork", post(fork_workflow_handler))
            .route("/queues", post(list_queued_workflows))
            .route("/enqueue", post(enqueue_workflow))
            .route("/workflow/run", post(run_inline_workflow))
            .route("/workflow/run/{id}", get(get_inline_run_status))
            .route("/workers", get(list_workers_handler))
            .route("/schedules", get(list_schedules_handler))
            .route("/schedules/{name}/pause", post(pause_schedule_handler))
            .route("/schedules/{name}/resume", post(resume_schedule_handler))
            .route("/schedules/{name}/trigger", post(trigger_schedule_handler))
            .route("/schedules/{name}/cron", post(update_schedule_cron_handler))
            .layer(cors)
            .with_state(state);

        let addr = format!("0.0.0.0:{port}");
        let listener = TcpListener::bind(&addr).await?;
        info!(port = port, "Admin server listening");

        let handle = tokio::spawn(async move {
            if let Err(e) = axum::serve(listener, router).await {
                error!("Admin server error: {e}");
            }
        });

        Ok(Self {
            port,
            handle: Some(handle),
        })
    }

    /// Gracefully shut down the admin server.
    pub async fn shutdown(mut self, _timeout: Duration) {
        debug!(port = self.port, "Admin server shutting down");
        if let Some(h) = self.handle.take() {
            h.abort();
            let _ = h.await;
        }
        debug!("Admin server stopped");
    }

    pub fn port(&self) -> u16 {
        self.port
    }
}

// ---------------------------------------------------------------------------
// POST /workflow/run — run an inline declarative workflow immediately
// ---------------------------------------------------------------------------

/// Request body for POST /workflow/run
///
/// The `definition` is a complete `WorkflowDefinition` JSON object.
/// It is wrapped together with `input` and enqueued as the payload for
/// the pre-registered `example_agent_pipeline` inline runner.
#[derive(Debug, Deserialize)]
struct RunInlineRequest {
    /// Inline declarative workflow definition.
    definition: serde_json::Value,
    /// Optional JSON input passed into the workflow's expression context.
    #[serde(default)]
    input: serde_json::Value,
    /// Optional deterministic workflow ID (auto-generated UUID if omitted).
    #[serde(default)]
    workflow_id: Option<String>,
    /// Queue to submit to (default: "example-agents").
    #[serde(default)]
    queue_name: Option<String>,
    /// Runner workflow name (default: "example_agent_pipeline").
    #[serde(default)]
    runner_name: Option<String>,
    /// User who submitted the workflow (persisted, queryable).
    #[serde(default)]
    authenticated_user: Option<String>,
    /// Application identifier (e.g. agent slug, job type).
    #[serde(default)]
    application_id: Option<String>,
}

#[derive(Debug, Serialize)]
struct RunInlineResponse {
    workflow_id: String,
    status: String,
    queue_name: String,
}

/// POST /workflow/run — enqueue a declarative workflow for immediate execution.
///
/// The definition is passed as the payload of the pre-registered
/// `example_agent_pipeline` inline runner (registered in dev_server before
/// launch). The runner deserializes the definition at execution time and
/// executes each step via the built-in declarative step handlers.
async fn run_inline_workflow(
    State(state): State<Arc<AppState>>,
    Json(req): Json<RunInlineRequest>,
) -> AdminResult<Json<RunInlineResponse>> {
    let workflow_id = req.workflow_id.unwrap_or_else(|| Uuid::new_v4().to_string());
    let queue_name = req.queue_name.unwrap_or_else(|| "example-agents".to_string());
    let runner_name = req.runner_name.unwrap_or_else(|| "example_agent_pipeline".to_string());

    // Wrap definition + input into the payload expected by the inline runner.
    let payload = serde_json::json!({
        "definition": req.definition,
        "input": req.input,
    });

    let encoded_input = encode(&payload).map_err(|e| {
        AdminError(DuradxError::Initialization(format!(
            "failed to encode payload: {e}"
        )))
    })?;

    let deadline_epoch_ms = now_ms() + 600_000; // 10 min default timeout

    let status = WorkflowStatus {
        id: workflow_id.clone(),
        status: WorkflowStatusType::ENQUEUED.to_string(),
        name: runner_name.clone(),
        queue_name: Some(queue_name.clone()),
        inputs: Some(encoded_input),
        application_version: None,
        deduplication_id: None,
        priority: 0,
        queue_partition_key: None,
        workflow_timeout_ms: Some(600_000),
        workflow_deadline_epoch_ms: Some(deadline_epoch_ms),
        created_at: now_ms(),
        updated_at: now_ms(),
        authenticated_user: req.authenticated_user,
        assumed_role: None,
        authenticated_roles: None,
        request: None,
        output: None,
        error: None,
        executor_id: None,
        application_id: req.application_id,
        class_name: None,
        config_name: None,
        recovery_attempts: 0,
        started_at_epoch_ms: None,
        forked_from: None,
        parent_workflow_id: None,
    };

    state
        .ctx
        .system_db()
        .insert_workflow_status_auto(InsertWorkflowInput {
            status,
            max_retries: 0,
            owner_xid: None,
            increment_attempts: false,
        })
        .await?;

    info!(
        workflow_id = %workflow_id,
        runner_name = %runner_name,
        queue_name = %queue_name,
        "Inline declarative workflow enqueued via /workflow/run"
    );

    Ok(Json(RunInlineResponse {
        workflow_id,
        status: WorkflowStatusType::ENQUEUED.to_string(),
        queue_name,
    }))
}

// ---------------------------------------------------------------------------
// GET /workflow/run/{id} — poll status of an inline run
// ---------------------------------------------------------------------------

async fn get_inline_run_status(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
) -> AdminResult<Json<serde_json::Value>> {
    let input = ListWorkflowsInput {
        workflow_ids: vec![id.clone()],
        limit: Some(1),
        ..Default::default()
    };
    let mut workflows = state
        .ctx
        .system_db()
        .list_workflows(&input)
        .await
        .map_err(AdminError)?;
    if workflows.is_empty() {
        return Err(AdminError(DuradxError::NonExistentWorkflow {
            workflow_id: id.clone(),
        }));
    }
    let wf = to_workflow_response(workflows.remove(0));

    let steps = state
        .ctx
        .system_db()
        .get_workflow_steps(&GetWorkflowStepsInput {
            workflow_id: id.clone(),
            load_output: true,
        })
        .await
        .unwrap_or_default();

    let steps_json: Vec<serde_json::Value> = steps
        .into_iter()
        .map(|s| {
            let sr = to_step_response(s);
            serde_json::json!({
                "step_name": sr.function_name,
                "status": if sr.error.is_some() { "error" } else if sr.completed_at_epoch_ms.is_some() { "completed" } else { "running" },
                "output": sr.output,
                "error": sr.error,
            })
        })
        .collect();

    Ok(Json(serde_json::json!({
        "workflow_id": wf.workflow_uuid,
        "status": wf.status,
        "output": wf.output,
        "error": wf.error,
        "steps": steps_json,
    })))
}