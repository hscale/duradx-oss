# Human-in-the-Loop Workflows

This guide covers patterns for building workflows that pause, wait for human
input, and resume durably. Every technique here survives process restarts --
DuraDX checkpoints the wait state so a workflow that has been paused for three
days picks up exactly where it left off after a deploy or crash.

## Core Primitives for Human Interaction

DuraDX provides two complementary communication models for human-in-the-loop
workflows. Both are available on `WorkflowContext` and must be called from
within a workflow function (not from inside a step).

### Message Passing: `send` / `recv`

Point-to-point messages with topic filtering. A message is consumed exactly
once -- after `recv` returns, the message is deleted from the database.

```rust
// Workflow side: pause and wait for a human decision
let decision: Option<ApprovalDecision> = wf_ctx
    .recv("approval", Duration::from_secs(86400))
    .await?;

// External side: deliver the decision (from a web handler, CLI, etc.)
client.send("workflow-id", decision, "approval").await?;
```

| Method | Signature | Description |
|--------|-----------|-------------|
| `recv` | `recv<M>(topic, timeout) -> Option<M>` | Pause the workflow until a message arrives on `topic` or the timeout expires. Returns `None` on timeout. |
| `send` | `send(destination_id, message, topic)` | Deliver a message to another workflow's `recv`. Works from `WorkflowContext` or `Client`. |

### Key-Value Events: `set_event` / `get_event`

Durable key-value pairs scoped to a workflow. Unlike messages, events are not
consumed on read -- they persist and can be read by any workflow or external
client at any time.

```rust
// Workflow side: publish status so external systems can observe
wf_ctx.set_event("status", "awaiting_approval").await?;

// Another workflow or external client: read the status
let status: Option<String> = wf_ctx
    .get_event("target-workflow-id", "status", Duration::from_secs(60))
    .await?;
```

| Method | Signature | Description |
|--------|-----------|-------------|
| `set_event` | `set_event(key, value)` | Publish a key-value pair on the current workflow. Setting the same key overwrites the previous value. |
| `get_event` | `get_event(workflow_id, key, timeout) -> Option<V>` | Read an event from any workflow. Polls until the key exists or the timeout expires. |

### When to Use Which

| Use Case | Primitive | Why |
|----------|-----------|-----|
| Approval gate (approve/reject) | `recv` / `send` | One-time consumed message; the decision should not be re-read by other consumers. |
| Publish observable status | `set_event` | Dashboards and other workflows need to read the current state without consuming it. |
| Wait for another workflow's result | `get_event` | The producing workflow sets the event once; multiple consumers can read it. |
| Notify a workflow to wake up | `send` / `recv` | Point-to-point wakeup signal with a payload. |

---

## Single Approver Pattern

The most common human-in-the-loop pattern: a workflow reaches a decision point,
pauses with `recv`, and an external system delivers the decision via `send`.

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;
use std::time::Duration;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct PurchaseOrder {
    po_id: String,
    amount_cents: u64,
    requester: String,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct ApprovalDecision {
    approved: bool,
    reviewer: String,
    comment: Option<String>,
}

async fn purchase_order_workflow(
    ctx: WorkflowContext,
    po: PurchaseOrder,
) -> Result<String> {
    // Step 1: Validate the purchase order
    ctx.run_as_step("validate", &StepConfig::default(), || {
        let amt = po.amount_cents;
        async move {
            if amt == 0 {
                return Err(DuradxError::StepExecution("zero amount".into()));
            }
            Ok::<(), DuradxError>(())
        }
    }).await?;

    // Step 2: Signal that the workflow is waiting for approval.
    // This event is readable by dashboards and the approval UI.
    ctx.set_event("status", "awaiting_approval").await?;

    // Step 3: Pause and wait up to 7 days for a human decision.
    let decision: Option<ApprovalDecision> = ctx
        .recv("approval", Duration::from_secs(7 * 24 * 3600))
        .await?;

    // Step 4: Act on the decision
    match decision {
        Some(d) if d.approved => {
            ctx.set_event("status", "approved").await?;
            ctx.run_as_step("fulfill_order", &StepConfig::default(), || {
                let id = po.po_id.clone();
                async move {
                    // Place the order with the supplier ...
                    Ok::<String, DuradxError>(format!("fulfilled_{id}"))
                }
            }).await
        }
        Some(d) => {
            ctx.set_event("status", "rejected").await?;
            Ok(format!("rejected by {}: {}", d.reviewer, d.comment.unwrap_or_default()))
        }
        None => {
            ctx.set_event("status", "expired").await?;
            Ok("expired_no_response".into())
        }
    }
}
```

The `recv` call is durable. If the process restarts while waiting, the workflow
resumes and waits only for the remaining time until the 7-day deadline.

---

## Multi-Approver Patterns

### Any-of (First Responder Wins)

Use `go_step` + `select_step` to race multiple approval receivers. The first
approver to respond wins, and the result is checkpointed so replay is
deterministic.

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;
use std::time::Duration;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct Decision {
    approved: bool,
    reviewer: String,
}

async fn any_of_approval(
    ctx: WorkflowContext,
    input: serde_json::Value,
) -> Result<String> {
    ctx.set_event("status", "awaiting_any_approver").await?;

    // Spawn concurrent receivers on different topics — one per approver pool
    let handle_manager = ctx.go_step(
        "wait_manager",
        StepConfig::default(),
        || async {
            // In practice, you could use separate recv topics per approver,
            // or a single topic where the first sender wins.
            Ok::<String, DuradxError>("manager_topic".into())
        },
    )?;

    let handle_director = ctx.go_step(
        "wait_director",
        StepConfig::default(),
        || async {
            Ok::<String, DuradxError>("director_topic".into())
        },
    )?;

    // select_step returns the result of whichever completes first.
    // The winning index is checkpointed for deterministic replay.
    let _first_topic = ctx
        .select_step(vec![handle_manager, handle_director], "first_approver")
        .await?;

    // Now recv on the single approval topic — the first sender wins
    let decision: Option<Decision> = ctx
        .recv("approval", Duration::from_secs(7 * 24 * 3600))
        .await?;

    match decision {
        Some(d) if d.approved => Ok(format!("approved by {}", d.reviewer)),
        Some(d) => Ok(format!("rejected by {}", d.reviewer)),
        None => Ok("expired".into()),
    }
}
```

A simpler variant uses a single `recv` on one topic. Whichever external caller
sends first delivers the message; later sends queue up but are never consumed
if the workflow has already moved past the `recv`.

```rust
// Simple any-of: one recv, multiple potential senders
ctx.set_event("status", "awaiting_any_approver").await?;

let decision: Option<Decision> = ctx
    .recv("approval", Duration::from_secs(7 * 24 * 3600))
    .await?;
// First client.send(..., "approval") wins.
```

### All-of (Collect Every Approval)

Loop over `recv` calls to collect a decision from each required approver.

```rust
async fn all_of_approval(
    ctx: WorkflowContext,
    approvers: Vec<String>,
) -> Result<String> {
    let mut approved_count = 0;
    let mut rejected_by = Vec::new();

    for approver in &approvers {
        ctx.set_event("status", &format!("awaiting_{approver}")).await?;

        // Each approver sends on their own topic
        let topic = format!("approval_{approver}");
        let decision: Option<Decision> = ctx
            .recv(&topic, Duration::from_secs(48 * 3600))
            .await?;

        match decision {
            Some(d) if d.approved => approved_count += 1,
            Some(d) => rejected_by.push(d.reviewer),
            None => rejected_by.push(format!("{approver} (timeout)")),
        }
    }

    if rejected_by.is_empty() {
        ctx.set_event("status", "all_approved").await?;
        Ok("all_approved".into())
    } else {
        ctx.set_event("status", "rejected").await?;
        Ok(format!("rejected by: {}", rejected_by.join(", ")))
    }
}
```

### Quorum (N of M Must Approve)

A variation of all-of that short-circuits once enough approvals (or rejections)
have been collected.

```rust
async fn quorum_approval(
    ctx: WorkflowContext,
    approvers: Vec<String>,
    required: usize,  // e.g., 3 of 5
) -> Result<String> {
    let total = approvers.len();
    let mut approved = 0usize;
    let mut rejected = 0usize;

    for (i, approver) in approvers.iter().enumerate() {
        // Short-circuit: enough approvals collected
        if approved >= required {
            break;
        }
        // Short-circuit: impossible to reach quorum
        let remaining = total - i;
        if approved + remaining < required {
            break;
        }

        let topic = format!("approval_{approver}");
        ctx.set_event("status", &format!("awaiting_{approver} ({approved}/{required})")).await?;

        let decision: Option<Decision> = ctx
            .recv(&topic, Duration::from_secs(48 * 3600))
            .await?;

        match decision {
            Some(d) if d.approved => approved += 1,
            _ => rejected += 1,
        }
    }

    if approved >= required {
        ctx.set_event("status", "quorum_reached").await?;
        Ok(format!("approved ({approved}/{total})"))
    } else {
        ctx.set_event("status", "quorum_not_reached").await?;
        Ok(format!("rejected ({approved}/{required} needed)"))
    }
}
```

---

## Timeout and Escalation

When a human does not respond in time, escalate to the next authority level.
Chain `recv` calls with increasing timeouts.

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;
use std::time::Duration;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct EscalationConfig {
    levels: Vec<EscalationLevel>,
    auto_action_on_final_timeout: String, // "approve" or "reject"
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct EscalationLevel {
    role: String,           // e.g., "manager", "vp", "cfo"
    topic: String,          // e.g., "approval_manager"
    timeout_secs: u64,      // e.g., 86400 (24h)
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct Decision {
    approved: bool,
    reviewer: String,
}

async fn escalating_approval(
    ctx: WorkflowContext,
    config: EscalationConfig,
) -> Result<String> {
    for level in &config.levels {
        ctx.set_event("status", &format!("awaiting_{}", level.role)).await?;
        ctx.set_event("current_approver_role", &level.role).await?;

        let decision: Option<Decision> = ctx
            .recv(&level.topic, Duration::from_secs(level.timeout_secs))
            .await?;

        match decision {
            Some(d) if d.approved => {
                ctx.set_event("status", "approved").await?;
                return Ok(format!("approved by {} ({})", d.reviewer, level.role));
            }
            Some(d) => {
                ctx.set_event("status", "rejected").await?;
                return Ok(format!("rejected by {} ({})", d.reviewer, level.role));
            }
            None => {
                // Timeout — escalate to the next level
                ctx.set_event("status", &format!("escalated_from_{}", level.role)).await?;
                continue;
            }
        }
    }

    // All levels timed out — apply the automatic action
    ctx.set_event("status", &format!("auto_{}", config.auto_action_on_final_timeout)).await?;
    Ok(format!("auto_{} (all approvers timed out)", config.auto_action_on_final_timeout))
}
```

Usage:

```rust
let config = EscalationConfig {
    levels: vec![
        EscalationLevel {
            role: "manager".into(),
            topic: "approval_manager".into(),
            timeout_secs: 24 * 3600,     // 24 hours
        },
        EscalationLevel {
            role: "vp".into(),
            topic: "approval_vp".into(),
            timeout_secs: 48 * 3600,     // 48 hours
        },
        EscalationLevel {
            role: "cfo".into(),
            topic: "approval_cfo".into(),
            timeout_secs: 72 * 3600,     // 72 hours
        },
    ],
    auto_action_on_final_timeout: "reject".into(),
};
```

Each `recv` is a separate durable checkpoint. If the process restarts during the
VP's 48-hour window, the workflow resumes and waits only for the remaining time.

---

## Webhook Integration

### Axum Endpoint Using `Client::send`

Build a webhook handler that delivers approval decisions to waiting workflows.

```rust
use axum::{extract::{Path, State}, Json, routing::post};
use duradx::client::{Client, ClientConfig};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Clone)]
struct AppState {
    client: Arc<Client>,
}

#[derive(Deserialize)]
struct ApprovalPayload {
    approved: bool,
    reviewer: String,
    comment: Option<String>,
}

async fn approve_webhook(
    State(state): State<AppState>,
    Path(workflow_id): Path<String>,
    Json(payload): Json<ApprovalPayload>,
) -> axum::http::StatusCode {
    match state.client.send(&workflow_id, &payload, "approval").await {
        Ok(()) => axum::http::StatusCode::NO_CONTENT,
        Err(e) => {
            tracing::error!(workflow_id = %workflow_id, error = %e, "failed to send approval");
            axum::http::StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

// In main():
// let client = Client::new(ClientConfig::new(db_url)).await.unwrap();
// let app = axum::Router::new()
//     .route("/webhooks/approve/:workflow_id", post(approve_webhook))
//     .with_state(AppState { client: Arc::new(client) });
```

### Using the Admin API Directly

DuraDX exposes two admin endpoints for external communication:

**`POST /workflows/{id}/notify`** -- delivers a message consumed by `recv()`:

```bash
curl -X POST http://localhost:3001/workflows/wf-abc-123/notify \
  -H "Content-Type: application/json" \
  -d '{
    "topic": "approval",
    "message": {
      "approved": true,
      "reviewer": "jane@example.com",
      "comment": "Looks good"
    }
  }'
```

**`POST /workflows/{id}/send`** -- sets a key-value event read by `get_event()`:

```bash
curl -X POST http://localhost:3001/workflows/wf-abc-123/send \
  -H "Content-Type: application/json" \
  -d '{
    "key": "external_status",
    "value": "verified"
  }'
```

The distinction mirrors the primitives: `/notify` feeds `recv` (consumed once),
`/send` feeds `get_event` (persistent key-value).

### Generating Approval URLs

Embed the workflow ID in a URL so the approver can click a link in an email or
Slack message. The link points to your webhook handler.

```rust
fn build_approval_url(base_url: &str, workflow_id: &str, action: &str) -> String {
    format!("{base_url}/webhooks/approve/{workflow_id}?action={action}")
}

// Inside the workflow, after reaching the approval gate:
ctx.set_event("approval_url_approve",
    build_approval_url("https://app.example.com", ctx.workflow_id(), "approve")
).await?;
ctx.set_event("approval_url_reject",
    build_approval_url("https://app.example.com", ctx.workflow_id(), "reject")
).await?;
```

Your notification service (email, Slack, etc.) reads these events via
`GET /workflows/{id}/events` and includes the links in the message.

---

## Declarative Approval Step

For workflows defined in YAML, use the built-in `type: approval` step. It
wraps `recv` with automatic event publishing and structured output.

```yaml
name: document_review
description: Submit document for legal review before publishing

steps:
  - name: prepare_document
    type: http
    config:
      method: POST
      url: "https://api.example.com/documents/prepare"
      body:
        doc_id: "${input.doc_id}"

  - name: legal_review
    type: approval
    config:
      message: "Legal review required for document ${input.doc_id}"
      topic: "legal_review"
      timeout_seconds: 172800  # 48 hours

  - name: handle_decision
    type: condition
    config:
      condition: "${steps.legal_review.output.status == 'approved'}"
      then:
        - name: publish
          type: http
          config:
            method: POST
            url: "https://api.example.com/documents/${input.doc_id}/publish"
            body:
              approved_by: "${steps.legal_review.output.response.approved_by}"
      else:
        - name: log_rejection
          type: log
          config:
            level: warn
            message: "Document ${input.doc_id} not approved: ${steps.legal_review.output.status}"
```

The `approval` step output has this structure:

```json
{
  "status": "approved",
  "message": "Legal review required for document DOC-42",
  "topic": "legal_review",
  "response": {
    "approved": true,
    "approved_by": "counsel@example.com"
  }
}
```

Possible values for `status`: `"approved"`, `"rejected"`, `"timeout"`.

While the step is waiting, an `awaiting_approval` event is published on the
workflow, visible in the DuraDX console and via the
`GET /workflows/{id}/events` API. The event is cleared when the step resolves.

Send the approval from any client:

```bash
curl -X POST http://localhost:3001/workflows/{workflow_id}/notify \
  -H "Content-Type: application/json" \
  -d '{
    "topic": "legal_review",
    "message": {
      "approved": true,
      "approved_by": "counsel@example.com"
    }
  }'
```

---

## Complete Example: Expense Approval with Escalation

This example ties together the single-approver pattern, timeout escalation,
webhook integration, and testing.

### Workflow Function

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;
use serde::{Deserialize, Serialize};
use std::time::Duration;

#[derive(Serialize, Deserialize, Clone)]
struct ExpenseReport {
    id: String,
    amount_cents: u64,
    submitter: String,
    department: String,
}

#[derive(Serialize, Deserialize, Clone)]
struct ApprovalDecision {
    approved: bool,
    reviewer: String,
    comment: Option<String>,
}

async fn expense_approval(
    ctx: WorkflowContext,
    report: ExpenseReport,
) -> Result<String> {
    // Step 1: Validate
    ctx.run_as_step("validate", &StepConfig::default(), || {
        let amt = report.amount_cents;
        async move {
            if amt == 0 {
                return Err(DuradxError::StepExecution("zero amount".into()));
            }
            if amt > 10_000_000 {
                return Err(DuradxError::StepExecution("exceeds $100k limit".into()));
            }
            Ok::<(), DuradxError>(())
        }
    }).await?;

    // Step 2: Notify the submitter that the report is under review
    ctx.run_as_step("notify_submitter", &StepConfig::default(), || {
        let submitter = report.submitter.clone();
        let id = report.id.clone();
        async move {
            // Send email/Slack notification ...
            tracing::info!(submitter = %submitter, report_id = %id, "notified submitter");
            Ok::<(), DuradxError>(())
        }
    }).await?;

    // Step 3: Manager approval (24-hour timeout)
    ctx.set_event("status", "awaiting_manager").await?;
    ctx.set_event("pending_approver", "manager").await?;

    let manager_decision: Option<ApprovalDecision> = ctx
        .recv("approval_manager", Duration::from_secs(24 * 3600))
        .await?;

    match manager_decision {
        Some(d) if d.approved => {
            ctx.set_event("status", "approved").await?;
            return reimburse(&ctx, &report).await;
        }
        Some(d) => {
            ctx.set_event("status", "rejected").await?;
            return Ok(format!("rejected by manager {}", d.reviewer));
        }
        None => {
            // Timeout — escalate to VP
        }
    }

    // Step 4: VP approval (48-hour timeout)
    ctx.set_event("status", "awaiting_vp").await?;
    ctx.set_event("pending_approver", "vp").await?;

    let vp_decision: Option<ApprovalDecision> = ctx
        .recv("approval_vp", Duration::from_secs(48 * 3600))
        .await?;

    match vp_decision {
        Some(d) if d.approved => {
            ctx.set_event("status", "approved").await?;
            return reimburse(&ctx, &report).await;
        }
        Some(d) => {
            ctx.set_event("status", "rejected").await?;
            return Ok(format!("rejected by VP {}", d.reviewer));
        }
        None => {
            // Timeout — auto-reject
        }
    }

    // Step 5: Auto-reject after all timeouts
    ctx.set_event("status", "auto_rejected").await?;
    Ok("auto_rejected (all approvers timed out)".into())
}

async fn reimburse(
    ctx: &WorkflowContext,
    report: &ExpenseReport,
) -> Result<String> {
    ctx.run_as_step("process_reimbursement", &StepConfig::default(), || {
        let id = report.id.clone();
        let amount = report.amount_cents;
        async move {
            // Call payment system ...
            tracing::info!(report_id = %id, amount_cents = amount, "reimbursement processed");
            Ok::<String, DuradxError>(format!("reimbursed_{id}"))
        }
    }).await
}
```

### Webhook Handler

```rust
use axum::{extract::{Path, Query, State}, Json, routing::post, http::StatusCode};
use duradx::client::{Client, ClientConfig};
use serde::Deserialize;
use std::sync::Arc;

#[derive(Clone)]
struct AppState {
    client: Arc<Client>,
}

#[derive(Deserialize)]
struct ApprovalDecision {
    approved: bool,
    reviewer: String,
    comment: Option<String>,
}

#[derive(Deserialize)]
struct ApprovalQuery {
    /// The approval level: "manager" or "vp"
    level: String,
}

async fn expense_approval_handler(
    State(state): State<AppState>,
    Path(workflow_id): Path<String>,
    Query(query): Query<ApprovalQuery>,
    Json(decision): Json<ApprovalDecision>,
) -> StatusCode {
    let topic = format!("approval_{}", query.level);

    match state.client.send(&workflow_id, &decision, &topic).await {
        Ok(()) => {
            tracing::info!(
                workflow_id = %workflow_id,
                level = %query.level,
                approved = decision.approved,
                "expense approval delivered"
            );
            StatusCode::NO_CONTENT
        }
        Err(e) => {
            tracing::error!(error = %e, "failed to deliver expense approval");
            StatusCode::INTERNAL_SERVER_ERROR
        }
    }
}

// Register the route:
// .route("/expenses/:workflow_id/approve", post(expense_approval_handler))
//
// Usage:
// POST /expenses/wf-abc-123/approve?level=manager
// { "approved": true, "reviewer": "alice@co.com" }
```

### Registration

```rust
use duradx::context::DuradxContext;

async fn setup(ctx: &DuradxContext) {
    ctx.register_workflow("expense_approval", expense_approval, 3, None);
}
```

### Testing

```rust
#[cfg(test)]
mod tests {
    use super::*;
    use duradx::prelude::*;
    use duradx::context::DuradxContext;
    use std::time::Duration;

    #[tokio::test]
    async fn test_expense_approved_by_manager() {
        let config = Config::new("test-app", "sqlite::memory:");
        let ctx = DuradxContext::create(config).await.unwrap();
        ctx.register_workflow("expense_approval", expense_approval, 3, None);
        ctx.launch().await.unwrap();

        let report = ExpenseReport {
            id: "EXP-001".into(),
            amount_cents: 5000,
            submitter: "bob@co.com".into(),
            department: "engineering".into(),
        };

        let handle = ctx
            .invoke_workflow("expense_approval", report)
            .await
            .unwrap();

        // Simulate manager approval after a short delay
        let wf_id = handle.get_workflow_id().to_string();
        let client = ctx.client();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(100)).await;
            let decision = ApprovalDecision {
                approved: true,
                reviewer: "alice@co.com".into(),
                comment: Some("Approved".into()),
            };
            client.send(&wf_id, decision, "approval_manager").await.unwrap();
        });

        let result: String = handle.get_result().await.unwrap();
        assert!(result.starts_with("reimbursed_"));

        ctx.shutdown_with_timeout(Duration::from_secs(5)).await;
    }

    #[tokio::test]
    async fn test_expense_escalated_to_vp() {
        // Use very short timeouts for testing
        // In production, pass timeouts via the input or config
        // ...
    }

    #[tokio::test]
    async fn test_expense_auto_rejected_on_timeout() {
        // With short timeouts, verify the workflow returns auto_rejected
        // ...
    }
}
```

---

## Anti-Patterns

### Do Not Poll in a Loop

```rust
// BAD: busy-waiting wastes resources and is not durable
loop {
    let status = check_approval_status().await;
    if status == "approved" { break; }
    tokio::time::sleep(Duration::from_secs(5)).await;
}

// GOOD: recv is durable and efficient
let decision: Option<Decision> = ctx
    .recv("approval", Duration::from_secs(86400))
    .await?;
```

`recv` and `get_event` use internal polling with checkpointing. If the process
restarts, they resume with the correct remaining timeout. A manual loop loses
its place on restart and has no checkpoint.

### Do Not Store Decisions Outside the Workflow

```rust
// BAD: external database is not coordinated with the workflow checkpoint
let approved = sqlx::query_scalar("SELECT approved FROM approvals WHERE id = $1")
    .bind(&report_id)
    .fetch_one(&pool)
    .await?;

// GOOD: recv delivers the decision directly into the workflow's durable state
let decision: Option<Decision> = ctx
    .recv("approval", Duration::from_secs(86400))
    .await?;
```

When the decision is inside the workflow (via `recv` or `get_event`), it is
checkpointed atomically with the workflow step. If you store decisions in a
separate database, you risk the workflow and the decision store getting out of
sync after a crash.

### Do Not Skip Timeouts

```rust
// BAD: waits forever — if the approver forgets, the workflow hangs permanently
let decision: Option<Decision> = ctx
    .recv("approval", Duration::from_secs(u64::MAX))
    .await?;

// GOOD: always set a reasonable timeout and handle the None case
let decision: Option<Decision> = ctx
    .recv("approval", Duration::from_secs(7 * 24 * 3600))
    .await?;

match decision {
    Some(d) => { /* handle */ }
    None => { /* escalate, auto-reject, or notify */ }
}
```

Humans forget. Network requests get lost. Always set a timeout and handle the
expiration path -- whether that means escalating, auto-rejecting, or sending a
reminder and retrying.

---

## Related

- [Communication](../communication.md) -- full API reference for `send`, `recv`, `set_event`, `get_event`, `sleep`
- [Declarative Workflows](../declarative-workflows.md) -- YAML approval step reference
- [Patterns & Recipes](../patterns.md) -- additional workflow patterns including saga and fan-out
- [Admin API](../admin-api.md) -- `/notify` and `/send` endpoint reference
- [Workflow Patterns](02-workflow-patterns.md) -- previous guide in this series
- [Error Handling](04-error-handling.md) -- next guide in this series
