# Recovery

Reference for workflow recovery, cancellation, resumption, and forking in `duradx-rust`.

## Overview

Recovery is the mechanism that ensures every started workflow eventually completes. When a duradx process starts (or restarts after a crash), it scans the database for workflows that were in-progress and re-executes them from their last checkpoint.

Recovery provides four operations:

| Operation | Description |
|-----------|-------------|
| `recover_pending_workflows` | On startup, find and re-execute all interrupted workflows. |
| `cancel_workflow` | Stop a running or pending workflow. |
| `resume_workflow` | Restart a cancelled or dead-lettered workflow. |
| `fork_workflow` | Create a copy of a workflow starting from a specific step. |

## Startup Recovery

### How It Works

When `DuradxContext::launch()` is called, the runtime automatically runs `recover_pending_workflows`. The process:

1. Query the database for all workflows with status `PENDING` that were assigned to the current executor's ID set and application version.
2. For each pending workflow:
   - **Queued workflows** (have a `queue_name`): Clear the queue assignment so the workflow returns to `ENQUEUED` status. The `QueueRunner` will pick it up and re-execute it.
   - **Non-queued workflows**: Look up the workflow function in the registry by name and re-execute it with the same workflow ID. The step checkpoint system ensures completed steps return their cached results -- only the incomplete step (and subsequent steps) actually run.
3. Workflows that have exceeded their max recovery attempts are already marked `MAX_RECOVERY_ATTEMPTS_EXCEEDED` in the database by the upsert logic and do not appear in the pending scan.

### Recovery Attempts

Each time a workflow is recovered, its `recovery_attempts` counter is incremented in the database. The max recovery attempts value is set during workflow registration (`max_retries` parameter).

If `recovery_attempts` exceeds `max_retries`:

- The workflow status is set to `MAX_RECOVERY_ATTEMPTS_EXCEEDED`.
- The workflow is effectively moved to the dead-letter queue (DLQ).
- `DuradxError::DeadLetterQueue` is returned and the recovery skips that workflow.

### Executor ID Assignment

On startup, each duradx process gets a unique `executor_id` (UUID). When a workflow starts executing, it is assigned to the current executor. Recovery scans for workflows assigned to the executor IDs associated with this application.

This means:

- A workflow started by executor A that crashes will be recovered by any executor that starts up and scans for pending workflows.
- The `executor_ids` parameter in recovery allows scanning across multiple historical executor IDs.

### Idempotency

Recovery re-executes the entire workflow function from the beginning. This is safe because:

- Every completed step has its output stored in `duradx.operation_outputs`.
- On replay, steps return the cached output without re-executing the step function.
- The step name is validated against the recorded name to catch non-deterministic workflows.
- The workflow ID is the same, so the database upsert logic prevents duplicate workflow records.

## cancel_workflow

Cancel a running or pending workflow:

```rust
// From DuradxContext
ctx.cancel_workflow("workflow-id").await?;

// From WorkflowContext (inside a workflow)
wf_ctx.cancel_workflow("other-workflow-id").await?;

// From external Client
client.cancel_workflow("workflow-id").await?;
```

Behavior:

1. Sets the workflow status to `CANCELLED` in the database.
2. If the workflow is currently running on the local executor, its `CancellationToken` is signalled.
3. Running steps will complete (cancellation is cooperative -- it takes effect at the next `.await` point that checks the token).
4. Workflows in `ENQUEUED` status are cancelled immediately without being dequeued.
5. Workflows already in a terminal state (SUCCESS, ERROR, CANCELLED) are left unchanged.

### Cancellation Propagation

When a workflow's `CancellationToken` is signalled:

- `sleep()` returns early with `DuradxError::Cancelled`.
- `recv()` and `get_event()` return early with `DuradxError::Cancelled`.
- Steps in progress complete normally (the cancellation takes effect after the current step finishes).
- Cancellation now propagates to child workflows recursively. All child workflows (tracked via `parent_workflow_id`) are cancelled when the parent is cancelled. This traverses the full child hierarchy -- grandchildren and deeper descendants are also cancelled.

## resume_workflow

Resume a cancelled or dead-lettered workflow:

```rust
// From DuradxContext
let handle = ctx.resume_workflow("workflow-id").await?;

// From WorkflowContext
let handle = wf_ctx.resume_workflow("workflow-id").await?;

// From external Client
let handle = client.resume_workflow("workflow-id").await?;
```

Behavior:

1. Validates that the workflow is in `CANCELLED` or `MAX_RECOVERY_ATTEMPTS_EXCEEDED` status.
2. Resets the workflow status to `ENQUEUED` on the internal queue (`_duradx_internal`).
3. Clears the `recovery_attempts` counter.
4. Returns a `PollingWorkflowHandle` that can be used to await the result.
5. The `QueueRunner` for the internal queue picks up the workflow and re-executes it.

Resume is idempotent -- resuming an already-running workflow has no effect.

### Resumable Statuses

| Status | Resumable | Notes |
|--------|-----------|-------|
| `PENDING` | No | Already running. |
| `ENQUEUED` | No | Already waiting to run. |
| `SUCCESS` | No | Already completed. |
| `ERROR` | No | Terminal error state. |
| `CANCELLED` | Yes | Was explicitly cancelled. |
| `MAX_RECOVERY_ATTEMPTS_EXCEEDED` | Yes | Was moved to DLQ. |

## fork_workflow

Create a new workflow by copying state from an existing workflow up to a specific step:

```rust
// From DuradxContext
let handle = ctx.fork_workflow(
    "original-workflow-id",
    3,                           // start from step 3
    None,                        // auto-generate new workflow ID
    None,                        // use original application version
).await?;

// From WorkflowContext
let handle = wf_ctx.fork_workflow(
    "original-workflow-id",
    3,
    Some("forked-wf-456".to_string()),
    Some("v2".to_string()),
).await?;

// From external Client
let handle = client.fork_workflow(
    "original-workflow-id",
    3,
    None,
    None,
).await?;
```

### ForkWorkflowParams

| Parameter | Type | Description |
|-----------|------|-------------|
| `original_workflow_id` | `String` | ID of the workflow to fork from. Must exist. |
| `start_step` | `i32` | Step index to fork from. Steps before this index have their outputs copied from the original workflow. Steps from this index onward are re-executed. Use `0` to re-execute from the beginning (no step outputs copied). |
| `forked_workflow_id` | `Option<String>` | Explicit ID for the forked workflow. If `None`, a new UUID is generated. |
| `application_version` | `Option<String>` | Override the application version. If `None`, the original workflow's version is used. |

Behavior:

1. Read the original workflow's status and step outputs from the database.
2. Create a new workflow record with status `ENQUEUED` on the internal queue.
3. Copy step outputs from the original workflow for steps `0..start_step` into the new workflow's checkpoint table.
4. The new workflow's `forked_from` field is set to the original workflow ID.
5. Return a `PollingWorkflowHandle` for the new workflow.
6. The `QueueRunner` picks up the forked workflow and executes it. Copied steps replay from cache; subsequent steps execute normally.

### Fork Use Cases

- **Retry from a specific point**: If step 5 of 10 failed due to a bug, fix the bug, deploy, and fork from step 5 to re-run only the remaining steps.
- **What-if analysis**: Fork a workflow with different inputs from a certain step to explore alternative execution paths.
- **Version migration**: Fork with a new `application_version` to re-execute later steps with updated code.

## Workflow Lifecycle

The complete lifecycle of a workflow, including recovery paths:

```
                  run_workflow()
                       |
                       v
    +---> ENQUEUED ----+----> PENDING ----+----> SUCCESS
    |     (queued)     |     (running)    |
    |                  |                  +----> ERROR
    |                  |                  |
    |                  |                  +----> CANCELLED
    |                  |                         ^
    |                  |                         |
    |                  |               cancel_workflow()
    |                  |
    |     resume       |     recovery (crash + restart)
    |  <---------------+---- PENDING workflows are re-scanned
    |                        and re-executed from checkpoint
    |
    |     resume
    +<--- CANCELLED ------- cancel_workflow()
    |
    |     resume
    +<--- MAX_RECOVERY_ATTEMPTS_EXCEEDED
          (dead-letter queue)
```

## Database Operations

Recovery interacts with these database operations:

| Operation | Description |
|-----------|-------------|
| `list_workflows` (status=PENDING) | Find all interrupted workflows for recovery. |
| `clear_queue_assignment` | Reset a queued workflow so the QueueRunner can re-dequeue it. |
| `cancel_workflow` | Set status to CANCELLED. |
| `resume_workflow` | Reset status to ENQUEUED, clear recovery attempts. |
| `fork_workflow` | Create new workflow record and copy step outputs. |
| `insert_workflow_status` | Upsert with recovery_attempts check (auto-DLQ on exceed). |

## Configuration

Recovery behavior is controlled by:

| Setting | Where | Description |
|---------|-------|-------------|
| `max_retries` | `register_workflow` | Maximum recovery attempts per workflow before DLQ. |
| `executor_id` | `Config` | Unique ID for this executor instance. Auto-generated if not set. |
| `application_version` | `Config` | Version string used to filter which workflows to recover. |

See [Configuration](configuration.md) for details.

## Patterns

### Graceful Shutdown with Recovery

```rust
// Register a shutdown hook
let ctx_clone = ctx.clone();
tokio::spawn(async move {
    tokio::signal::ctrl_c().await.ok();
    ctx_clone.shutdown_with_timeout(Duration::from_secs(30)).await;
});

// On next startup, all PENDING workflows from this executor are recovered
ctx.launch().await?;
```

### Cancel and Replace

```rust
// Cancel the old workflow
ctx.cancel_workflow("order-v1").await?;

// Start a new one with updated logic
let handle = ctx.run_workflow(
    "process_order_v2",
    &input,
    vec![WorkflowOption::WithWorkflowID("order-v2".to_string())],
).await?;
```

### Fork for Retry from Failure Point

```rust
// Original workflow failed at step 7
let steps = ctx.get_workflow_steps("failed-workflow-id").await?;
let last_successful_step = steps.iter()
    .filter(|s| s.output.is_some())
    .map(|s| s.function_id)
    .max()
    .unwrap_or(0);

// Fork from the last successful step
let handle = ctx.fork_workflow(
    "failed-workflow-id",
    last_successful_step + 1,
    None,
    None,
).await?;
```

## Restrictions

- Recovery only processes workflows with status `PENDING`. Workflows in other states are not affected.
- The workflow function must still be registered in the current application for recovery to succeed. If a workflow name is not found in the registry, it is skipped with an error log.
- Recovery is performed on `launch()`. There is no continuous background recovery scan -- if a workflow becomes PENDING after launch (e.g. due to a different executor crashing), it will be recovered on the next restart.
- `fork_workflow` requires the original workflow to exist in the database. The original workflow's status is not changed.
- `resume_workflow` only works on CANCELLED and MAX_RECOVERY_ATTEMPTS_EXCEEDED workflows.

## Related

- [Workflows](workflows.md) -- workflow registration, status types, and handles
- [Queues](queues.md) -- queue assignment and the internal queue
- [Scheduler](scheduler.md) -- scheduled workflows use the internal queue
- [Error Handling](error-handling.md) -- DeadLetterQueue, Cancelled, MaxRecoveryAttempts errors
- [Configuration](configuration.md) -- executor_id, application_version
- [CLI](cli.md) -- command-line tools for listing, cancelling, resuming, and forking workflows