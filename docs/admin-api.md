# Admin API

Reference for the HTTP admin API in `duradx-rust`. The admin API provides HTTP endpoints for monitoring and managing workflows at runtime.

## Overview

When the duradx runtime launches, it starts an HTTP admin server alongside the main application. The admin API exposes endpoints for:

- Querying workflow status and history.
- Listing workflow steps.
- Cancelling, resuming, and forking workflows.
- Listing registered workflows and queues.
- Health checks.

The admin API is intended for internal tooling, dashboards, and operational use. It is not designed to be exposed to end users.

## Configuration

The admin server listens on a configurable port:

| Setting | Default | Description |
|---------|---------|-------------|
| `admin_port` | `3001` | TCP port for the admin HTTP server. |

See [Configuration](configuration.md) for how to set this value.

## Endpoints

### Health Check

```
GET /
```

Returns `200 OK` when the runtime is running. Use this for liveness probes.

### List Workflows

```
POST /workflows
```

Request body (JSON):

| Field | Type | Description |
|-------|------|-------------|
| `workflow_name` | string | Filter by workflow name. |
| `status` | string | Filter by status (PENDING, ENQUEUED, SUCCESS, ERROR, CANCELLED, MAX_RECOVERY_ATTEMPTS_EXCEEDED). |
| `authenticated_user` | string | Filter by authenticated user. |
| `application_version` | string | Filter by application version. |
| `start_time` | i64 | Filter workflows created after this time (epoch ms). |
| `end_time` | i64 | Filter workflows created before this time (epoch ms). |
| `queue_name` | string | Filter by queue name. |
| `workflow_uuids` | string[] | Filter by specific workflow IDs. |
| `workflow_id_prefix` | string | Filter by workflow ID prefix. |
| `limit` | i64 | Maximum number of results. Default: 100. |
| `offset` | i64 | Pagination offset. |
| `sort_desc` | bool | Sort by creation time descending. |
| `load_input` | bool | Include workflow input in response. |
| `load_output` | bool | Include workflow output in response. |

Response: JSON array of `WorkflowResponse` objects.

Example:

```
curl -X POST http://localhost:3001/workflows \
  -H 'Content-Type: application/json' \
  -d '{"status": "SUCCESS", "limit": 10}'
```

### Get Workflow

```
GET /workflows/:workflow_id
```

Returns the full `WorkflowStatus` for a single workflow.

Response: JSON `WorkflowStatus` object.

Example:

```
curl http://localhost:3001/workflows/abc-123
```

### Get Workflow Steps

```
GET /workflows/:workflow_id/steps
```

Returns the step execution history for a workflow.

Response: JSON array of `StepInfo` objects.

Example:

```
curl http://localhost:3001/workflows/abc-123/steps
```

### Cancel Workflow

```
POST /workflows/:workflow_id/cancel
```

Cancels a running or enqueued workflow. Sets the status to `CANCELLED` and signals the cancellation token if the workflow is running on the local executor.

Response: `200 OK` on success.

Example:

```
curl -X POST http://localhost:3001/workflows/abc-123/cancel
```

### Resume Workflow

```
POST /workflows/:workflow_id/resume
```

Resumes a `CANCELLED` or `MAX_RECOVERY_ATTEMPTS_EXCEEDED` workflow by re-enqueuing it on the internal queue.

Response: JSON object with the workflow ID and a polling handle reference.

Example:

```
curl -X POST http://localhost:3001/workflows/abc-123/resume
```

### Enqueue Workflow

```
POST /enqueue
```

Enqueue a workflow for deferred execution on a named queue. The workflow is persisted with `ENQUEUED` status and will be picked up by the next running executor that listens to the specified queue.

Request body (JSON):

| Field | Type | Required | Default | Description |
|-------|------|----------|---------|-------------|
| `queue_name` | string | Yes | — | Queue name the workflow will be submitted to. Must match a registered queue on at least one running executor. |
| `workflow_name` | string | Yes | — | Registered workflow function name. |
| `input` | JSON value | No | `null` | Arbitrary JSON input passed to the workflow function. Base64-encoded internally. |
| `workflow_id` | string | No | UUID v4 | Deterministic workflow ID. If omitted, a random UUID is generated. |
| `deduplication_id` | string | No | `null` | Prevent duplicate enqueues. Mutually exclusive with `queue_partition_key`. |
| `priority` | integer | No | `0` | Priority ordering. Lower values = higher priority. |
| `timeout_secs` | integer | No | `null` | Workflow-level deadline in seconds from now. |
| `queue_partition_key` | string | No | `null` | Partition key for partitioned queues. Mutually exclusive with `deduplication_id`. |
| `application_version` | string | No | `null` | Application version tag for the workflow record. |

Response: JSON object with the workflow ID, status, and queue name.

```
{
  "workflow_id": "abc-123",
  "status": "ENQUEUED",
  "queue_name": "my_queue"
}
```

Example:

```
curl -X POST http://localhost:3001/enqueue \
  -H 'Content-Type: application/json' \
  -d '{
    "queue_name": "agent_queue",
    "workflow_name": "agent_pipeline",
    "input": {"agent_id": "abc-123", "user_id": "user-456"},
    "timeout_secs": 300
  }'
```

Error conditions:

| Status | Condition |
|--------|-----------|
| 400 | `queue_name` or `workflow_name` is empty. |
| 400 | Both `queue_partition_key` and `deduplication_id` provided. |
| 500 | Database insert failure. |

### Fork Workflow

```
POST /workflows/:workflow_id/fork
```

Request body (JSON):

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `start_step` | i32 | No | Step index to fork from (default: 0). Steps before this index are copied from the original. |
| `application_version` | string | No | Override the application version for the forked workflow. |
| `new_workflow_id` | string | No | Explicit ID for the forked workflow. Auto-generated if omitted. |

Response: JSON object with the new workflow ID.

Example:

```
curl -X POST http://localhost:3001/workflows/abc-123/fork \
  -H 'Content-Type: application/json' \
  -d '{"start_step": 3}'
```

### List Queued Workflows

```
POST /queues
```

List workflows currently on queues. Defaults to `ENQUEUED` and `PENDING` status if no status filter is provided.

Request body: Same as [List Workflows](#list-workflows).

Response: JSON array of `WorkflowStatus` objects restricted to queued workflows only.

Example:

```
curl -X POST http://localhost:3001/queues \
  -H 'Content-Type: application/json' \
  -d '{}'
```

### Deactivate Executor

```
GET /deactivate
```

Deactivates the current executor by signalling the cancellation token. Running workflows drain naturally, but no new work is accepted.

Response: `200 OK` with body `deactivated`.

### Run Inline Declarative Workflow

```
POST /workflow/run
```

Enqueue a declarative workflow definition for immediate execution. The definition is passed inline (no file required) and executed by the pre-registered inline runner.

Request body (JSON):

| Field | Type | Required | Default | Description |
|-------|------|----------|---------|-------------|
| `definition` | object | Yes | -- | Complete declarative workflow definition (same schema as YAML/JSON workflow files). |
| `input` | JSON value | No | `null` | Input data passed into the workflow's expression context as `${input.*}`. |
| `workflow_id` | string | No | UUID v4 | Deterministic workflow ID. |
| `queue_name` | string | No | `example-agents` | Queue to submit the workflow to. |
| `runner_name` | string | No | `example_agent_pipeline` | Name of the registered inline runner workflow. |

Response:

```json
{
  "workflow_id": "abc-123",
  "status": "ENQUEUED",
  "queue_name": "example-agents"
}
```

Example:

```
curl -X POST http://localhost:3001/workflow/run \
  -H 'Content-Type: application/json' \
  -d '{
    "definition": {
      "name": "greeting",
      "steps": [
        {"name": "greet", "type": "log", "config": {"message": "Hello, ${input.name}!", "level": "info"}}
      ]
    },
    "input": {"name": "World"}
  }'
```

### Get Workflow State

```
GET /workflows/:workflow_id/state
```

Returns structured workflow state with progress information. Useful for dashboards and progress tracking.

Response: JSON `WorkflowStateResponse` object.

```json
{
  "workflow_id": "abc-123",
  "name": "process_order",
  "workflow_type": "sequential",
  "status": "PENDING",
  "progress": {
    "total_steps": 10,
    "completed": 4,
    "running": 1,
    "pending": 5,
    "failed": 0,
    "percentage": 40.0
  },
  "started_at": 1710000000000,
  "elapsed_ms": 1234
}
```

Example:

```
curl http://localhost:3001/workflows/abc-123/state
```

### Get Workflow Events

```
GET /workflows/:workflow_id/events
```

Returns the event log for a workflow. Events capture lifecycle transitions and step-level activity.

Query parameters:

| Parameter | Type | Default | Description |
|-----------|------|---------|-------------|
| `limit` | i64 | all | Maximum number of events to return. |
| `offset` | i64 | 0 | Pagination offset. |

Response: JSON array of `WorkflowEvent` objects.

```json
[
  {
    "id": 1,
    "workflow_uuid": "abc-123",
    "event_type": "step_completed",
    "node_id": "validate_order",
    "payload": null,
    "created_at": 1710000000100
  }
]
```

Example:

```
curl "http://localhost:3001/workflows/abc-123/events?limit=50&offset=0"
```

### Read Step Output Stream

```
GET /workflows/:workflow_id/streams/:key
```

Read entries from a step output stream. Used to read streamed output from individual workflow steps (e.g. LLM token streams).

Query parameters:

| Parameter | Type | Default | Description |
|-----------|------|---------|-------------|
| `offset` | i32 | 0 | Sequence offset to start reading from. |
| `limit` | i32 | all | Maximum number of entries to return. |

Response: JSON array of stream entries.

Example:

```
curl "http://localhost:3001/workflows/abc-123/streams/abc-123:generate:output?offset=0&limit=100"
```

### List Workers

```
GET /workers
```

Returns all registered workers with health and load information.

Response: JSON array of `WorkerInfo` objects.

```json
[
  {
    "worker_id": "worker-1",
    "worker_type": "executor",
    "capabilities": "general",
    "last_heartbeat": 1710000000000,
    "status": "active",
    "current_load": 3,
    "max_concurrency": 10
  }
]
```

Example:

```
curl http://localhost:3001/workers
```

### Poll Inline Run Status

```
GET /workflow/run/:id
```

Poll the status of a workflow started via `POST /workflow/run`. Returns the workflow status along with step-level details.

Response:

```json
{
  "workflow_id": "abc-123",
  "status": "SUCCESS",
  "output": "...",
  "error": null,
  "steps": [
    {
      "step_name": "greet",
      "status": "completed",
      "output": "...",
      "error": null
    }
  ]
}
```

Example:

```
curl http://localhost:3001/workflow/run/abc-123
```

## Response Format

All endpoints return JSON. Error responses use the following structure:

```
{
  "error": "description of the error"
}
```

HTTP status codes:

| Code | Meaning |
|------|---------|
| 200 | Success. |
| 400 | Bad request (invalid parameters). |
| 404 | Workflow not found. |
| 409 | Conflict (e.g. workflow not in a resumable state). |
| 500 | Internal server error. |

## WorkflowResponse

The JSON representation of a workflow. Field names use PascalCase to match the DuraDX Console expectation:

```json
{
  "WorkflowUUID": "abc-123",
  "Status": "SUCCESS",
  "WorkflowName": "process_order",
  "AuthenticatedUser": null,
  "AssumedRole": null,
  "AuthenticatedRoles": null,
  "Input": "\"order-42\"",
  "Output": "\"order confirmed\"",
  "Error": null,
  "ExecutorID": "exec-uuid",
  "ApplicationVersion": "abc123def",
  "ApplicationID": "my-app",
  "Attempts": 0,
  "QueueName": "orders",
  "DeduplicationID": null,
  "Priority": 0,
  "QueuePartitionKey": null,
  "CreatedAt": 1710000000000,
  "UpdatedAt": 1710000001000,
  "StartedAt": 1710000000000,
  "WorkflowDeadlineEpochMS": null
}
```

## StepResponse

```json
{
  "function_id": 1,
  "function_name": "validate_order",
  "output": "true",
  "error": null,
  "child_workflow_id": null,
  "started_at_epoch_ms": 1710000000100,
  "completed_at_epoch_ms": 1710000000200,
  "step_id_text": null
}
```

The `step_id_text` field contains the path-based step ID for DAG/dynamic workflows (e.g. `"dag/node_a/step_1"`). It is `null` for sequential workflows that use integer step counters.

## Security

The admin API does not include authentication or authorization by default. In production deployments:

- Bind the admin port to localhost or an internal network interface.
- Use a reverse proxy or firewall to restrict access.
- Do not expose the admin port to the public internet.

### Bearer Token Authentication

The admin API supports optional bearer token authentication via the `ApiAuth` configuration. When enabled, all requests must include an `Authorization: Bearer <token>` header.

Configure in `DuradxConfig`:

```rust
use duradx::security::ApiAuth;

let config = DuradxConfig {
    api_auth: ApiAuth::BearerToken("my-secret-token".into()),
    ..Default::default()
};
```

When `ApiAuth::BearerToken` is set, requests without a valid bearer token receive a `401 Unauthorized` response. The default is `ApiAuth::None` (no authentication).

## Patterns

### Operational Dashboard

Poll the list workflows endpoint to build a real-time dashboard:

```
# Recent failures in the last hour
curl -X POST http://localhost:3001/workflows \
  -H 'Content-Type: application/json' \
  -d '{"status": "ERROR", "start_time": 1710000000000, "limit": 50}'

# Currently running workflows
curl -X POST http://localhost:3001/workflows \
  -H 'Content-Type: application/json' \
  -d '{"status": "PENDING", "limit": 100}'

# Dead-lettered workflows
curl -X POST http://localhost:3001/workflows \
  -H 'Content-Type: application/json' \
  -d '{"status": "MAX_RECOVERY_ATTEMPTS_EXCEEDED", "limit": 50}'
```

### Automated Recovery Script

```
# Find failed workflows and fork them from the last successful step
for wf_id in $(curl -s -X POST http://localhost:3001/workflows \
  -H 'Content-Type: application/json' \
  -d '{"status": "ERROR", "workflow_name": "batch_import"}' | jq -r '.[].WorkflowUUID'); do
  last_step=$(curl -s "http://localhost:3001/workflows/$wf_id/steps" | jq '[.[] | select(.output != null)] | max_by(.function_id) | .function_id')
  curl -X POST "http://localhost:3001/workflows/$wf_id/fork" \
    -H 'Content-Type: application/json' \
    -d "{\"start_step\": $((last_step + 1))}"
done
```

### External Service Enqueue

Submit work from any HTTP client without needing the Rust `Client` dependency:

```
# Enqueue from a microservice
curl -X POST http://localhost:3001/enqueue \
  -H 'Content-Type: application/json' \
  -d '{"queue_name": "tasks", "workflow_name": "process_job", "input": {"job_id": 42}}'

# Poll for completion
curl http://localhost:3001/workflows/<workflow_id>
```

### Health Check Integration

```
# Kubernetes liveness probe
livenessProbe:
  httpGet:
    path: /
    port: 3001
  initialDelaySeconds: 10
  periodSeconds: 30
```

## Restrictions

- The admin API is HTTP-only (no TLS). Use a reverse proxy for HTTPS termination.
- There is no built-in rate limiting on admin endpoints. Protect with infrastructure-level controls.
- The admin API starts automatically with `launch()`. There is no way to disable it without modifying the configuration.
- Long-polling or WebSocket endpoints are not available. Use periodic polling for status updates.

## Related

- [Client](client.md) -- programmatic Rust client for the same operations (direct database, no HTTP)
- [CLI](cli.md) -- command-line tool that performs similar operations
- [Workflows](workflows.md) -- WorkflowStatus and StepInfo field definitions
- [Recovery](recovery.md) -- cancel, resume, and fork semantics
- [Configuration](configuration.md) -- admin port and runtime settings