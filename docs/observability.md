# Observability

Reference for workflow event logging, metrics, and tracing in DuraDX.

## Overview

DuraDX provides observability features for monitoring and debugging workflow executions:

- **Workflow Event Log** — append-only log of state transitions for every workflow.
- **Event Query API** — query events for audit trails, debugging, and dashboards.
- **Tracing** — structured logging via the `tracing` crate.

## Workflow Event Log

Every workflow state transition is recorded in the `workflow_events_log` table.

### Recording Events

```rust
use duradx::db::queries::events::RecordEventInput;

ctx.system_db().record_workflow_event(&RecordEventInput {
    workflow_uuid: "wf-123".to_string(),
    event_type: "node_completed".to_string(),
    node_id: Some("generate_backend".to_string()),
    payload: Some(serde_json::json!({"duration_ms": 32000}).to_string()),
}).await?;
```

### Event Types

| Event Type | Description |
|------------|-------------|
| `workflow_started` | Workflow execution began. |
| `workflow_completed` | Workflow finished successfully. |
| `workflow_failed` | Workflow finished with an error. |
| `workflow_cancelled` | Workflow was cancelled. |
| `step_started` | A step began execution. |
| `step_completed` | A step finished successfully. |
| `step_failed` | A step finished with an error. |
| `node_started` | A DAG node began execution. |
| `node_completed` | A DAG node finished. |
| `node_failed` | A DAG node failed. |

### Querying Events

```rust
use duradx::db::queries::events::ListEventsInput;

let events = ctx.system_db().list_workflow_events(&ListEventsInput {
    workflow_uuid: "wf-123".to_string(),
    limit: Some(100),
    offset: Some(0),
}).await?;

for event in events {
    println!("{}: {} (node: {:?})", event.event_type, event.created_at, event.node_id);
}
```

### Admin API

```
GET /workflows/{id}/events?limit=50&offset=0
```

Response:

```json
[
  {
    "id": 1,
    "workflow_uuid": "wf-123",
    "event_type": "workflow_started",
    "node_id": null,
    "payload": null,
    "created_at": 1710000000000
  },
  {
    "id": 2,
    "workflow_uuid": "wf-123",
    "event_type": "node_completed",
    "node_id": "generate_backend",
    "payload": "{\"duration_ms\":32000}",
    "created_at": 1710000032000
  }
]
```

## Database Table

### workflow_events_log

| Column | Type | Description |
|--------|------|-------------|
| `id` | BIGSERIAL PK | Auto-incrementing event ID. |
| `workflow_uuid` | TEXT | Workflow this event belongs to. |
| `event_type` | TEXT | Type of event (see table above). |
| `node_id` | TEXT | Optional DAG node ID. |
| `payload` | TEXT | Optional JSON payload with event details. |
| `created_at` | BIGINT | Event timestamp (epoch ms). |

Indexed by `(workflow_uuid, created_at)` for efficient querying.

## Tracing

DuraDX uses the `tracing` crate for structured logging throughout the codebase. Key spans include:

- Workflow execution spans with `workflow_id`, `workflow_name`
- Step execution spans with `step_id`, `step_name`
- Queue runner spans with `queue_name`
- Recovery spans with `executor_id`

Configure a tracing subscriber in your application:

```rust
use tracing_subscriber::EnvFilter;

tracing_subscriber::fmt()
    .with_env_filter(EnvFilter::from_default_env())
    .json()
    .init();
```

Set `RUST_LOG=duradx=debug` for detailed workflow execution logs.

## Patterns

### Audit Trail

Record events at key points in your workflow for compliance:

```rust
ctx.system_db().record_workflow_event(&RecordEventInput {
    workflow_uuid: wf_ctx.workflow_id().to_string(),
    event_type: "payment_processed".to_string(),
    node_id: None,
    payload: Some(serde_json::json!({
        "amount": 99.99,
        "currency": "USD",
        "customer_id": "cust-123"
    }).to_string()),
}).await?;
```

### Post-Mortem Debugging

Query all events for a failed workflow to understand what happened:

```bash
curl "http://localhost:3001/workflows/wf-123/events?limit=1000"
```

## Related

- [Admin API](admin-api.md) — event query endpoint
- [DAG Workflows](dag-workflows.md) — DAG node events
- [Architecture](architecture.md) — database schema
