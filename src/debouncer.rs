//! Debouncer — coalesce rapid workflow invocations into a single execution.
//!
//! The debouncer is itself an internal workflow that:
//! 1. Waits `delay` for new inputs via `recv()`.
//! 2. Resets the timer on each new message.
//! 3. Caps the total wait at `timeout` (if set).
//! 4. Executes the target workflow with the latest input once the timer expires.
//!
//! Two entry points are provided:
//! - `Debouncer` — for use inside a running duradx executor (`DuradxContext`).
//! - `DebouncerClient` — for use from an external `Client` (Phase 11).

use std::time::{Duration, SystemTime};

use serde::{Deserialize, Serialize};
use tracing::{debug, error, warn};
use uuid::Uuid;

use crate::client::{Client, with_enqueue_deduplication_id, with_list_deduplication_id, with_list_load_input, with_list_limit};
use crate::context::DuradxContext;
use crate::error::{DuradxError, Result};
use crate::queue::DURADX_INTERNAL_QUEUE_NAME;
use crate::serialization;
use crate::step::StepConfig;
use crate::workflow::{self, WorkflowContext, WorkflowHandle, WorkflowOption};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const DEBOUNCER_TOPIC: &str = "_duradx_debouncer_topic";

/// Fixed registration name for the internal debouncer workflow.
/// All `Debouncer` instances share one registration under this name.
pub const INTERNAL_DEBOUNCER_WF_NAME: &str = "__duradx_internal_debouncer_workflow__";

// ---------------------------------------------------------------------------
// Serializable input / message types
// ---------------------------------------------------------------------------

/// Input to the internal debouncer workflow.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebouncerInput {
    /// JSON-encoded initial input for the target workflow.
    pub initial_input: String,
    /// Registered name (FQN or custom name) of the target workflow.
    pub target_workflow_name: String,
    /// Pre-assigned workflow ID for the eventual target workflow execution.
    pub target_workflow_id: String,
    /// How long to delay execution on each debounce call (ms).
    pub delay_ms: u64,
    /// Maximum total delay from first call (0 = unlimited, ms).
    pub timeout_ms: u64,
    // Serialised WorkflowOptions forwarded to the target workflow.
    pub workflow_id_opt: Option<String>,
    pub queue_opt: Option<String>,
    pub dedup_id_opt: Option<String>,
    pub priority_opt: Option<i32>,
    pub authenticated_user_opt: Option<String>,
    pub assumed_role_opt: Option<String>,
    pub authenticated_roles_opt: Option<Vec<String>>,
    pub queue_partition_key_opt: Option<String>,
}

/// Message sent to an already-running debouncer to push back the timer.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebounceMessage {
    /// JSON-encoded updated input.
    pub input: String,
    /// New delay in ms.
    pub delay_ms: u64,
    /// ACK protocol: sender waits on `get_event(id)` to confirm delivery.
    pub id: String,
}

// ---------------------------------------------------------------------------
// Internal debouncer workflow
// ---------------------------------------------------------------------------

/// The internal debouncer workflow function registered under
/// `INTERNAL_DEBOUNCER_WF_NAME`.
///
/// Drives the recv-with-timeout loop and finally launches the target workflow.
pub async fn internal_debouncer_workflow(
    ctx: WorkflowContext,
    input: DebouncerInput,
) -> Result<()> {
    let delay = Duration::from_millis(input.delay_ms);
    let timeout_opt = if input.timeout_ms > 0 {
        Some(Duration::from_millis(input.timeout_ms))
    } else {
        None
    };

    // Durable step: record start epoch seconds.
    let start_secs: u64 = ctx
        .run_as_step(
            "DURADX.debounce.startTime",
            &StepConfig::new(),
            || async {
                let secs = SystemTime::now()
                    .duration_since(SystemTime::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                Ok(secs)
            },
        )
        .await?;

    let start = Duration::from_secs(start_secs);
    let max_start = timeout_opt.map(|t| start + t);

    let mut current_input = input.initial_input.clone();
    let mut current_delay = delay;

    // Recv-with-timeout loop: reset timer on each new message.
    loop {
        // Durable step: snapshot current time.
        let now_secs: u64 = ctx
            .run_as_step(
                "DURADX.debounce.loopTime",
                &StepConfig::new(),
                || async {
                    let secs = SystemTime::now()
                        .duration_since(SystemTime::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs();
                    Ok(secs)
                },
            )
            .await?;

        let now = Duration::from_secs(now_secs);
        let mut target = now + current_delay;

        // Cap at max_start if timeout is configured.
        if let Some(max) = max_start {
            if target > max {
                target = max;
            }
        }

        let remaining = if target > now { target - now } else { break };

        // Wait for a new input message or timeout expiry.
        let msg: Option<DebounceMessage> = ctx.recv(DEBOUNCER_TOPIC, remaining).await?;

        match msg {
            None => {
                // Timeout — execute with current input.
                break;
            }
            Some(m) => {
                debug!(
                    workflow_id = %ctx.workflow_id(),
                    msg_id = %m.id,
                    "debouncer: received updated input, resetting timer"
                );
                current_input = m.input;
                current_delay = Duration::from_millis(m.delay_ms);

                // ACK the message so the sender can confirm delivery.
                if !m.id.is_empty() {
                    if let Err(e) = ctx.set_event(&m.id, true).await {
                        error!(
                            msg_id = %m.id,
                            error = %e,
                            "debouncer: failed to ACK debounce message"
                        );
                    }
                }
            }
        }
    }

    // Build options for the target workflow launch.
    let mut target_opts: Vec<WorkflowOption> = vec![WorkflowOption::WithWorkflowID(
        input.target_workflow_id.clone(),
    )];
    if let Some(q) = &input.queue_opt {
        target_opts.push(WorkflowOption::WithQueue(q.clone()));
    }
    if let Some(d) = &input.dedup_id_opt {
        target_opts.push(WorkflowOption::WithDeduplicationID(d.clone()));
    }
    if let Some(p) = input.priority_opt {
        target_opts.push(WorkflowOption::WithPriority(p));
    }
    if let Some(u) = &input.authenticated_user_opt {
        target_opts.push(WorkflowOption::WithAuthenticatedUser(u.clone()));
    }
    if let Some(r) = &input.assumed_role_opt {
        target_opts.push(WorkflowOption::WithAssumedRole(r.clone()));
    }
    if let Some(roles) = &input.authenticated_roles_opt {
        target_opts.push(WorkflowOption::WithAuthenticatedRoles(roles.clone()));
    }
    if let Some(k) = &input.queue_partition_key_opt {
        target_opts.push(WorkflowOption::WithQueuePartitionKey(k.clone()));
    }

    // Launch the target workflow as a child (uses current ctx resources).
    let _ = workflow::run_workflow(
        &ctx.system_db,
        &ctx.registry,
        &ctx.name_map,
        &ctx.queue_registry,
        &ctx.cancel,
        &ctx.application_version,
        &ctx.application_id,
        &ctx.executor_id,
        ctx.enable_patching,
        &input.target_workflow_name,
        Some(current_input),
        &target_opts,
        Some(&ctx.state),
    )
    .await?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Debouncer — used from DuradxContext
// ---------------------------------------------------------------------------

/// Debouncer for a registered workflow.
///
/// Created before `launch()` via `Debouncer::new()`. After launch, call
/// `debounce()` to delay/coalesce invocations.
#[derive(Debug, Clone)]
pub struct Debouncer {
    /// Registered name (FQN or custom name) of the target workflow.
    pub workflow_name: String,
    /// Optional maximum wait from first call (zero = unlimited).
    pub timeout: Duration,
}

impl Debouncer {
    /// Create a new `Debouncer` for the given workflow name.
    pub fn new(workflow_name: impl Into<String>, timeout: Option<Duration>) -> Self {
        Self {
            workflow_name: workflow_name.into(),
            timeout: timeout.unwrap_or(Duration::ZERO),
        }
    }

    /// Debounce a workflow invocation.
    ///
    /// - `ctx`: the running duradx context.
    /// - `key`: deduplication key — all calls with the same key are coalesced.
    /// - `delay`: how long to delay before executing.
    /// - `input`: serializable input for the target workflow.
    /// - `opts`: additional workflow options forwarded to the target workflow.
    ///
    /// Returns a polling handle for the eventual target workflow execution.
    pub async fn debounce<P>(
        &self,
        ctx: &DuradxContext,
        key: &str,
        delay: Duration,
        input: &P,
        opts: &[WorkflowOption],
    ) -> Result<Box<dyn WorkflowHandle>>
    where
        P: serde::Serialize,
    {
        let encoded_input = serialization::encode(input)?;
        let target_workflow_id = Uuid::new_v4().to_string();

        let debounce_input = build_debouncer_input(
            encoded_input.clone(),
            &self.workflow_name,
            &target_workflow_id,
            delay,
            self.timeout,
            opts,
        );
        let encoded_debounce_input = serialization::encode(&debounce_input)?;
        let message_id = Uuid::new_v4().to_string();

        loop {
            // Try to start the internal debouncer workflow with dedup key.
            let run_opts = vec![
                WorkflowOption::WithQueue(DURADX_INTERNAL_QUEUE_NAME.to_string()),
                WorkflowOption::WithDeduplicationID(key.to_string()),
            ];
            match ctx
                .run_workflow(
                    INTERNAL_DEBOUNCER_WF_NAME,
                    Some(encoded_debounce_input.clone()),
                    &run_opts,
                )
                .await
            {
                Ok(_) => {
                    // Fresh debouncer started — return polling handle for target.
                    return Ok(workflow::polling_handle(
                        ctx.system_db().clone(),
                        target_workflow_id,
                    ));
                }
                Err(DuradxError::QueueDeduplicated { .. }) => {
                    // An internal debouncer is already running for this key.
                    // Find it and send it the updated input.
                    let statuses: Vec<workflow::WorkflowStatus> = ctx
                        .system_db()
                        .list_workflows(&crate::db::queries::workflow::ListWorkflowsInput {
                            deduplication_id: vec![key.to_string()],
                            limit: Some(1),
                            load_input: true,
                            ..Default::default()
                        })
                        .await?;

                    if statuses.is_empty() {
                        // Debouncer finished between check and now — retry.
                        continue;
                    }

                    let debouncer_wf_id = statuses[0].id.clone();
                    let resolved_target_id = resolve_target_id_from_status(&statuses[0]);

                    // Send updated input to the running debouncer.
                    let msg = DebounceMessage {
                        input: encoded_input.clone(),
                        delay_ms: delay.as_millis() as u64,
                        id: message_id.clone(),
                    };
                    ctx.system_db()
                        .send_notification(&crate::db::queries::notification::SendNotificationInput {
                            destination_id: debouncer_wf_id.clone(),
                            topic: DEBOUNCER_TOPIC.to_string(),
                            message: Some(serialization::encode(&msg)?),
                        })
                        .await?;

                    // Wait for ACK from the debouncer (2 s).
                    let ack_result = ctx
                        .system_db()
                        .get_event(&crate::db::queries::notification::GetEventInput {
                            workflow_id: debouncer_wf_id.clone(),
                            key: message_id.clone(),
                        })
                        .await;

                    match ack_result {
                        // get_event returned None (not set yet) — treat as timeout, retry.
                        Ok(None) => continue,
                        Ok(Some(_)) => {}
                        Err(DuradxError::Timeout(_)) => continue,
                        Err(e) => return Err(e),
                    }

                    return Ok(workflow::polling_handle(
                        ctx.system_db().clone(),
                        resolved_target_id,
                    ));
                }
                Err(e) => return Err(e),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// DebouncerClient — for use from external Client (wired in Phase 11)
// ---------------------------------------------------------------------------

/// Debouncer for use from an external `Client` (no running executor).
///
/// Unlike `Debouncer`, this uses `Client::enqueue` / `Client::send` /
/// `Client::get_event` instead of `DuradxContext::run_workflow`.
#[derive(Debug, Clone)]
pub struct DebouncerClient {
    pub workflow_name: String,
    pub timeout: Duration,
}

impl DebouncerClient {
    pub fn new(workflow_name: impl Into<String>, timeout: Option<Duration>) -> Self {
        Self {
            workflow_name: workflow_name.into(),
            timeout: timeout.unwrap_or(Duration::ZERO),
        }
    }

    pub fn workflow_name(&self) -> &str {
        &self.workflow_name
    }

    pub fn timeout(&self) -> Duration {
        self.timeout
    }

    /// Debounce a workflow invocation via an external `Client`.
    ///
    /// Semantics are identical to `Debouncer::debounce` but all DB operations
    /// go through the `Client` API (enqueue, send, get_event, list_workflows).
    pub async fn debounce<P>(
        &self,
        client: &Client,
        key: &str,
        delay: Duration,
        input: &P,
        opts: &[WorkflowOption],
    ) -> Result<Box<dyn WorkflowHandle>>
    where
        P: serde::Serialize,
    {
        let encoded_input = serialization::encode(input)?;
        let target_workflow_id = Uuid::new_v4().to_string();
        let message_id = Uuid::new_v4().to_string();

        let debounce_input = build_debouncer_input(
            encoded_input.clone(),
            &self.workflow_name,
            &target_workflow_id,
            delay,
            self.timeout,
            opts,
        );
        let encoded_debounce_input = serialization::encode(&debounce_input)?;

        loop {
            // Try to enqueue the internal debouncer workflow with dedup key.
            // enqueue expects a serde_json::Value; the internal debouncer
            // workflow input is already a JSON-encoded string, so wrap it
            // as a JSON string value so the executor can decode it correctly.
            let input_value = serde_json::Value::String(encoded_debounce_input.clone());
            let enqueue_result = client
                .enqueue(
                    DURADX_INTERNAL_QUEUE_NAME,
                    INTERNAL_DEBOUNCER_WF_NAME,
                    input_value,
                    &[
                        with_enqueue_deduplication_id(key.to_string()),
                    ],
                )
                .await;

            match enqueue_result {
                Ok(handle) => {
                    // Fresh debouncer started — return polling handle for the target.
                    // We don't need the enqueue handle itself; the target is what the caller wants.
                    let _ = handle;
                    return Ok(workflow::polling_handle(
                        client.system_db().clone(),
                        target_workflow_id,
                    ));
                }
                Err(DuradxError::QueueDeduplicated { .. }) => {
                    // An internal debouncer is already running for this key.
                    let statuses = client
                        .list_workflows(&[
                            with_list_deduplication_id(key.to_string()),
                            with_list_limit(1),
                            with_list_load_input(true),
                        ])
                        .await?;

                    if statuses.is_empty() {
                        // Debouncer finished between check and now — retry.
                        continue;
                    }

                    let debouncer_wf_id = statuses[0].id.clone();

                    // Send updated input to the running debouncer.
                    let msg = DebounceMessage {
                        input: encoded_input.clone(),
                        delay_ms: delay.as_millis() as u64,
                        id: message_id.clone(),
                    };
                    client.send(&debouncer_wf_id, &msg, DEBOUNCER_TOPIC).await?;

                    // Wait for ACK from the debouncer (2 s).
                    let ack_result: std::result::Result<Option<String>, DuradxError> = client
                        .get_event(
                            &debouncer_wf_id,
                            &message_id,
                            Duration::from_secs(2),
                        )
                        .await;

                    match ack_result {
                        Ok(None) => continue,
                        Ok(Some(_)) => {}
                        Err(DuradxError::Timeout(_)) => continue,
                        Err(e) => return Err(e),
                    }

                    // Retrieve the target workflow ID from the stored debouncer input.
                    let resolved_target_id = resolve_target_id_from_status(&statuses[0]);

                    return Ok(workflow::polling_handle(
                        client.system_db().clone(),
                        resolved_target_id,
                    ));
                }
                Err(e) => return Err(e),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

fn build_debouncer_input(
    encoded_input: String,
    target_workflow_name: &str,
    target_workflow_id: &str,
    delay: Duration,
    timeout: Duration,
    opts: &[WorkflowOption],
) -> DebouncerInput {
    let mut d = DebouncerInput {
        initial_input: encoded_input,
        target_workflow_name: target_workflow_name.to_string(),
        target_workflow_id: target_workflow_id.to_string(),
        delay_ms: delay.as_millis() as u64,
        timeout_ms: timeout.as_millis() as u64,
        workflow_id_opt: None,
        queue_opt: None,
        dedup_id_opt: None,
        priority_opt: None,
        authenticated_user_opt: None,
        assumed_role_opt: None,
        authenticated_roles_opt: None,
        queue_partition_key_opt: None,
    };

    for opt in opts {
        match opt {
            WorkflowOption::WithWorkflowID(id) => d.workflow_id_opt = Some(id.clone()),
            WorkflowOption::WithQueue(q) => d.queue_opt = Some(q.clone()),
            WorkflowOption::WithDeduplicationID(id) => d.dedup_id_opt = Some(id.clone()),
            WorkflowOption::WithPriority(p) => d.priority_opt = Some(*p),
            WorkflowOption::WithAuthenticatedUser(u) => {
                d.authenticated_user_opt = Some(u.clone())
            }
            WorkflowOption::WithAssumedRole(r) => d.assumed_role_opt = Some(r.clone()),
            WorkflowOption::WithAuthenticatedRoles(roles) => {
                d.authenticated_roles_opt = Some(roles.clone())
            }
            WorkflowOption::WithQueuePartitionKey(k) => {
                d.queue_partition_key_opt = Some(k.clone())
            }
            WorkflowOption::WithTimeout(_)
            | WorkflowOption::AsRecovery
            | WorkflowOption::WithApplicationVersion(_) => {}
        }
    }

    d
}

/// Extract the target workflow ID from the stored JSON input of a `WorkflowStatus`.
fn resolve_target_id_from_status(status: &workflow::WorkflowStatus) -> String {
    if let Some(inputs) = &status.inputs {
        if let Ok(d) = serde_json::from_str::<DebouncerInput>(inputs) {
            return d.target_workflow_id;
        }
    }
    warn!(
        workflow_id = %status.id,
        "debouncer: could not resolve target_workflow_id from status inputs, using debouncer id as fallback"
    );
    status.id.clone()
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_debouncer_new_defaults() {
        let d = Debouncer::new("my_workflow", None);
        assert_eq!(d.workflow_name, "my_workflow");
        assert_eq!(d.timeout, Duration::ZERO);
    }

    #[test]
    fn test_debouncer_with_timeout() {
        let d = Debouncer::new("my_workflow", Some(Duration::from_secs(10)));
        assert_eq!(d.timeout, Duration::from_secs(10));
    }

    #[test]
    fn test_debouncer_client_new() {
        let dc = DebouncerClient::new("process_event", None);
        assert_eq!(dc.workflow_name(), "process_event");
        assert_eq!(dc.timeout, Duration::ZERO);
    }

    #[test]
    fn test_debouncer_client_with_timeout() {
        let dc = DebouncerClient::new("process_event", Some(Duration::from_secs(5)));
        assert_eq!(dc.timeout(), Duration::from_secs(5));
    }

    #[test]
    fn test_build_debouncer_input_basic() {
        let input = build_debouncer_input(
            r#"{"x":1}"#.to_string(),
            "my_wf",
            "wf-id-123",
            Duration::from_millis(500),
            Duration::ZERO,
            &[],
        );
        assert_eq!(input.initial_input, r#"{"x":1}"#);
        assert_eq!(input.target_workflow_name, "my_wf");
        assert_eq!(input.target_workflow_id, "wf-id-123");
        assert_eq!(input.delay_ms, 500);
        assert_eq!(input.timeout_ms, 0);
        assert!(input.queue_opt.is_none());
        assert!(input.priority_opt.is_none());
    }

    #[test]
    fn test_build_debouncer_input_with_opts() {
        let opts = vec![
            WorkflowOption::WithQueue("my_queue".to_string()),
            WorkflowOption::WithPriority(5),
            WorkflowOption::WithAuthenticatedUser("alice".to_string()),
        ];
        let input = build_debouncer_input(
            "{}".to_string(),
            "wf",
            "id",
            Duration::from_secs(1),
            Duration::from_secs(30),
            &opts,
        );
        assert_eq!(input.queue_opt.as_deref(), Some("my_queue"));
        assert_eq!(input.priority_opt, Some(5));
        assert_eq!(input.authenticated_user_opt.as_deref(), Some("alice"));
        assert_eq!(input.timeout_ms, 30_000);
        assert_eq!(input.delay_ms, 1_000);
    }

    #[test]
    fn test_debounce_message_roundtrip() {
        let msg = DebounceMessage {
            input: r#"{"val":42}"#.to_string(),
            delay_ms: 1000,
            id: "msg-abc".to_string(),
        };
        let json = serde_json::to_string(&msg).unwrap();
        let decoded: DebounceMessage = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.id, "msg-abc");
        assert_eq!(decoded.delay_ms, 1000);
        assert_eq!(decoded.input, r#"{"val":42}"#);
    }

    #[test]
    fn test_debouncer_input_roundtrip() {
        let input = DebouncerInput {
            initial_input: "{}".to_string(),
            target_workflow_name: "wf".to_string(),
            target_workflow_id: "tid".to_string(),
            delay_ms: 200,
            timeout_ms: 5000,
            workflow_id_opt: None,
            queue_opt: Some("q".to_string()),
            dedup_id_opt: None,
            priority_opt: Some(3),
            authenticated_user_opt: None,
            assumed_role_opt: None,
            authenticated_roles_opt: Some(vec!["admin".to_string()]),
            queue_partition_key_opt: None,
        };
        let json = serde_json::to_string(&input).unwrap();
        let decoded: DebouncerInput = serde_json::from_str(&json).unwrap();
        assert_eq!(decoded.target_workflow_id, "tid");
        assert_eq!(decoded.priority_opt, Some(3));
        assert_eq!(decoded.authenticated_roles_opt, Some(vec!["admin".to_string()]));
    }
}