# Communication

Reference for inter-workflow messaging, events, and durable sleep in `duradx-rust`.

## Overview

duradx provides four communication primitives for coordinating between workflows, plus a durable sleep mechanism. All operations are checkpointed to the database so they survive process restarts.

| Primitive | Direction | Description |
|-----------|-----------|-------------|
| `send` / `recv` | Workflow-to-workflow | One-to-one message passing with topic filtering. |
| `set_event` / `get_event` | Workflow-to-anyone | Key-value events readable by any workflow or external client. |
| `sleep` | Self | Durable sleep that resumes correctly after recovery. |

All five methods are available on `WorkflowContext` and must be called from within a workflow function. They cannot be called from inside a step.

## send

Send a serialized message to another workflow:

```rust
wf_ctx.send("destination-workflow-id", message, "my-topic").await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `destination_id` | `&str` | Workflow ID of the recipient. The destination workflow must exist. |
| `message` | `M: Serialize + Send` | The message payload. Serialized to JSON internally. |
| `topic` | `&str` | Topic string for filtering. Use `""` for the default (null) topic. |

Behavior:

1. Increments the step counter and checks for a recorded checkpoint.
2. If already sent (replay), returns `Ok(())` without re-sending.
3. Otherwise, atomically inserts the notification and records the operation checkpoint in a single database transaction.
4. Returns `DuradxError::NonExistentWorkflow` if the destination workflow does not exist.
5. Returns `DuradxError::StepExecution` if called from inside a step.

Messages are stored in the `duradx.notifications` table and consumed by `recv` on the destination side.

## recv

Receive a message sent to the current workflow:

```rust
let message: Option<MyMessage> = wf_ctx.recv("my-topic", Duration::from_secs(30)).await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `topic` | `&str` | Topic to listen on. Use `""` for the default (null) topic. |
| `timeout` | `Duration` | Maximum time to wait for a message. |

Returns `Option<M>`:

- `Some(message)` if a message arrives before the timeout.
- `None` if the timeout expires without receiving a message.

Behavior:

1. Increments the step counter and checks for a recorded checkpoint.
2. If already received (replay), returns the cached result.
3. Otherwise, attempts to consume a notification from the database.
4. If no notification is available, polls periodically until the timeout expires.
5. The consumed notification is deleted from the database atomically with the checkpoint write.
6. Returns `DuradxError::StepExecution` if called from inside a step.

### Ordering

Messages on the same topic are consumed in insertion order (FIFO). Messages on different topics are independent.

### Durability

On recovery, if `recv` was already completed in a previous execution, the cached result is returned. If `recv` was in-progress when the process crashed, it resumes waiting with the remaining timeout duration.

## set_event

Publish a key-value event from the current workflow:

```rust
wf_ctx.set_event("order_status", "confirmed").await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `key` | `&str` | Event key. Must be unique per workflow -- setting the same key twice overwrites the previous value. |
| `value` | `V: Serialize + Send` | Event value. Serialized to JSON internally. |

Behavior:

1. Increments the step counter and checks for a recorded checkpoint.
2. If already set (replay), returns `Ok(())`.
3. Otherwise, atomically upserts the event and records the checkpoint.
4. Returns `DuradxError::StepExecution` if called from inside a step.

Events are stored in the `duradx.workflow_events` table and can be read by any workflow (via `get_event`) or by the external `Client`.

## get_event

Read an event set by another workflow:

```rust
let status: Option<String> = wf_ctx.get_event(
    "target-workflow-id",
    "order_status",
    Duration::from_secs(60),
).await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `workflow_id` | `&str` | ID of the workflow that set the event. |
| `key` | `&str` | Event key to read. |
| `timeout` | `Duration` | Maximum time to wait for the event to appear. |

Returns `Option<V>`:

- `Some(value)` if the event exists or appears before the timeout.
- `None` if the timeout expires without the event being set.

Behavior:

1. Increments the step counter and checks for a recorded checkpoint.
2. If already retrieved (replay), returns the cached result.
3. Otherwise, queries the database for the event.
4. If not found, polls periodically until the timeout expires.
5. The result is checkpointed so it is stable across replays.
6. Returns `DuradxError::StepExecution` if called from inside a step.

### Polling

Both `recv` and `get_event` use an internal polling loop when waiting for data. The poll interval is not currently user-configurable and defaults to a short internal period.

## sleep

Durably sleep for a specified duration:

```rust
wf_ctx.sleep(Duration::from_secs(300)).await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `duration` | `Duration` | How long to sleep. |

Behavior:

1. Computes the absolute wake-up time (`now + duration`).
2. Records the wake-up time in the database as a checkpoint.
3. Sleeps using `tokio::time::sleep` for the remaining duration.
4. On recovery, reads the stored wake-up time and sleeps only for the remaining time (which may be zero if the deadline has already passed).

This means a 5-minute durable sleep that crashes after 3 minutes will sleep for only 2 more minutes after recovery, not restart the full 5 minutes.

### Cancellation

Sleep respects the workflow's `CancellationToken`. If the workflow is cancelled while sleeping, the sleep returns early with `DuradxError::Cancelled`.

## Database Tables

| Table | Used By | Description |
|-------|---------|-------------|
| `duradx.notifications` | `send` / `recv` | Message queue. Rows are inserted by `send` and consumed (deleted) by `recv`. |
| `duradx.workflow_events` | `set_event` / `get_event` | Key-value store keyed by `(workflow_id, key)`. |
| `duradx.operation_outputs` | All | Checkpoint table for all durable operations including communication. |

## Patterns

### Request-Response Between Workflows

```rust
// Workflow A: send a request and wait for the response event
wf_ctx.send("workflow-b-id", request, "process").await?;
let response: Option<Response> = wf_ctx.get_event(
    "workflow-b-id",
    "result",
    Duration::from_secs(60),
).await?;

// Workflow B: receive the request, process it, publish the result
let request: Option<Request> = wf_ctx.recv("process", Duration::from_secs(60)).await?;
if let Some(req) = request {
    let result = process(req).await;
    wf_ctx.set_event("result", result).await?;
}
```

### Approval Gate

```rust
// Workflow: wait for human approval
wf_ctx.set_event("status", "awaiting_approval").await?;
let approved: Option<bool> = wf_ctx.recv(
    "approval",
    Duration::from_secs(86400), // 24 hours
).await?;
match approved {
    Some(true) => proceed().await,
    _ => cancel_order().await,
}

// External process: send the approval
client.send("workflow-id", true, "approval").await?;
```

### Periodic Polling with Durable Sleep

```rust
loop {
    let done = wf_ctx.run_as_step("check", &cfg, || async {
        check_external_condition().await
    }).await?;
    if done {
        break;
    }
    wf_ctx.sleep(Duration::from_secs(60)).await?;
}
```

The sleep is durable -- if the process restarts during the 60-second wait, it resumes with only the remaining time.

## Restrictions

- All communication methods must be called from within a workflow, not from inside a step.
- `send` requires the destination workflow to already exist in the database.
- `set_event` keys are scoped to the calling workflow. Two different workflows can use the same key independently.
- `recv` consumes the message -- once received, the notification is deleted. There is no peek or re-read.

## Related

- [Workflows](workflows.md) -- workflow registration and WorkflowContext
- [Steps](steps.md) -- step execution (cannot nest communication inside steps)
- [Client](client.md) -- external client can also call `send` and `get_event`
- [Streams](streams.md) -- for ordered, multi-value data flow between workflows
- [Error Handling](error-handling.md) -- NonExistentWorkflow, StepExecution errors