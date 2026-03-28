# Client

Reference for the external DuraDX client in `duradx-rust`. The `Client` provides a standalone connection to the duradx system database for enqueuing, monitoring, and controlling workflows without running the full DuraDX runtime.

## Overview

The `Client` is designed for external processes that need to interact with duradx workflows:

- Enqueue workflows onto named queues.
- Send messages and read events from running workflows.
- Query workflow status and step history.
- Cancel, resume, and fork workflows.
- Read workflow streams.

The client connects directly to the database and does not require a running duradx executor.

## Creating a Client

```rust
use duradx::client::{Client, ClientConfig};

let config = ClientConfig::new("postgres://user:pass@localhost:5432/mydb");
let client = Client::new(config).await?;
```

### ClientConfig

| Method | Description |
|--------|-------------|
| `new(database_url)` | Create a config with the given database connection string. Uses the default schema `duradx`. |
| `with_schema(schema)` | Override the database schema name. Default: `"duradx"`. |

```rust
let config = ClientConfig::new("postgres://localhost:5432/mydb")
    .with_schema("custom_schema");
```

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `database_url` | `String` | -- | Database connection string (any supported backend URL scheme). Required. |
| `system_db_pool` | `Option<PgPool>` | `None` | Optionally provide an existing connection pool instead of creating a new one. |
| `database_schema` | `String` | `"duradx"` | Schema where duradx system tables reside. |

## Enqueue

Enqueue a workflow onto a named queue:

```rust
let handle = client.enqueue(
    "email-queue",
    "send_email",
    &serde_json::to_string(&email_payload)?,
    &[
        with_enqueue_priority(1),
        with_enqueue_deduplication_id("email-user-42".to_string()),
    ],
).await?;

let workflow_id = handle.get_workflow_id();
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `queue_name` | `&str` | Name of the target queue. Must be registered by the duradx executor that will process it. |
| `workflow_name` | `&str` | Name of the registered workflow to execute. |
| `input` | `&str` | JSON-encoded workflow input. |
| `options` | `&[EnqueueOption]` | Optional configuration for this enqueue. |

Returns a `PollingWorkflowHandle` that can be used to await the result or check status.

### EnqueueOption Functions

| Function | Description |
|----------|-------------|
| `with_enqueue_workflow_id(id)` | Use a specific workflow ID instead of auto-generating one. |
| `with_enqueue_application_version(v)` | Set the application version for this workflow. |
| `with_enqueue_deduplication_id(id)` | Deduplication ID within the queue. Rejects if a workflow with this dedup ID already exists. |
| `with_enqueue_priority(p)` | Queue priority (lower = higher priority). Default: 0. |
| `with_enqueue_timeout(d)` | Workflow timeout duration. |
| `with_enqueue_queue_partition_key(key)` | Partition key for partitioned queues. |

## Send

Send a message to a workflow:

```rust
client.send("target-workflow-id", &serde_json::to_value("approve")?, "approval-topic").await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `destination_id` | `&str` | Workflow ID of the recipient. |
| `message` | `&serde_json::Value` | Message payload. |
| `topic` | `&str` | Topic string for filtering. Use `""` for the default topic. |

## Get Event

Read an event set by a workflow:

```rust
let value: Option<serde_json::Value> = client.get_event(
    "workflow-id",
    "order_status",
    Duration::from_secs(30),
).await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `workflow_id` | `&str` | ID of the workflow that set the event. |
| `key` | `&str` | Event key. |
| `timeout` | `Duration` | Maximum time to wait for the event. |

Returns `Option<serde_json::Value>` -- `Some` if the event exists or appears within the timeout, `None` otherwise.

## Retrieve Workflow

Get the status of a single workflow:

```rust
let status: WorkflowStatus = client.retrieve_workflow("workflow-id").await?;
println!("Status: {}", status.status);
println!("Output: {:?}", status.output);
```

## List Workflows

Query workflows with filters:

```rust
use duradx::client::*;

let workflows = client.list_workflows(&[
    with_list_workflow_name("send_email".to_string()),
    with_list_status("SUCCESS".to_string()),
    with_list_limit(50),
    with_list_sort_desc(true),
]).await?;

for wf in &workflows {
    println!("{}: {} -> {}", wf.id, wf.name, wf.status);
}
```

### ListWorkflowsOption Functions

| Function | Description |
|----------|-------------|
| `with_list_workflow_name(name)` | Filter by workflow name. |
| `with_list_status(status)` | Filter by status string (PENDING, SUCCESS, ERROR, etc.). |
| `with_list_limit(n)` | Maximum number of results. |
| `with_list_offset(n)` | Offset for pagination. |
| `with_list_sort_desc(bool)` | Sort by creation time descending. |
| `with_list_load_input(bool)` | Include workflow inputs in results. |
| `with_list_load_output(bool)` | Include workflow outputs in results. |
| `with_list_workflow_ids(ids)` | Filter by specific workflow IDs. |
| `with_list_start_time(t)` | Filter workflows created after this time (epoch ms). |
| `with_list_end_time(t)` | Filter workflows created before this time (epoch ms). |
| `with_list_app_version(v)` | Filter by application version. |
| `with_list_user(user)` | Filter by authenticated user. |
| `with_list_queue_name(name)` | Filter by queue name. |
| `with_list_queues_only(bool)` | Only return workflows that are on a queue. |
| `with_list_executor_ids(ids)` | Filter by executor IDs. |
| `with_list_forked_from(id)` | Filter by the workflow ID they were forked from. |
| `with_list_parent_workflow_id(id)` | Filter by parent workflow ID. |
| `with_list_deduplication_id(id)` | Filter by deduplication ID. |
| `with_list_workflow_id_prefix(prefix)` | Filter by workflow ID prefix. |

## Cancel Workflow

```rust
client.cancel_workflow("workflow-id").await?;
```

Sets the workflow status to `CANCELLED`. If the workflow is currently running, its cancellation token is signalled on the executor side.

## Resume Workflow

```rust
let handle = client.resume_workflow("workflow-id").await?;
```

Resumes a `CANCELLED` or `MAX_RECOVERY_ATTEMPTS_EXCEEDED` workflow. Returns a `PollingWorkflowHandle`.

## Fork Workflow

```rust
let handle = client.fork_workflow(
    "original-workflow-id",
    3,                              // start from step 3
    None,                           // auto-generate new workflow ID
    None,                           // use original application version
).await?;
```

Creates a copy of a workflow, replaying steps 1-2 from cache and re-executing from step 3 onward. Returns a `PollingWorkflowHandle`.

## Get Workflow Steps

```rust
let steps: Vec<StepInfo> = client.get_workflow_steps("workflow-id").await?;
for step in &steps {
    println!("Step {}: {} output={:?}", step.function_id, step.function_name, step.output);
}
```

## Read Stream

Read values from a workflow's stream:

```rust
// Snapshot read -- all values written so far
let values: Vec<StreamValue<String>> = client.read_stream("workflow-id").await?;

// Live tail -- receive values as they are written
let mut receiver = client.read_stream_async::<String>("workflow-id");
while let Some(value) = receiver.recv().await {
    println!("seq={} value={}", value.sequence, value.value);
}
```

See the [Streams](streams.md) reference for details on stream semantics.

## Shutdown

```rust
client.shutdown().await;
```

Closes the database connection pool. Call this when the client is no longer needed.

## System Database Access

For advanced use cases, access the underlying `SystemDatabase`:

```rust
let system_db = client.system_db();
```

This is primarily for internal use or custom queries against the duradx system tables.

## Patterns

### Monitor and React

```rust
let client = Client::new(config).await?;

// Watch for failed workflows and alert
loop {
    let failed = client.list_workflows(&[
        with_list_status("ERROR".to_string()),
        with_list_limit(100),
        with_list_start_time(one_hour_ago()),
    ]).await?;

    for wf in &failed {
        send_alert(&wf.id, &wf.name, &wf.error).await;
    }

    tokio::time::sleep(Duration::from_secs(60)).await;
}
```

### External Trigger

```rust
// Web server handler that enqueues work
async fn handle_order(order: Order, client: &Client) -> Result<String> {
    let handle = client.enqueue(
        "orders",
        "process_order",
        &serde_json::to_string(&order)?,
        &[with_enqueue_deduplication_id(format!("order-{}", order.id))],
    ).await?;
    Ok(handle.get_workflow_id().to_string())
}
```

### Batch Fork for Retry

```rust
let errors = client.list_workflows(&[
    with_list_status("ERROR".to_string()),
    with_list_workflow_name("batch_import".to_string()),
]).await?;

for wf in &errors {
    let steps = client.get_workflow_steps(&wf.id).await?;
    let last_ok = steps.iter()
        .filter(|s| s.output.is_some())
        .map(|s| s.function_id)
        .max()
        .unwrap_or(0);

    client.fork_workflow(&wf.id, last_ok + 1, None, None).await?;
}
```

## Restrictions

- The client requires direct database access. It does not use HTTP or any other protocol.
- Enqueued workflows will only execute if a duradx executor is running with the target queue registered.
- The client does not register or execute workflows -- it only enqueues, monitors, and controls them.
- `send` requires the destination workflow to already exist in the database.
- `get_event` polls the database; there is no push notification mechanism.

## Related

- [Workflows](workflows.md) -- workflow status types and handles
- [Queues](queues.md) -- queue configuration and enqueue semantics
- [Communication](communication.md) -- send/recv and event semantics
- [Streams](streams.md) -- stream reading
- [Recovery](recovery.md) -- cancel, resume, and fork semantics
- [Admin API](admin-api.md) -- HTTP-based alternative for workflow management