# Error Handling

Reference for error types, retry semantics, and failure modes in `duradx-rust`.

## Overview

DuraDX uses a single error type, `DuradxError`, for all operations. This enum covers configuration errors, database failures, workflow lifecycle errors, step execution errors, and communication failures. All public API methods return `Result<T, DuradxError>`.

Understanding the error variants is important for:

- Writing correct retry logic in steps.
- Handling expected failure modes in workflows (cancellation, timeouts, dead-letter).
- Debugging non-deterministic workflow code (unexpected step errors).
- Building resilient external clients.

## DuradxError

The central error enum. Each variant represents a distinct failure category.

### Lifecycle Errors

| Variant | Description |
|---------|-------------|
| `AlreadyLaunched` | An operation that must happen before `launch()` was called after the runtime was already started (e.g. registering a workflow or queue). |
| `ConflictingRegistration` | A workflow or queue was registered with a name that is already in use. |
| `NotLaunched` | An operation that requires a running runtime was called before `launch()`. |
| `AlreadyShutdown` | An operation was attempted after the runtime has been shut down. |

### Workflow Errors

| Variant | Description |
|---------|-------------|
| `WorkflowNotFound` | The specified workflow name was not found in the registry. Returned when calling `run_workflow` with an unregistered name. |
| `NonExistentWorkflow` | The specified workflow ID does not exist in the database. Returned by `send`, `get_event`, `retrieve_workflow`, and similar operations that reference a workflow by ID. |
| `Cancelled` | The workflow was cancelled via `cancel_workflow`. Returned by `sleep`, `recv`, and `get_event` when the cancellation token is signalled. |
| `WorkflowTimedOut` | The workflow exceeded its configured timeout (`WorkflowOption::WithTimeout`). |
| `DeadLetterQueue` | The workflow exceeded its maximum recovery attempts and was moved to the dead-letter queue. Status is set to `MAX_RECOVERY_ATTEMPTS_EXCEEDED`. |

### Step Errors

| Variant | Description |
|---------|-------------|
| `StepExecution` | A disallowed operation was attempted from inside a step. Communication methods (`send`, `recv`, `set_event`, `get_event`), stream methods (`write_stream`, `close_stream`), and nested steps cannot be called from within a step. |
| `UnexpectedStep` | On replay, the step name at a given index did not match the recorded step name. This indicates non-deterministic workflow code -- the step sequence changed between executions. |
| `MaxStepRetriesExceeded` | A step exhausted all configured retry attempts (see `RetryConfig`). The step's last error is included in the message. |

### Queue Errors

| Variant | Description |
|---------|-------------|
| `QueueNotFound` | The specified queue name was not found in the registry. |
| `QueueDeduplicated` | A workflow with the same deduplication ID already exists on the target queue. The enqueue was rejected. |

### Communication Errors

| Variant | Description |
|---------|-------------|
| `NonExistentWorkflow` | (Shared with workflow errors.) The destination workflow ID for `send` does not exist. |

### Patching Errors

| Variant | Description |
|---------|-------------|
| `PatchingNotEnabled` | `patch()` or `deprecate_patch()` was called but `Config.enable_patching` is `false`. |

### Database Errors

| Variant | Description |
|---------|-------------|
| `SqlxError(sqlx::Error)` | A database operation failed. Wraps the underlying `sqlx` error. This covers connection failures, query errors, constraint violations, and serialization conflicts. |

### Serialization Errors

| Variant | Description |
|---------|-------------|
| `SerdeError(serde_json::Error)` | JSON serialization or deserialization failed. Typically occurs when a step output or workflow input cannot be converted to/from JSON. |

### Generic Errors

| Variant | Description |
|---------|-------------|
| `Other(String)` | A catch-all for errors that do not fit other categories. Includes a human-readable message. |

## Error Propagation in Workflows

When a step returns an error, the default behavior depends on the step configuration:

1. **No retry config** (`StepConfig::default()`): The error propagates immediately to the workflow function. The workflow transitions to `ERROR` status.

2. **With retry config**: The step is retried according to `RetryConfig`. If all retries are exhausted, `MaxStepRetriesExceeded` propagates to the workflow.

3. **Workflow-level handling**: The workflow function can catch step errors with standard `?` or `match` and decide how to proceed (retry with different parameters, skip, compensate, etc.).

```rust
let result = wf_ctx.run_as_step("risky_call", &config, || async {
    call_external_api().await
}).await;

match result {
    Ok(value) => use_value(value),
    Err(DuradxError::MaxStepRetriesExceeded { .. }) => {
        // All retries failed -- run compensation logic
        wf_ctx.run_as_step("compensate", &Default::default(), || async {
            rollback().await
        }).await?;
    }
    Err(e) => return Err(e),
}
```

## Error Propagation in Recovery

During recovery, errors are handled as follows:

| Scenario | Behavior |
|----------|----------|
| Workflow function not found in registry | Error is logged, workflow is skipped (remains PENDING for next recovery attempt). |
| Step replay succeeds | Cached output is returned, no error. |
| Step replay finds name mismatch | `UnexpectedStep` is returned, workflow transitions to ERROR. |
| Recovery attempts exceeded | Workflow status set to `MAX_RECOVERY_ATTEMPTS_EXCEEDED`, `DeadLetterQueue` error returned. |
| Database connection failure during recovery | Error is logged, recovery is retried on next startup. |

## Retry Semantics

### Step Retries

Configured via `RetryConfig` on `StepConfig`:

```rust
let config = StepConfig {
    retries: RetryConfig {
        max_retries: 5,
        base_interval_ms: 100,
        max_interval_ms: 30_000,
        backoff_factor: 2.0,
    },
    ..Default::default()
};
```

Retry behavior:

- Attempt 1: immediate execution.
- Attempt 2: wait `base_interval_ms` (100ms), then retry.
- Attempt 3: wait `base_interval_ms * backoff_factor` (200ms), then retry.
- Attempt 4: wait `base_interval_ms * backoff_factor^2` (400ms), then retry.
- ...continuing until `max_interval_ms` caps the wait time.
- After `max_retries` total attempts, `MaxStepRetriesExceeded` is returned.

All retry attempts happen within the same workflow execution. Retries are not persisted -- if the process crashes during a retry sequence, recovery restarts the step from scratch (but completed steps before it are still cached).

### Workflow Recovery Retries

Configured via the `max_retries` parameter in `register_workflow`:

- Each time a workflow is recovered (process restart), the `recovery_attempts` counter increments.
- If `recovery_attempts > max_retries`, the workflow is moved to the dead-letter queue.
- Recovery retries are independent of step retries.

## Error Handling Patterns

### Graceful Degradation

```rust
let primary = wf_ctx.run_as_step("primary_api", &retry_config, || async {
    call_primary_api().await
}).await;

let result = match primary {
    Ok(v) => v,
    Err(_) => {
        wf_ctx.run_as_step("fallback_api", &retry_config, || async {
            call_fallback_api().await
        }).await?
    }
};
```

### Compensation on Failure

```rust
let charge_result = wf_ctx.run_as_step("charge", &cfg, || async {
    charge_payment(amount).await
}).await?;

let ship_result = wf_ctx.run_as_step("ship", &cfg, || async {
    ship_order(order_id).await
}).await;

if ship_result.is_err() {
    wf_ctx.run_as_step("refund", &cfg, || async {
        refund_payment(charge_result.transaction_id).await
    }).await?;
    return Err(ship_result.unwrap_err());
}
```

### Timeout with Cancellation

```rust
// Start workflow with a timeout
let handle = ctx.run_workflow_typed(
    "long_running_job",
    input,
    vec![WorkflowOption::WithTimeout(Duration::from_secs(300))],
).await?;

// Inside the workflow, sleep respects cancellation
match wf_ctx.sleep(Duration::from_secs(60)).await {
    Err(DuradxError::Cancelled) => {
        // Workflow was cancelled or timed out
        cleanup().await;
        return Ok(partial_result);
    }
    other => other?,
}
```

### Dead-Letter Queue Monitoring

```rust
// External client checks for DLQ workflows
let dlq = client.list_workflows(&[
    with_list_status("MAX_RECOVERY_ATTEMPTS_EXCEEDED".to_string()),
]).await?;

for wf in &dlq {
    log::warn!("Workflow {} ({}) is in DLQ after {} recovery attempts",
        wf.id, wf.name, wf.recovery_attempts.unwrap_or(0));

    // Optionally resume after fixing the issue
    // client.resume_workflow(&wf.id).await?;
}
```

### Non-Determinism Detection

If you see `UnexpectedStep` errors, the workflow code is not deterministic. Common causes:

- Branching on `SystemTime::now()` or random values outside of steps.
- Conditionally skipping steps based on external state that changes between executions.
- Changing the order of step calls between application versions without using `patch()`.

Fix by ensuring all non-deterministic values are obtained inside steps, and use `patch()` for code migrations:

```rust
// Wrong: branching outside a step
if SystemTime::now() > some_deadline {
    wf_ctx.run_as_step("path_a", &cfg, || async { ... }).await?;
} else {
    wf_ctx.run_as_step("path_b", &cfg, || async { ... }).await?;
}

// Correct: obtain the time inside a step
let now: u64 = wf_ctx.run_as_step("get_time", &cfg, || async {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}).await?;
if now > some_deadline {
    wf_ctx.run_as_step("path_a", &cfg, || async { ... }).await?;
} else {
    wf_ctx.run_as_step("path_b", &cfg, || async { ... }).await?;
}
```

## Mapping to HTTP Status Codes

When errors surface through the admin API, they map to HTTP status codes:

| Error | HTTP Status |
|-------|-------------|
| `WorkflowNotFound`, `NonExistentWorkflow`, `QueueNotFound` | 404 |
| `QueueDeduplicated`, `ConflictingRegistration` | 409 |
| `StepExecution`, `PatchingNotEnabled`, `UnexpectedStep` | 400 |
| `Cancelled`, `WorkflowTimedOut` | 200 (terminal status, not an HTTP error) |
| `SqlxError`, `Other` | 500 |

## Related

- [Steps](steps.md) -- StepConfig, RetryConfig, and step checkpoint mechanics
- [Workflows](workflows.md) -- workflow status types and registration
- [Recovery](recovery.md) -- recovery attempts, dead-letter queue, cancel, resume
- [Communication](communication.md) -- send/recv errors and restrictions
- [Configuration](configuration.md) -- enable_patching and max_retries settings