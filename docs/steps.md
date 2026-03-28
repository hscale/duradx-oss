# Steps

Reference for step execution, retries, concurrent steps, and step configuration in `duradx-rust`.

## Overview

A step is the atomic unit of work inside a workflow. Steps are checkpointed: on first execution the return value is written to the system database; on replay the stored result is returned without re-executing the step function.

Steps guarantee:

- **Exactly-once execution** -- a completed step is never re-executed on recovery.
- **Automatic retries** -- transient failures can be retried with configurable exponential backoff.
- **Atomicity** -- the step output and the workflow checkpoint are committed in a single database transaction.

## run_as_step

The primary way to run a step inside a workflow:

```rust
let result: String = wf_ctx.run_as_step(
    "fetch_price",
    &StepConfig::default(),
    || async {
        let price = reqwest::get("https://api.example.com/price")
            .await?
            .text()
            .await?;
        Ok(price)
    },
).await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `step_name` | `&str` | Name for this step. Used in checkpoint records and error messages. |
| `config` | `&StepConfig` | Retry and timeout configuration. |
| `func` | closure | Async closure `|| -> Result<R>` where `R: Serialize + DeserializeOwned`. |

Behavior:

1. Increment the internal step counter.
2. Check the database for a recorded output at this step index.
3. If found, deserialize and return the cached result (replay path).
4. If not found, execute the closure.
5. On success, write the output to the database and return it.
6. On failure, apply retry logic (see Retry Configuration below).

## go_step

Launch a step as a concurrent background task, returning a `StepHandle` immediately:

```rust
let handle: StepHandle<String> = wf_ctx.go_step(
    "background_fetch",
    &StepConfig::default(),
    || async {
        Ok(expensive_computation().await)
    },
).await?;

// Do other work while the step runs...

// Await the result when needed
let result: String = handle.await_result().await?;
```

`go_step` reserves a step ID synchronously but runs the step function on a spawned tokio task. The step is still checkpointed -- on replay, `go_step` returns a handle that resolves immediately from the cached output.

Use `go_step` when you need to run multiple independent operations in parallel within a single workflow.

## select_step

Run multiple concurrent steps and return the result of the first one to complete:

```rust
let (index, result): (usize, String) = wf_ctx.select_step(
    &StepConfig::default(),
    vec![
        Box::new(|| Box::pin(async { Ok("fast".to_string()) })),
        Box::new(|| Box::pin(async {
            tokio::time::sleep(Duration::from_secs(10)).await;
            Ok("slow".to_string())
        })),
    ],
).await?;
// index == 0, result == "fast"
```

`select_step` launches all provided closures concurrently. The first to return `Ok` wins. The winning index and result are checkpointed. On replay, the same index and result are returned without re-executing any closure.

## StepHandle

Returned by `go_step`:

```rust
pub struct StepHandle<R> {
    // ...
}
```

| Method | Description |
|--------|-------------|
| `await_result()` | Await the step's completion and return the deserialized result. |

`StepHandle` implements `Send + Sync` and can be held across `.await` points.

## StepOutcome

The raw outcome of a step execution before deserialization:

| Variant / Field | Description |
|-----------------|-------------|
| `output` | Serialized output string (on success). |
| `error` | Error string (on failure). |

## StepConfig

Configuration for step execution:

```rust
pub struct StepConfig {
    pub name: Option<String>,
    pub retries: RetryConfig,
    pub step_id_text: Option<String>,
}

impl Default for StepConfig {
    fn default() -> Self {
        StepConfig {
            name: None,
            retries: RetryConfig::default(),
            step_id_text: None,
        }
    }
}
```

| Field | Type | Description |
|-------|------|-------------|
| `name` | `Option<String>` | Optional name for the step (used in logging and DB records). |
| `retries` | `RetryConfig` | Retry configuration. Default has `max_retries: 0` (no retries). |
| `step_id_text` | `Option<String>` | Path-based step ID for DAG/dynamic workflows. When set, this text ID is used for checkpoint lookup/recording instead of the integer counter. |

Builder methods: `StepConfig::new()`, `.with_max_retries(n)`, `.with_base_interval_ms(ms)`, `.with_max_interval_ms(ms)`, `.with_backoff_factor(f)`, `.with_step_id_text(text_id)`.

### Path-Based Step IDs (DAG Workflows)

DAG and dynamic workflows use path-based step IDs instead of the default integer counter. This allows stable checkpoint identity even when steps execute in non-deterministic order across parallel branches.

```rust
let config = StepConfig::new()
    .with_step_id_text("dag/node_a/step_1");

let result = wf_ctx.run_as_step("process", &config, || async {
    Ok("done".to_string())
}).await?;
```

The `step_id_text` is stored alongside the integer `function_id` in the checkpoint record and is returned in `StepInfo` and `StepResponse` API responses.

## RetryConfig

Configures exponential backoff retries for a step:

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

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `max_retries` | `i32` | `0` | Maximum number of retry attempts. 0 means no retries. |
| `base_interval_ms` | `u64` | `100` | Base interval between retries in milliseconds. |
| `max_interval_ms` | `u64` | `5000` | Maximum interval between retries in milliseconds (caps exponential growth). |
| `backoff_factor` | `f64` | `2.0` | Multiplier applied to the delay after each retry. |

The retry delay sequence is: `base_interval_ms`, `base_interval_ms * backoff_factor`, `base_interval_ms * backoff_factor^2`, ..., capped at `max_interval_ms`.

If all retries are exhausted, `DuradxError::MaxStepRetriesExceeded` is returned and the workflow transitions to an error state.

## Checkpoint Mechanism

Steps are checkpointed atomically:

1. Before executing, the runtime checks `duradx.operation_outputs` for a row matching `(workflow_id, step_id)`.
2. If a row exists, the stored output (or error) is returned without calling the step function.
3. If no row exists, the step function runs. On completion, the result is inserted into `duradx.operation_outputs` in the same transaction that advances the workflow state.

This guarantees that even if the process crashes between step completion and the next step's start, the result is never lost and the step is never re-executed.

### Step Name Validation

On replay, the runtime verifies that the step name matches the recorded step name at the same index. If they differ, `DuradxError::UnexpectedStep` is returned:

```
unexpected step in workflow wf-123: step 3 expected function 'fetch_price'
but found 'send_email'. Is your workflow deterministic?
```

This catches non-deterministic workflow code that changes its step sequence between executions.

## Restrictions

- Steps cannot be nested. Calling `run_as_step` from within another step returns `DuradxError::StepExecution`.
- Communication methods (`send`, `recv`, `set_event`, `get_event`) cannot be called from within a step.
- Stream methods (`write_stream`, `close_stream`) cannot be called from within a step.
- Steps must return `Result<R>` where `R: Serialize + DeserializeOwned + Send`.
- Step functions must be `Send + 'static` (required for tokio task spawning in `go_step`).

## Patterns

### Sequential Steps

The simplest pattern -- steps run one after another:

```rust
let a: i32 = wf_ctx.run_as_step("step_a", &cfg, || async { Ok(1) }).await?;
let b: i32 = wf_ctx.run_as_step("step_b", &cfg, || async { Ok(a + 1) }).await?;
let c: i32 = wf_ctx.run_as_step("step_c", &cfg, || async { Ok(b + 1) }).await?;
// c == 3
```

### Parallel Steps with go_step

Launch independent steps concurrently:

```rust
let h1 = wf_ctx.go_step("fetch_a", &cfg, || async { fetch_a().await }).await?;
let h2 = wf_ctx.go_step("fetch_b", &cfg, || async { fetch_b().await }).await?;
let h3 = wf_ctx.go_step("fetch_c", &cfg, || async { fetch_c().await }).await?;

let a = h1.await_result().await?;
let b = h2.await_result().await?;
let c = h3.await_result().await?;
```

All three fetches run concurrently. Each is independently checkpointed.

### Retry with Backoff

```rust
let config = StepConfig {
    retries: RetryConfig {
        max_retries: 3,
        base_interval_ms: 200,
        max_interval_ms: 5_000,
        backoff_factor: 2.0,
    },
    ..Default::default()
};

let result: String = wf_ctx.run_as_step("flaky_api", &config, || async {
    call_flaky_external_api().await
}).await?;
```

### Fire-and-Forget Step

Use `go_step` without awaiting the handle if you do not need the result:

```rust
let _handle = wf_ctx.go_step("log_event", &cfg, || async {
    send_analytics_event().await;
    Ok(())
}).await?;
// Workflow continues immediately; step runs in background
```

The step is still checkpointed and will complete even if the workflow finishes before it.

## Related

- [Workflows](workflows.md) -- workflow registration and execution
- [Communication](communication.md) -- send/recv, events, durable sleep
- [Error Handling](error-handling.md) -- DuradxError::MaxStepRetriesExceeded, UnexpectedStep
- [Architecture](architecture.md) -- checkpoint model and database schema