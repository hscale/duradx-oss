//! Conductor WebSocket client (Phase 14).
//!
//! Maintains a persistent WebSocket connection to the DuraDX Conductor service.
//! Handles inbound command messages and dispatches to the appropriate handler,
//! mirroring Go's `conductor.go` / `conductor_protocol.go` exactly.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use rand::Rng;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;
use tokio::task::JoinHandle;
use tokio::time::{interval, timeout};
use tokio_tungstenite::connect_async;
use tokio_tungstenite::tungstenite::protocol::Message;
use tracing::{debug, error, info, warn};

use crate::context::DuradxContext;
use crate::db::queries::operation::GetWorkflowStepsInput;
use crate::db::queries::workflow::{ListWorkflowsInput, MetricData as DbMetricData};
use crate::recovery::{fork_workflow, recover_pending_workflows, resume_workflow, ForkWorkflowParams};

// ---------------------------------------------------------------------------
// Timing constants (match Go)
// ---------------------------------------------------------------------------

const PING_INTERVAL: Duration = Duration::from_secs(20);
const PING_TIMEOUT: Duration = Duration::from_secs(30);
const INITIAL_RECONNECT_WAIT: Duration = Duration::from_secs(1);
const MAX_RECONNECT_WAIT: Duration = Duration::from_secs(30);

// ---------------------------------------------------------------------------
// Protocol: message types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum MsgType {
    #[serde(rename = "executor_info")]
    ExecutorInfo,
    #[serde(rename = "recovery")]
    Recovery,
    #[serde(rename = "cancel")]
    Cancel,
    #[serde(rename = "resume")]
    Resume,
    #[serde(rename = "list_workflows")]
    ListWorkflows,
    #[serde(rename = "list_queued_workflows")]
    ListQueuedWorkflows,
    #[serde(rename = "list_steps")]
    ListSteps,
    #[serde(rename = "get_workflow")]
    GetWorkflow,
    #[serde(rename = "fork_workflow")]
    ForkWorkflow,
    #[serde(rename = "exist_pending_workflows")]
    ExistPendingWorkflows,
    #[serde(rename = "retention")]
    Retention,
    #[serde(rename = "get_metrics")]
    GetMetrics,
    #[serde(other)]
    Unknown,
}

// ---------------------------------------------------------------------------
// Base message
// ---------------------------------------------------------------------------

#[derive(Debug, Deserialize)]
struct BaseMessage {
    #[serde(rename = "type")]
    msg_type: MsgType,
    request_id: String,
}

#[derive(Debug, Serialize)]
struct BaseResponse {
    #[serde(rename = "type")]
    msg_type: String,
    request_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    error_message: Option<String>,
}

impl BaseResponse {
    fn ok(msg_type: impl Into<String>, request_id: impl Into<String>) -> Self {
        Self {
            msg_type: msg_type.into(),
            request_id: request_id.into(),
            error_message: None,
        }
    }

    fn err(msg_type: impl Into<String>, request_id: impl Into<String>, err: impl Into<String>) -> Self {
        Self {
            msg_type: msg_type.into(),
            request_id: request_id.into(),
            error_message: Some(err.into()),
        }
    }
}

// ---------------------------------------------------------------------------
// StringOrList — accepts either "foo" or ["foo","bar"]
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Default)]
struct StringOrList(Vec<String>);

impl<'de> Deserialize<'de> for StringOrList {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;

        struct Visitor;
        impl<'de> serde::de::Visitor<'de> for Visitor {
            type Value = StringOrList;

            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                write!(f, "a string or list of strings")
            }

            fn visit_str<E: Error>(self, v: &str) -> Result<Self::Value, E> {
                Ok(StringOrList(vec![v.to_string()]))
            }

            fn visit_string<E: Error>(self, v: String) -> Result<Self::Value, E> {
                Ok(StringOrList(vec![v]))
            }

            fn visit_seq<A: serde::de::SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
                let mut out = Vec::new();
                while let Some(s) = seq.next_element::<String>()? {
                    out.push(s);
                }
                Ok(StringOrList(out))
            }

            fn visit_none<E: Error>(self) -> Result<Self::Value, E> {
                Ok(StringOrList(Vec::new()))
            }

            fn visit_unit<E: Error>(self) -> Result<Self::Value, E> {
                Ok(StringOrList(Vec::new()))
            }
        }

        d.deserialize_any(Visitor)
    }
}

impl StringOrList {
    fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    fn to_vec(&self) -> Vec<String> {
        self.0.clone()
    }
}

// ---------------------------------------------------------------------------
// Protocol request/response types
// ---------------------------------------------------------------------------

// --- executor_info ---
#[derive(Debug, Serialize)]
struct ExecutorInfoResponse {
    #[serde(flatten)]
    base: BaseResponse,
    executor_id: String,
    application_version: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    hostname: Option<String>,
    duradx_version: String,
    language: String,
}

// --- recovery ---
#[derive(Debug, Deserialize)]
struct RecoveryRequest {
    executor_ids: Vec<String>,
}

#[derive(Debug, Serialize)]
struct RecoveryResponse {
    #[serde(flatten)]
    base: BaseResponse,
    success: bool,
}

// --- cancel ---
#[derive(Debug, Deserialize)]
struct CancelRequest {
    workflow_id: String,
}

#[derive(Debug, Serialize)]
struct CancelResponse {
    #[serde(flatten)]
    base: BaseResponse,
    success: bool,
}

// --- resume ---
#[derive(Debug, Deserialize)]
struct ResumeRequest {
    workflow_id: String,
}

#[derive(Debug, Serialize)]
struct ResumeResponse {
    #[serde(flatten)]
    base: BaseResponse,
    success: bool,
}

// --- list_workflows / list_queued_workflows ---
#[derive(Debug, Deserialize)]
struct ListWorkflowsRequestBody {
    #[serde(default)]
    workflow_uuids: Vec<String>,
    #[serde(default)]
    workflow_name: StringOrList,
    #[serde(default)]
    authenticated_user: StringOrList,
    start_time: Option<i64>,
    end_time: Option<i64>,
    #[serde(default)]
    status: StringOrList,
    #[serde(default)]
    application_version: StringOrList,
    #[serde(default)]
    forked_from: StringOrList,
    #[serde(default)]
    parent_workflow_id: StringOrList,
    #[serde(default)]
    queue_name: StringOrList,
    #[serde(default)]
    exclude_queue_names: Vec<String>,
    limit: Option<i64>,
    offset: Option<i64>,
    #[serde(default)]
    sort_desc: bool,
    #[serde(default)]
    workflow_id_prefix: StringOrList,
    #[serde(default)]
    load_input: bool,
    #[serde(default)]
    load_output: bool,
    #[serde(default)]
    executor_id: StringOrList,
    #[serde(default)]
    queues_only: bool,
}

#[derive(Debug, Deserialize)]
struct ListWorkflowsConductorRequest {
    request_id: String,
    body: ListWorkflowsRequestBody,
}

#[derive(Debug, Serialize)]
struct WorkflowEntry {
    #[serde(rename = "WorkflowUUID")]
    workflow_uuid: String,
    #[serde(rename = "Status", skip_serializing_if = "Option::is_none")]
    status: Option<String>,
    #[serde(rename = "WorkflowName", skip_serializing_if = "Option::is_none")]
    workflow_name: Option<String>,
    #[serde(rename = "AuthenticatedUser", skip_serializing_if = "Option::is_none")]
    authenticated_user: Option<String>,
    #[serde(rename = "AssumedRole", skip_serializing_if = "Option::is_none")]
    assumed_role: Option<String>,
    #[serde(rename = "AuthenticatedRoles", skip_serializing_if = "Option::is_none")]
    authenticated_roles: Option<String>,
    #[serde(rename = "Input", skip_serializing_if = "Option::is_none")]
    input: Option<String>,
    #[serde(rename = "Output", skip_serializing_if = "Option::is_none")]
    output: Option<String>,
    #[serde(rename = "Error", skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(rename = "CreatedAt", skip_serializing_if = "Option::is_none")]
    created_at: Option<String>,
    #[serde(rename = "UpdatedAt", skip_serializing_if = "Option::is_none")]
    updated_at: Option<String>,
    #[serde(rename = "QueueName", skip_serializing_if = "Option::is_none")]
    queue_name: Option<String>,
    #[serde(rename = "ApplicationVersion", skip_serializing_if = "Option::is_none")]
    application_version: Option<String>,
    #[serde(rename = "ExecutorID", skip_serializing_if = "Option::is_none")]
    executor_id: Option<String>,
    #[serde(rename = "WorkflowDeadlineEpochMS", skip_serializing_if = "Option::is_none")]
    workflow_deadline_epoch_ms: Option<String>,
    #[serde(rename = "DeduplicationID", skip_serializing_if = "Option::is_none")]
    deduplication_id: Option<String>,
    #[serde(rename = "Priority", skip_serializing_if = "Option::is_none")]
    priority: Option<String>,
    #[serde(rename = "QueuePartitionKey", skip_serializing_if = "Option::is_none")]
    queue_partition_key: Option<String>,
    #[serde(rename = "ForkedFrom", skip_serializing_if = "Option::is_none")]
    forked_from: Option<String>,
    #[serde(rename = "ParentWorkflowID", skip_serializing_if = "Option::is_none")]
    parent_workflow_id: Option<String>,
    #[serde(rename = "DequeuedAt", skip_serializing_if = "Option::is_none")]
    dequeued_at: Option<String>,
}

#[derive(Debug, Serialize)]
struct ListWorkflowsResponse {
    #[serde(flatten)]
    base: BaseResponse,
    output: Vec<WorkflowEntry>,
}

// --- list_steps ---
#[derive(Debug, Deserialize)]
struct ListStepsRequest {
    request_id: String,
    workflow_id: String,
}

#[derive(Debug, Serialize)]
struct StepEntry {
    function_id: i32,
    function_name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    child_workflow_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    started_at_epoch_ms: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    completed_at_epoch_ms: Option<String>,
}

#[derive(Debug, Serialize)]
struct ListStepsResponse {
    #[serde(flatten)]
    base: BaseResponse,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<Vec<StepEntry>>,
}

// --- get_workflow ---
#[derive(Debug, Deserialize)]
struct GetWorkflowRequest {
    request_id: String,
    workflow_id: String,
}

#[derive(Debug, Serialize)]
struct GetWorkflowResponse {
    #[serde(flatten)]
    base: BaseResponse,
    #[serde(skip_serializing_if = "Option::is_none")]
    output: Option<WorkflowEntry>,
}

// --- fork_workflow ---
#[derive(Debug, Deserialize)]
struct ForkWorkflowBody {
    workflow_id: String,
    start_step: i32,
    application_version: Option<String>,
    new_workflow_id: Option<String>,
}

#[derive(Debug, Deserialize)]
struct ForkWorkflowRequest {
    request_id: String,
    body: ForkWorkflowBody,
}

#[derive(Debug, Serialize)]
struct ForkWorkflowResponse {
    #[serde(flatten)]
    base: BaseResponse,
    #[serde(skip_serializing_if = "Option::is_none")]
    new_workflow_id: Option<String>,
}

// --- exist_pending_workflows ---
#[derive(Debug, Deserialize)]
struct ExistPendingRequest {
    request_id: String,
    executor_id: String,
    application_version: String,
}

#[derive(Debug, Serialize)]
struct ExistPendingResponse {
    #[serde(flatten)]
    base: BaseResponse,
    exist: bool,
}

// --- retention ---
#[derive(Debug, Deserialize)]
struct RetentionBody {
    gc_cutoff_epoch_ms: Option<i64>,
    gc_rows_threshold: Option<i32>,
    timeout_cutoff_epoch_ms: Option<i64>,
}

#[derive(Debug, Deserialize)]
struct RetentionRequest {
    request_id: String,
    body: RetentionBody,
}

#[derive(Debug, Serialize)]
struct RetentionResponse {
    #[serde(flatten)]
    base: BaseResponse,
    success: bool,
}

// --- get_metrics ---
#[derive(Debug, Deserialize)]
struct GetMetricsRequest {
    request_id: String,
    metric_class: String,
    start_time: Option<String>,
    end_time: Option<String>,
}

#[derive(Debug, Serialize)]
struct MetricData {
    metric_name: String,
    metric_type: String,
    value: f64,
}

#[derive(Debug, Serialize)]
struct GetMetricsResponse {
    #[serde(flatten)]
    base: BaseResponse,
    metrics: Vec<MetricData>,
}

// ---------------------------------------------------------------------------
// Conductor config
// ---------------------------------------------------------------------------

/// Configuration for the conductor WebSocket client.
#[derive(Debug, Clone)]
pub struct ConductorConfig {
    /// Base URL of the conductor service (e.g. `wss://conductor.example.com`).
    pub url: String,
    /// API key for authentication (embedded in the WebSocket path).
    pub api_key: String,
    /// Application name (embedded in the WebSocket path).
    pub app_name: String,
}

// ---------------------------------------------------------------------------
// Conductor
// ---------------------------------------------------------------------------

type WsStream = tokio_tungstenite::WebSocketStream<
    tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
>;

type WsSink = futures_util::stream::SplitSink<WsStream, Message>;
type WsSource = futures_util::stream::SplitStream<WsStream>;

/// Conductor WebSocket client.
pub struct Conductor {
    handle: Option<JoinHandle<()>>,
}

impl Conductor {
    /// Launch the conductor client in a background task.
    pub fn launch(ctx: DuradxContext, config: ConductorConfig) -> Self {
        let handle = tokio::spawn(run_conductor(ctx, config));
        Self { handle: Some(handle) }
    }

    /// Shut down the conductor client, waiting up to `timeout_dur`.
    pub async fn shutdown(mut self, timeout_dur: Duration) {
        if let Some(h) = self.handle.take() {
            h.abort();
            let _ = tokio::time::timeout(timeout_dur, h).await;
        }
        debug!("Conductor shut down");
    }
}

// ---------------------------------------------------------------------------
// Main loop
// ---------------------------------------------------------------------------

async fn run_conductor(ctx: DuradxContext, config: ConductorConfig) {
    let ws_url = build_ws_url(&config);
    let mut reconnect_wait = INITIAL_RECONNECT_WAIT;
    let cancel = ctx.cancellation_token().clone();

    info!(url = %ws_url, "Conductor starting");

    loop {
        // Check for cancellation before each attempt.
        if cancel.is_cancelled() {
            info!("duradx context cancelled, conductor stopping");
            return;
        }

        match connect_async(&ws_url).await {
            Err(e) => {
                warn!(error = %e, wait_ms = reconnect_wait.as_millis(), "Conductor connection failed, retrying");
                let jittered = jitter(reconnect_wait);
                tokio::select! {
                    _ = cancel.cancelled() => {
                        info!("Conductor stopping (cancelled during backoff)");
                        return;
                    }
                    _ = tokio::time::sleep(jittered) => {}
                }
                reconnect_wait = (reconnect_wait * 2).min(MAX_RECONNECT_WAIT);
                continue;
            }
            Ok((stream, _)) => {
                info!("Connected to duradx conductor");
                reconnect_wait = INITIAL_RECONNECT_WAIT;

                let (sink, source) = stream.split();
                let sink = Arc::new(Mutex::new(sink));
                let needs_reconnect = Arc::new(AtomicBool::new(false));

                // Spawn ping task
                let ping_sink = sink.clone();
                let ping_needs_reconnect = needs_reconnect.clone();
                let ping_cancel = cancel.clone();
                let ping_handle: JoinHandle<()> = tokio::spawn(async move {
                    let mut ticker = interval(PING_INTERVAL);
                    ticker.tick().await; // skip first immediate tick
                    loop {
                        tokio::select! {
                            _ = ping_cancel.cancelled() => break,
                            _ = ticker.tick() => {
                                let mut sink = ping_sink.lock().await;
                                let result = timeout(
                                    Duration::from_secs(5),
                                    sink.send(Message::Ping(vec![].into()))
                                ).await;
                                match result {
                                    Ok(Ok(())) => debug!("Conductor ping sent"),
                                    Ok(Err(e)) => {
                                        warn!(error = %e, "Conductor ping failed");
                                        ping_needs_reconnect.store(true, Ordering::SeqCst);
                                        break;
                                    }
                                    Err(_) => {
                                        warn!("Conductor ping timed out");
                                        ping_needs_reconnect.store(true, Ordering::SeqCst);
                                        break;
                                    }
                                }
                            }
                        }
                    }
                });

                // Read loop
                let disconnect = read_loop(
                    ctx.clone(),
                    sink.clone(),
                    source,
                    needs_reconnect.clone(),
                    cancel.clone(),
                )
                .await;

                ping_handle.abort();
                let _ = ping_handle.await;

                // Close sink gracefully
                {
                    let mut s = sink.lock().await;
                    let _ = s.send(Message::Close(None)).await;
                    let _ = s.close().await;
                }

                if !disconnect {
                    // Cancelled — stop completely
                    info!("Conductor stopped");
                    return;
                }

                // Reconnect with backoff + jitter
                let jittered = jitter(reconnect_wait);
                tokio::select! {
                    _ = cancel.cancelled() => {
                        info!("Conductor stopping (cancelled before reconnect)");
                        return;
                    }
                    _ = tokio::time::sleep(jittered) => {}
                }
                reconnect_wait = (reconnect_wait * 2).min(MAX_RECONNECT_WAIT);
            }
        }
    }
}

/// Returns `true` if we should reconnect, `false` if cancelled.
async fn read_loop(
    ctx: DuradxContext,
    sink: Arc<Mutex<WsSink>>,
    mut source: WsSource,
    needs_reconnect: Arc<AtomicBool>,
    cancel: tokio_util::sync::CancellationToken,
) -> bool {
    let pong_deadline = Arc::new(Mutex::new(tokio::time::Instant::now() + PING_TIMEOUT));

    loop {
        // Check if ping task requested reconnect
        if needs_reconnect.load(Ordering::SeqCst) {
            warn!("Conductor reconnect requested by ping task");
            return true;
        }

        // Check pong deadline
        {
            let deadline = *pong_deadline.lock().await;
            if tokio::time::Instant::now() > deadline {
                warn!("Conductor pong deadline exceeded, reconnecting");
                return true;
            }
        }

        tokio::select! {
            _ = cancel.cancelled() => {
                info!("Conductor read loop cancelled");
                return false;
            }
            msg = timeout(Duration::from_secs(5), source.next()) => {
                match msg {
                    Err(_) => {
                        // Timeout — check deadline on next iteration
                        continue;
                    }
                    Ok(None) => {
                        warn!("Conductor stream closed, reconnecting");
                        return true;
                    }
                    Ok(Some(Err(e))) => {
                        warn!(error = %e, "Conductor read error, reconnecting");
                        return true;
                    }
                    Ok(Some(Ok(Message::Text(text)))) => {
                        // Reset pong deadline on any received message
                        *pong_deadline.lock().await =
                            tokio::time::Instant::now() + PING_TIMEOUT;

                        let text = text.to_string();
                        let t = std::time::Instant::now();
                        if let Err(e) = handle_message(&ctx, &sink, &text).await {
                            error!(error = %e, "Conductor message handler failed");
                        }
                        debug!(latency_us = t.elapsed().as_micros(), "Handled conductor message");
                    }
                    Ok(Some(Ok(Message::Pong(_)))) => {
                        debug!("Conductor pong received");
                        *pong_deadline.lock().await =
                            tokio::time::Instant::now() + PING_TIMEOUT;
                    }
                    Ok(Some(Ok(Message::Ping(data)))) => {
                        let mut s = sink.lock().await;
                        let _ = s.send(Message::Pong(data)).await;
                    }
                    Ok(Some(Ok(Message::Close(_)))) => {
                        info!("Conductor sent close frame, reconnecting");
                        return true;
                    }
                    Ok(Some(Ok(_))) => {
                        // Binary / frame — ignore
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Message dispatch
// ---------------------------------------------------------------------------

async fn handle_message(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let base: BaseMessage = serde_json::from_str(text)?;
    debug!(msg_type = ?base.msg_type, request_id = %base.request_id, "Conductor message");

    match base.msg_type {
        MsgType::ExecutorInfo => handle_executor_info(ctx, sink, &base.request_id).await,
        MsgType::Recovery => handle_recovery(ctx, sink, text, &base.request_id).await,
        MsgType::Cancel => handle_cancel(ctx, sink, text, &base.request_id).await,
        MsgType::Resume => handle_resume(ctx, sink, text, &base.request_id).await,
        MsgType::ListWorkflows => handle_list_workflows(ctx, sink, text, &base.request_id, false).await,
        MsgType::ListQueuedWorkflows => handle_list_workflows(ctx, sink, text, &base.request_id, true).await,
        MsgType::ListSteps => handle_list_steps(ctx, sink, text).await,
        MsgType::GetWorkflow => handle_get_workflow(ctx, sink, text).await,
        MsgType::ForkWorkflow => handle_fork_workflow(ctx, sink, text).await,
        MsgType::ExistPendingWorkflows => handle_exist_pending(ctx, sink, text).await,
        MsgType::Retention => handle_retention(ctx, sink, text, &base.request_id).await,
        MsgType::GetMetrics => handle_get_metrics(ctx, sink, text).await,
        MsgType::Unknown => {
            warn!("Unknown conductor message type");
            let resp = serde_json::json!({
                "type": "unknown",
                "request_id": base.request_id,
                "error_message": "Unknown message type",
            });
            send_json(sink, &resp).await
        }
    }
}

// ---------------------------------------------------------------------------
// Handlers
// ---------------------------------------------------------------------------

async fn handle_executor_info(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    request_id: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let hostname = std::env::var("HOSTNAME").ok().or_else(|| {
        std::process::Command::new("hostname")
            .output()
            .ok()
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
    });

    let resp = ExecutorInfoResponse {
        base: BaseResponse::ok("executor_info", request_id),
        executor_id: ctx.executor_id().to_string(),
        application_version: ctx.application_version().to_string(),
        hostname,
        duradx_version: env!("CARGO_PKG_VERSION").to_string(),
        language: "rust".to_string(),
    };
    send_json(sink, &resp).await
}

async fn handle_recovery(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
    request_id: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    #[derive(Deserialize)]
    struct Req {
        executor_ids: Vec<String>,
    }
    let req: Req = serde_json::from_str(text)?;
    debug!(executor_ids = ?req.executor_ids, "Conductor: recovery request");

    let refs: Vec<&str> = req.executor_ids.iter().map(|s| s.as_str()).collect();
    let (success, error_msg) = match recover_pending_workflows(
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
    .await
    {
        Ok(handles) => {
            info!(count = handles.len(), "Conductor: recovery complete");
            (true, None)
        }
        Err(e) => {
            error!(error = %e, "Conductor: recovery failed");
            (false, Some(format!("failed to recover pending workflows: {e}")))
        }
    };

    let resp = RecoveryResponse {
        base: BaseResponse {
            msg_type: "recovery".to_string(),
            request_id: request_id.to_string(),
            error_message: error_msg,
        },
        success,
    };
    send_json(sink, &resp).await
}

async fn handle_cancel(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
    request_id: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let req: CancelRequest = serde_json::from_str(text)?;
    let (success, error_msg) = match ctx.system_db().cancel_workflow(&req.workflow_id).await {
        Ok(()) => {
            info!(workflow_id = %req.workflow_id, "Conductor: cancelled workflow");
            (true, None)
        }
        Err(e) => {
            error!(workflow_id = %req.workflow_id, error = %e, "Conductor: cancel failed");
            (false, Some(format!("failed to cancel workflow: {e}")))
        }
    };
    let resp = CancelResponse {
        base: BaseResponse { msg_type: "cancel".to_string(), request_id: request_id.to_string(), error_message: error_msg },
        success,
    };
    send_json(sink, &resp).await
}

async fn handle_resume(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
    request_id: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let req: ResumeRequest = serde_json::from_str(text)?;
    let (success, error_msg) = match resume_workflow(ctx.system_db(), &req.workflow_id).await {
        Ok(_handle) => {
            info!(workflow_id = %req.workflow_id, "Conductor: resumed workflow");
            (true, None)
        }
        Err(e) => {
            error!(workflow_id = %req.workflow_id, error = %e, "Conductor: resume failed");
            (false, Some(format!("failed to resume workflow: {e}")))
        }
    };
    let resp = ResumeResponse {
        base: BaseResponse { msg_type: "resume".to_string(), request_id: request_id.to_string(), error_message: error_msg },
        success,
    };
    send_json(sink, &resp).await
}

async fn handle_list_workflows(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
    request_id: &str,
    queued_only: bool,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let req: ListWorkflowsConductorRequest = serde_json::from_str(text)?;
    let msg_type = if queued_only { "list_queued_workflows" } else { "list_workflows" };

    let mut input = build_list_input(&req.body);
    if queued_only {
        input.queues_only = true;
        input.load_output = false;
        if input.status.is_empty() {
            input.status = vec!["PENDING".to_string(), "ENQUEUED".to_string()];
        }
    }

    let (workflows, error_msg) = match ctx.system_db().list_workflows(&input).await {
        Ok(wfs) => (wfs, None),
        Err(e) => {
            error!(error = %e, "Conductor: list_workflows failed");
            (Vec::new(), Some(format!("failed to list workflows: {e}")))
        }
    };

    let output: Vec<WorkflowEntry> = workflows.into_iter().map(format_workflow_entry).collect();
    let resp = ListWorkflowsResponse {
        base: BaseResponse {
            msg_type: msg_type.to_string(),
            request_id: request_id.to_string(),
            error_message: error_msg,
        },
        output,
    };
    send_json(sink, &resp).await
}

async fn handle_list_steps(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let req: ListStepsRequest = serde_json::from_str(text)?;

    let (steps_opt, error_msg) = match ctx
        .system_db()
        .get_workflow_steps(&GetWorkflowStepsInput {
            workflow_id: req.workflow_id.clone(),
            load_output: true,
        })
        .await
    {
        Ok(steps) => (Some(steps), None),
        Err(e) => {
            error!(workflow_id = %req.workflow_id, error = %e, "Conductor: list_steps failed");
            (None, Some(format!("failed to list workflow steps: {e}")))
        }
    };

    let output = steps_opt.map(|steps| {
        steps.into_iter().map(|s| StepEntry {
            function_id: s.function_id,
            function_name: s.function_name,
            output: s.output,
            error: s.error,
            child_workflow_id: s.child_workflow_id,
            started_at_epoch_ms: s.started_at_epoch_ms.map(|v| v.to_string()),
            completed_at_epoch_ms: s.completed_at_epoch_ms.map(|v| v.to_string()),
        }).collect()
    });

    let resp = ListStepsResponse {
        base: BaseResponse {
            msg_type: "list_steps".to_string(),
            request_id: req.request_id,
            error_message: error_msg,
        },
        output,
    };
    send_json(sink, &resp).await
}

async fn handle_get_workflow(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let req: GetWorkflowRequest = serde_json::from_str(text)?;

    let input = ListWorkflowsInput {
        workflow_ids: vec![req.workflow_id.clone()],
        limit: Some(1),
        ..Default::default()
    };

    let (entry, error_msg) = match ctx.system_db().list_workflows(&input).await {
        Ok(mut wfs) => (wfs.drain(..).next().map(format_workflow_entry), None),
        Err(e) => {
            error!(workflow_id = %req.workflow_id, error = %e, "Conductor: get_workflow failed");
            (None, Some(format!("failed to get workflow: {e}")))
        }
    };

    let resp = GetWorkflowResponse {
        base: BaseResponse {
            msg_type: "get_workflow".to_string(),
            request_id: req.request_id,
            error_message: error_msg,
        },
        output: entry,
    };
    send_json(sink, &resp).await
}

async fn handle_fork_workflow(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let req: ForkWorkflowRequest = serde_json::from_str(text)?;

    if req.body.start_step < 0 {
        let resp = ForkWorkflowResponse {
            base: BaseResponse::err("fork_workflow", &req.request_id, "invalid StartStep: cannot be negative"),
            new_workflow_id: None,
        };
        return send_json(sink, &resp).await;
    }

    let params = ForkWorkflowParams {
        original_workflow_id: req.body.workflow_id,
        forked_workflow_id: req.body.new_workflow_id,
        start_step: req.body.start_step,
        application_version: req.body.application_version,
    };

    let (new_id, error_msg) = match fork_workflow(ctx.system_db(), params).await {
        Ok(handle) => {
            let id = handle.get_workflow_id().to_string();
            info!(workflow_id = %id, "Conductor: forked workflow");
            (Some(id), None)
        }
        Err(e) => {
            error!(error = %e, "Conductor: fork_workflow failed");
            (None, Some(format!("failed to fork workflow: {e}")))
        }
    };

    let resp = ForkWorkflowResponse {
        base: BaseResponse {
            msg_type: "fork_workflow".to_string(),
            request_id: req.request_id,
            error_message: error_msg,
        },
        new_workflow_id: new_id,
    };
    send_json(sink, &resp).await
}

async fn handle_exist_pending(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let req: ExistPendingRequest = serde_json::from_str(text)?;

    let input = ListWorkflowsInput {
        status: vec!["PENDING".to_string()],
        executor_ids: vec![req.executor_id],
        application_version: vec![req.application_version],
        limit: Some(1),
        ..Default::default()
    };

    let (exist, error_msg) = match ctx.system_db().list_workflows(&input).await {
        Ok(wfs) => (!wfs.is_empty(), None),
        Err(e) => {
            error!(error = %e, "Conductor: exist_pending_workflows failed");
            (false, Some(format!("failed to check for pending workflows: {e}")))
        }
    };

    let resp = ExistPendingResponse {
        base: BaseResponse {
            msg_type: "exist_pending_workflows".to_string(),
            request_id: req.request_id,
            error_message: error_msg,
        },
        exist,
    };
    send_json(sink, &resp).await
}

async fn handle_retention(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
    request_id: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let req: RetentionRequest = serde_json::from_str(text)?;
    let mut success = true;
    let mut error_msg: Option<String> = None;

    // Garbage collection (stub — no implementation yet)
    if req.body.gc_cutoff_epoch_ms.is_some() || req.body.gc_rows_threshold.is_some() {
        debug!(
            cutoff_ms = ?req.body.gc_cutoff_epoch_ms,
            rows_threshold = ?req.body.gc_rows_threshold,
            "Conductor: garbage collect (stub)"
        );
        // Not yet implemented — log and continue.
    }

    // Timeout enforcement
    if success {
        if let Some(cutoff_ms) = req.body.timeout_cutoff_epoch_ms {
            if let Err(e) = ctx.system_db().cancel_all_before(cutoff_ms).await {
                error!(cutoff_ms = cutoff_ms, error = %e, "Conductor: retention timeout failed");
                error_msg = Some(format!("failed to timeout workflows: {e}"));
                success = false;
            } else {
                info!(cutoff_ms = cutoff_ms, "Conductor: retention timeout enforced");
            }
        }
    }

    let resp = RetentionResponse {
        base: BaseResponse {
            msg_type: "retention".to_string(),
            request_id: request_id.to_string(),
            error_message: error_msg,
        },
        success,
    };
    send_json(sink, &resp).await
}

async fn handle_get_metrics(
    ctx: &DuradxContext,
    sink: &Arc<Mutex<WsSink>>,
    text: &str,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let req: GetMetricsRequest = serde_json::from_str(text)?;

    // Parse ISO 8601 timestamps to epoch milliseconds.
    let parse_ms = |s: &str| -> Option<i64> {
        chrono::DateTime::parse_from_rfc3339(s)
            .ok()
            .map(|dt| dt.timestamp_millis())
    };

    let start_ms = req
        .start_time
        .as_deref()
        .and_then(parse_ms)
        .unwrap_or(0);
    let end_ms = req
        .end_time
        .as_deref()
        .and_then(parse_ms)
        .unwrap_or(i64::MAX);

    let (metrics, error_msg) = match ctx.system_db().get_metrics(start_ms, end_ms).await {
        Ok(rows) => {
            let out: Vec<MetricData> = rows
                .into_iter()
                .map(|r: DbMetricData| MetricData {
                    metric_name: r.metric_name,
                    metric_type: r.metric_type,
                    value: r.value,
                })
                .collect();
            (out, None)
        }
        Err(e) => (Vec::new(), Some(format!("get_metrics error: {e}"))),
    };

    let resp = GetMetricsResponse {
        base: BaseResponse {
            msg_type: "get_metrics".to_string(),
            request_id: req.request_id,
            error_message: error_msg,
        },
        metrics,
    };
    send_json(sink, &resp).await
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn build_ws_url(config: &ConductorConfig) -> String {
    // Path: /websocket/{app_name}/{api_key}
    let base = config.url.trim_end_matches('/');
    format!("{}/websocket/{}/{}", base, config.app_name, config.api_key)
}

fn jitter(base: Duration) -> Duration {
    let factor = 0.5 + rand::rng().random::<f64>();
    Duration::from_secs_f64(base.as_secs_f64() * factor)
}

fn build_list_input(body: &ListWorkflowsRequestBody) -> ListWorkflowsInput {
    let mut input = ListWorkflowsInput::default();

    if !body.workflow_uuids.is_empty() {
        input.workflow_ids = body.workflow_uuids.clone();
    }
    if !body.workflow_name.is_empty() {
        input.workflow_name = body.workflow_name.to_vec();
    }
    if !body.authenticated_user.is_empty() {
        input.authenticated_user = body.authenticated_user.to_vec();
    }
    if let Some(start) = body.start_time {
        input.start_time = Some(start);
    }
    if let Some(end) = body.end_time {
        input.end_time = Some(end);
    }
    if !body.status.is_empty() {
        input.status = body.status.to_vec();
    }
    if !body.application_version.is_empty() {
        input.application_version = body.application_version.to_vec();
    }
    if !body.forked_from.is_empty() {
        input.forked_from = body.forked_from.to_vec();
    }
    if !body.parent_workflow_id.is_empty() {
        input.parent_workflow_id = body.parent_workflow_id.to_vec();
    }
    if !body.queue_name.is_empty() {
        input.queue_name = body.queue_name.to_vec();
    }
    if !body.exclude_queue_names.is_empty() {
        input.exclude_queue_names = body.exclude_queue_names.clone();
    }
    if let Some(l) = body.limit {
        input.limit = Some(l);
    }
    if let Some(o) = body.offset {
        input.offset = Some(o);
    }
    input.sort_desc = body.sort_desc;
    if !body.workflow_id_prefix.is_empty() {
        input.workflow_id_prefix = body.workflow_id_prefix.to_vec();
    }
    input.load_input = body.load_input;
    input.load_output = body.load_output;
    if !body.executor_id.is_empty() {
        input.executor_ids = body.executor_id.to_vec();
    }
    input.queues_only = body.queues_only;
    input
}

fn format_workflow_entry(ws: crate::workflow::WorkflowStatus) -> WorkflowEntry {
    let status = ws.status;
    let dequeued_at = if status == "PENDING" {
        ws.started_at_epoch_ms.map(|v| v.to_string())
    } else {
        None
    };

    WorkflowEntry {
        workflow_uuid: ws.id,
        status: Some(status),
        workflow_name: Some(ws.name),
        authenticated_user: ws.authenticated_user,
        assumed_role: ws.assumed_role,
        authenticated_roles: ws.authenticated_roles,
        input: ws.request,
        output: ws.output,
        error: ws.error,
        created_at: Some(ws.created_at.to_string()),
        updated_at: Some(ws.updated_at.to_string()),
        queue_name: ws.queue_name,
        application_version: ws.application_version,
        executor_id: ws.executor_id,
        workflow_deadline_epoch_ms: ws.workflow_deadline_epoch_ms.map(|v| v.to_string()),
        deduplication_id: ws.deduplication_id,
        priority: Some(ws.priority.to_string()),
        queue_partition_key: ws.queue_partition_key,
        forked_from: ws.forked_from,
        parent_workflow_id: ws.parent_workflow_id,
        dequeued_at,
    }
}

async fn send_json<T: Serialize>(
    sink: &Arc<Mutex<WsSink>>,
    value: &T,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let data = serde_json::to_string(value)?;
    debug!(len = data.len(), "Conductor: sending response");
    let mut s = sink.lock().await;
    timeout(Duration::from_secs(5), s.send(Message::Text(data.into())))
        .await
        .map_err(|_| "write timeout")?
        .map_err(|e| Box::new(e) as Box<dyn std::error::Error + Send + Sync>)
}