# Error Handling & Resilience

A guide to building fault-tolerant DuraDX workflows. Covers retry strategies,
determinism rules, compensation patterns, dead letter queue management, live
migration with patching, and a complete error type reference.

---

## Three Levels of Retry

DuraDX provides three distinct mechanisms for recovering from failures. Each
operates at a different scope and is suited to a different class of problem.

### Level 1: Step Retries

Step retries handle **transient errors** in individual operations -- HTTP 503s,
connection timeouts, rate limits. Configure them on `StepConfig` with
exponential backoff:

```rust
use duradx::prelude::*;
use duradx::step::{StepConfig, RetryConfig};
use duradx::error::DuradxError;

let config = StepConfig {
    retries: RetryConfig {
        max_retries: 5,
        base_interval_ms: 100,
        max_interval_ms: 30_000,
        backoff_factor: 2.0,
    },
    ..Default::default()
};

// Retry timing: 100ms, 200ms, 400ms, 800ms, 1600ms (capped at 30s)
let response: String = wf_ctx.run_as_step(
    "call_payment_api",
    &config,
    || async {
        let resp = reqwest::get("https://api.stripe.com/v1/charges")
            .await
            .map_err(|e| DuradxError::StepExecution(e.to_string()))?;
        Ok(resp.text().await.map_err(|e| DuradxError::StepExecution(e.to_string()))?)
    },
).await?;
```

All retry attempts happen within the same process. If the process crashes
mid-retry, recovery restarts the step from attempt 1 (but all prior completed
steps are replayed from their checkpoints).

The builder API is equivalent and often more readable:

```rust
let config = StepConfig::new()
    .with_max_retries(5)
    .with_base_interval_ms(100)
    .with_max_interval_ms(30_000)
    .with_backoff_factor(2.0);
```

### Level 2: Workflow Recovery

Workflow recovery handles **process-level failures** -- crashes, OOM kills, node
evictions. It is fully automatic.

When a DuraDX executor starts, `launch()` scans the database for PENDING
workflows that were assigned to this executor and re-executes them. Steps that
already completed are replayed from their checkpoints (the closure is not
re-invoked). Steps that were interrupted are re-executed from scratch.

```rust
use duradx::prelude::*;
use duradx::context::DuradxContext;

let mut config = Config::new("my-app", database_url);
config.max_recovery_attempts = 10;  // default: 50

let ctx = DuradxContext::new(config).await?;
ctx.register_workflow("order_pipeline", order_pipeline, 3, None);
ctx.launch().await?;
// ^ launch() automatically recovers any PENDING workflows from prior runs
```

Each recovery increments the workflow's `recovery_attempts` counter. When it
exceeds `max_recovery_attempts`, the workflow is moved to the dead letter queue
(status `MAX_RECOVERY_ATTEMPTS_EXCEEDED`).

### Level 3: Fork from Failure

Fork handles **bug fixes** deployed after a workflow failed at a specific step.
It creates a new workflow that reuses checkpointed outputs from steps before the
failure point and re-executes from the fixed step onward.

```rust
use duradx::prelude::*;
use duradx::recovery::ForkWorkflowParams;

// After deploying a fix to step 5, fork from the last good step:
let handle = ctx.fork_workflow(ForkWorkflowParams {
    original_workflow_id: "wf-abc-123".to_string(),
    forked_workflow_id: None, // auto-generate a new UUID
    start_step: 5,            // re-run from step 5 onward
    application_version: None, // inherit from original
}).await?;

// The new workflow reuses steps 0-4 from the original and re-executes 5+.
println!("forked workflow: {}", handle.get_workflow_id());
```

Fork can also be called from within a running workflow, where it is
checkpointed as a durable step:

```rust
async fn supervisor_workflow(wf_ctx: WorkflowContext, _input: ()) -> Result<()> {
    // Detect a failed workflow and fork it with the fixed code
    let handle = wf_ctx.fork_workflow(ForkWorkflowParams {
        original_workflow_id: "wf-broken-001".to_string(),
        forked_workflow_id: Some("wf-broken-001-fixed".to_string()),
        start_step: 3,
        application_version: Some("v2.1.0".to_string()),
    }).await?;
    Ok(())
}
```

### Decision Matrix

```
Is the failure in a single external call?
  YES --> StepConfig::with_max_retries(N)
  NO  --> Did the whole process crash?
           YES --> Automatic workflow recovery handles it
           NO  --> Is new code deployed to fix the bug?
                    YES --> fork_workflow from the last good step
                    NO  --> resume_workflow to retry from current state
```

---

## Golden Rules of Determinism

DuraDX replays workflow code from checkpoints on recovery. For replay to
produce the same step sequence as the original execution, the workflow function
must be **deterministic**: given the same inputs and step outputs, it must
execute the same steps in the same order.

Violating determinism causes `DuradxError::UnexpectedStep` -- the engine detects
that the step name at a given index does not match the recorded checkpoint.

### NEVER: Call `SystemTime::now()` outside a step

The current time changes between the original execution and replay.

```rust
// WRONG: branching on time outside a step
use std::time::{SystemTime, UNIX_EPOCH};

let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
if now > deadline {
    wf_ctx.run_as_step("path_a", &StepConfig::default(), || async {
        Ok::<_, DuradxError>("a")
    }).await?;
} else {
    wf_ctx.run_as_step("path_b", &StepConfig::default(), || async {
        Ok::<_, DuradxError>("b")
    }).await?;
}
```

```rust
// CORRECT: capture time inside a step, then branch on the result
let now: u64 = wf_ctx.run_as_step("get_time", &StepConfig::default(), || async {
    Ok::<_, DuradxError>(
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
    )
}).await?;

if now > deadline {
    wf_ctx.run_as_step("path_a", &StepConfig::default(), || async {
        Ok::<_, DuradxError>("a")
    }).await?;
} else {
    wf_ctx.run_as_step("path_b", &StepConfig::default(), || async {
        Ok::<_, DuradxError>("b")
    }).await?;
}
```

### NEVER: Use `rand()` outside a step

Random values differ between runs.

```rust
// WRONG
let coin: bool = rand::random();

// CORRECT: capture randomness in a step
let coin: bool = wf_ctx.run_as_step("flip_coin", &StepConfig::default(), || async {
    Ok::<_, DuradxError>(rand::random::<bool>())
}).await?;
```

### NEVER: Read environment/config that changes between deploys outside a step

Environment variables and config files may differ between the original execution
host and the recovery host.

```rust
// WRONG
let feature_flag = std::env::var("ENABLE_V2").unwrap_or_default() == "true";

// CORRECT: read config inside a step
let feature_flag: bool = wf_ctx.run_as_step(
    "read_feature_flag",
    &StepConfig::default(),
    || async {
        Ok::<_, DuradxError>(
            std::env::var("ENABLE_V2").unwrap_or_default() == "true"
        )
    },
).await?;
```

### NEVER: Use `HashMap` iteration order as business logic

`HashMap` iteration order is non-deterministic across runs. If you need ordered
iteration, sort keys first or use `BTreeMap`.

```rust
// WRONG: step names depend on HashMap iteration order
for (key, value) in &my_hashmap {
    wf_ctx.run_as_step(&format!("process_{key}"), &cfg, || async { ... }).await?;
}

// CORRECT: sort keys for deterministic order
let mut keys: Vec<_> = my_hashmap.keys().collect();
keys.sort();
for key in keys {
    let value = &my_hashmap[key];
    wf_ctx.run_as_step(&format!("process_{key}"), &cfg, || async { ... }).await?;
}
```

### DO: Make all side effects happen inside steps

HTTP calls, database writes, file I/O, message queue publishes -- anything that
interacts with the outside world must be wrapped in `run_as_step`. This ensures
the side effect is executed exactly once and its result is checkpointed.

```rust
// CORRECT: HTTP call inside a step
let user: User = wf_ctx.run_as_step(
    "fetch_user",
    &StepConfig::new().with_max_retries(3),
    || async {
        let resp = client.get(&format!("{}/users/{}", api_url, user_id))
            .send().await
            .map_err(|e| DuradxError::StepExecution(e.to_string()))?;
        let user: User = resp.json().await
            .map_err(|e| DuradxError::StepExecution(e.to_string()))?;
        Ok(user)
    },
).await?;
```

### DO: Use `wf_ctx.sleep()` instead of `tokio::time::sleep()`

`wf_ctx.sleep()` is durable: it records the wake-up time in the database. If
the process restarts, it resumes the sleep with only the remaining duration. It
also respects the workflow cancellation token.

```rust
use std::time::Duration;

// WRONG: not durable, not cancellation-aware
tokio::time::sleep(Duration::from_secs(300)).await;

// CORRECT: durable sleep with cancellation support
wf_ctx.sleep(Duration::from_secs(300)).await?;
```

---

## Fallback Pattern

Try a primary service; if it fails, fall back to a secondary. Each attempt is
a separate durable step with its own checkpoint.

```rust
use duradx::prelude::*;
use duradx::step::StepConfig;
use duradx::error::DuradxError;
use duradx::workflow::WorkflowContext;

async fn geocode_address(wf_ctx: WorkflowContext, address: String) -> Result<(f64, f64)> {
    let retry_cfg = StepConfig::new().with_max_retries(3).with_base_interval_ms(500);

    // Try primary geocoding service
    let primary_result = wf_ctx.run_as_step(
        "geocode_primary",
        &retry_cfg,
        || {
            let addr = address.clone();
            async move {
                let coords = google_maps_geocode(&addr).await
                    .map_err(|e| DuradxError::StepExecution(e.to_string()))?;
                Ok::<(f64, f64), DuradxError>(coords)
            }
        },
    ).await;

    match primary_result {
        Ok(coords) => Ok(coords),
        Err(primary_err) => {
            tracing::warn!(error = %primary_err, "primary geocoder failed, trying fallback");

            // Fallback to secondary service
            wf_ctx.run_as_step(
                "geocode_fallback",
                &retry_cfg,
                || {
                    let addr = address.clone();
                    async move {
                        let coords = mapbox_geocode(&addr).await
                            .map_err(|e| DuradxError::StepExecution(e.to_string()))?;
                        Ok::<(f64, f64), DuradxError>(coords)
                    }
                },
            ).await
        }
    }
}
```

On replay, if the primary step already succeeded, its checkpointed result is
returned without re-executing. If the primary failed and the fallback succeeded,
both outcomes are replayed from their checkpoints.

---

## Saga Compensation

For multi-step transactions where each step has side effects, track completed
operations and run compensations in reverse order on failure.

```rust
use duradx::prelude::*;
use duradx::step::StepConfig;
use duradx::error::DuradxError;
use duradx::workflow::WorkflowContext;
use serde::{Serialize, Deserialize};

#[derive(Serialize, Deserialize, Clone)]
struct BookingInput {
    trip_id: String,
    flight_id: String,
    hotel_id: String,
    car_rental_id: String,
}

#[derive(Clone)]
enum CompensationAction {
    CancelFlight(String),      // confirmation_id
    CancelHotel(String),       // reservation_id
    CancelCarRental(String),   // rental_id
}

async fn book_trip(wf_ctx: WorkflowContext, input: BookingInput) -> Result<String> {
    let cfg = StepConfig::new().with_max_retries(3).with_base_interval_ms(1000);
    let mut compensations: Vec<CompensationAction> = Vec::new();

    // Step 1: Book flight
    let flight_confirmation = match wf_ctx.run_as_step(
        "book_flight",
        &cfg,
        || {
            let fid = input.flight_id.clone();
            async move {
                // call airline booking API ...
                Ok::<String, DuradxError>(format!("FLIGHT-{fid}"))
            }
        },
    ).await {
        Ok(id) => {
            compensations.push(CompensationAction::CancelFlight(id.clone()));
            id
        }
        Err(e) => {
            // Nothing to compensate yet
            return Err(e);
        }
    };

    // Step 2: Book hotel
    let hotel_reservation = match wf_ctx.run_as_step(
        "book_hotel",
        &cfg,
        || {
            let hid = input.hotel_id.clone();
            async move {
                // call hotel booking API ...
                Ok::<String, DuradxError>(format!("HOTEL-{hid}"))
            }
        },
    ).await {
        Ok(id) => {
            compensations.push(CompensationAction::CancelHotel(id.clone()));
            id
        }
        Err(e) => {
            run_compensations(&wf_ctx, &compensations).await?;
            return Err(e);
        }
    };

    // Step 3: Book car rental
    let rental_confirmation = match wf_ctx.run_as_step(
        "book_car_rental",
        &cfg,
        || {
            let cid = input.car_rental_id.clone();
            async move {
                // call car rental API ...
                Ok::<String, DuradxError>(format!("CAR-{cid}"))
            }
        },
    ).await {
        Ok(id) => {
            compensations.push(CompensationAction::CancelCarRental(id.clone()));
            id
        }
        Err(e) => {
            run_compensations(&wf_ctx, &compensations).await?;
            return Err(e);
        }
    };

    Ok(format!(
        "trip={} flight={} hotel={} car={}",
        input.trip_id, flight_confirmation, hotel_reservation, rental_confirmation
    ))
}

/// Run compensation steps in reverse order.
///
/// Each compensation is a durable step -- if the process crashes during
/// compensation, recovery replays already-completed compensations from
/// their checkpoints and continues with the remaining ones.
async fn run_compensations(
    wf_ctx: &WorkflowContext,
    compensations: &[CompensationAction],
) -> Result<()> {
    let cfg = StepConfig::new().with_max_retries(5).with_base_interval_ms(2000);

    for (i, action) in compensations.iter().rev().enumerate() {
        match action {
            CompensationAction::CancelFlight(id) => {
                let id = id.clone();
                wf_ctx.run_as_step(
                    &format!("compensate_flight_{i}"),
                    &cfg,
                    || {
                        let id = id.clone();
                        async move {
                            // call airline cancellation API ...
                            tracing::info!(confirmation_id = %id, "flight cancelled");
                            Ok::<(), DuradxError>(())
                        }
                    },
                ).await?;
            }
            CompensationAction::CancelHotel(id) => {
                let id = id.clone();
                wf_ctx.run_as_step(
                    &format!("compensate_hotel_{i}"),
                    &cfg,
                    || {
                        let id = id.clone();
                        async move {
                            // call hotel cancellation API ...
                            tracing::info!(reservation_id = %id, "hotel cancelled");
                            Ok::<(), DuradxError>(())
                        }
                    },
                ).await?;
            }
            CompensationAction::CancelCarRental(id) => {
                let id = id.clone();
                wf_ctx.run_as_step(
                    &format!("compensate_car_{i}"),
                    &cfg,
                    || {
                        let id = id.clone();
                        async move {
                            // call car rental cancellation API ...
                            tracing::info!(rental_id = %id, "car rental cancelled");
                            Ok::<(), DuradxError>(())
                        }
                    },
                ).await?;
            }
        }
    }

    Ok(())
}
```

Key design points:

- **Reverse order**: compensations undo operations from most recent to earliest,
  which is the correct semantic for nested transactions.
- **Durable compensations**: each compensation is itself a checkpointed step. If
  the process crashes mid-compensation, recovery replays completed compensations
  and continues with the rest.
- **Generous retries on compensations**: compensations use more aggressive retry
  configs than the forward steps because failing to compensate leaves the system
  in an inconsistent state.

---

## Dead Letter Queue (DLQ)

### What Causes DLQ

A workflow enters the dead letter queue (status `MAX_RECOVERY_ATTEMPTS_EXCEEDED`)
when the number of process-level recovery attempts exceeds the configured
`max_recovery_attempts` (default: 50). This happens when a workflow repeatedly
fails on the same step and the process keeps restarting.

The DLQ is distinct from step retries. Step retries happen within a single
process lifetime. Recovery attempts count across process restarts.

### Monitoring

Query for workflows in the DLQ using the list API:

```rust
use duradx::prelude::*;
use duradx::client::{Client, ClientConfig};

async fn check_dlq(client: &Client) {
    let dlq_workflows = client.list_workflows(&[
        with_list_status("MAX_RECOVERY_ATTEMPTS_EXCEEDED".to_string()),
    ]).await.unwrap();

    for wf in &dlq_workflows {
        tracing::warn!(
            workflow_id = %wf.id,
            workflow_name = %wf.name,
            recovery_attempts = ?wf.recovery_attempts,
            error = ?wf.error,
            "workflow in dead letter queue"
        );
    }

    if !dlq_workflows.is_empty() {
        // Alert your monitoring system
        tracing::error!(count = dlq_workflows.len(), "workflows in DLQ require attention");
    }
}
```

### Recovery

After fixing the underlying bug (and deploying the fix), resume DLQ workflows:

```rust
use duradx::context::DuradxContext;

async fn resume_dlq_workflows(ctx: &DuradxContext) -> Result<()> {
    let dlq = ctx.list_workflows(&[
        with_list_status("MAX_RECOVERY_ATTEMPTS_EXCEEDED".to_string()),
    ]).await?;

    for wf in &dlq {
        match ctx.resume_workflow(&wf.id).await {
            Ok(handle) => {
                tracing::info!(
                    workflow_id = %wf.id,
                    "resumed DLQ workflow, new handle: {}",
                    handle.get_workflow_id()
                );
            }
            Err(e) => {
                tracing::error!(workflow_id = %wf.id, error = %e, "failed to resume");
            }
        }
    }

    Ok(())
}
```

`resume_workflow` resets the workflow to `ENQUEUED` status, clears its recovery
attempt counter, and returns a polling handle. The queue runner picks it up and
re-executes from where it left off (with completed steps replayed from
checkpoints).

### Prevention

Set `max_recovery_attempts` appropriately for your workload:

```rust
let mut config = Config::new("my-app", database_url);

// Low value for workflows that should fail fast
config.max_recovery_attempts = 5;

// High value for critical workflows that must eventually succeed
config.max_recovery_attempts = 100;

// Default: 50
```

If a workflow consistently fails on recovery, increasing the limit does not
help -- the root cause must be fixed first. Use `fork_workflow` to re-run from
the failing step with corrected code instead.

---

## Patching for Live Migration

When you need to change the step sequence of a workflow that has in-flight
executions, use `patch()` and `deprecate_patch()` to branch between old and new
code paths without causing `UnexpectedStep` errors on replay.

Requires `enable_patching: true` in `Config`:

```rust
let mut config = Config::new("my-app", database_url);
config.enable_patching = true;
```

### Adding a New Step

`wf_ctx.patch("name")` returns `true` for new executions and `false` for
workflows that were already in-flight when the patch was deployed:

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::step::StepConfig;
use duradx::error::DuradxError;

async fn order_workflow(wf_ctx: WorkflowContext, input: OrderInput) -> Result<String> {
    let validated = wf_ctx.run_as_step("validate", &StepConfig::default(), || async {
        Ok::<bool, DuradxError>(true)
    }).await?;

    // New: add fraud check for new executions only.
    // Existing in-flight workflows skip this block entirely.
    if wf_ctx.patch("add-fraud-check-v1").await? {
        wf_ctx.run_as_step("fraud_check", &StepConfig::default(), || async {
            // call fraud detection service ...
            Ok::<bool, DuradxError>(true)
        }).await?;
    }

    let result = wf_ctx.run_as_step("charge", &StepConfig::default(), || async {
        Ok::<String, DuradxError>("charged".into())
    }).await?;

    Ok(result)
}
```

### Deprecating a Patch

Once all workflows started before the patch deploy have completed, call
`deprecate_patch()` to remove the branching. This advances the step ID to skip
over the patch marker during replay of old workflows:

```rust
async fn order_workflow_v3(wf_ctx: WorkflowContext, input: OrderInput) -> Result<String> {
    let validated = wf_ctx.run_as_step("validate", &StepConfig::default(), || async {
        Ok::<bool, DuradxError>(true)
    }).await?;

    // Was: if wf_ctx.patch("add-fraud-check-v1").await? { ... }
    // Now all workflows run the fraud check unconditionally.
    wf_ctx.deprecate_patch("add-fraud-check-v1").await?;

    wf_ctx.run_as_step("fraud_check", &StepConfig::default(), || async {
        Ok::<bool, DuradxError>(true)
    }).await?;

    let result = wf_ctx.run_as_step("charge", &StepConfig::default(), || async {
        Ok::<String, DuradxError>("charged".into())
    }).await?;

    Ok(result)
}
```

### Migration Lifecycle

1. **Deploy with `patch("name")`**: new workflows take the new path; old ones
   continue on the old path.
2. **Wait** until all pre-patch workflows complete. Monitor via
   `list_workflows` filtering by application version.
3. **Deploy with `deprecate_patch("name")`**: the old patch marker is skipped
   during replay. The new code path is now unconditional.
4. **Clean up**: remove the `deprecate_patch` call entirely once no workflows
   from the patch era could possibly be recovered.

### When to Use Patching vs Fork

| Scenario | Use |
|----------|-----|
| Adding/removing steps to a live workflow | `patch()` / `deprecate_patch()` |
| Fixing a bug in a step's logic (same step sequence) | Deploy the fix; recovery replays correctly |
| Re-running a failed workflow from a specific step | `fork_workflow()` |
| Completely rewriting a workflow | Deploy new version; let old workflows drain |

Patching preserves the same workflow ID and history. Fork creates a new workflow
ID with copied checkpoints. Use patching when you want in-flight workflows to
seamlessly adopt the new code path; use fork when you need to re-execute from a
known good point.

---

## Error Types Reference

All DuraDX operations return `Result<T, DuradxError>`. The table below lists
every variant, when it occurs, and whether it is retryable.

### Lifecycle Errors

| Variant | When It Occurs | Retryable |
|---------|---------------|-----------|
| `Initialization(String)` | Invalid config (missing `app_name`, `database_url`, etc.) | No -- fix config |
| `NotLaunched` | Called `run_workflow` before `launch()` | No -- call `launch()` first |
| `AlreadyLaunched` | Called `launch()` twice | No -- already running |
| `ConflictingRegistration(String)` | Registered two workflows/queues with the same name | No -- fix registration |

### Workflow Errors

| Variant | When It Occurs | Retryable |
|---------|---------------|-----------|
| `WorkflowExecution { workflow_id, message }` | General workflow execution failure | Depends on cause |
| `WorkflowError { message }` | Workflow function returned an error | Depends on cause |
| `NonExistentWorkflow { workflow_id }` | Referenced a workflow ID not in the database | No -- check the ID |
| `ConflictingWorkflow { workflow_id, message }` | Started a workflow with an ID that already exists | No -- use a unique ID |
| `ConflictingWorkflowID { workflow_id }` | Workflow ID collision | No -- use a unique ID |
| `Cancelled { workflow_id }` | Workflow was cancelled via `cancel_workflow` | No -- intentional |
| `Timeout(String)` | Operation timed out | Maybe -- retry if transient |
| `DeadLetterQueue { workflow_id, max_retries }` | Recovery attempts exceeded `max_recovery_attempts` | No -- fix bug, then `resume_workflow` |
| `MaxRecoveryAttempts { workflow_id }` | Internal: max recovery attempts reached | No -- fix bug, then `resume_workflow` |
| `AwaitedWorkflowCancelled { workflow_id }` | A sub-workflow being awaited was cancelled | No -- parent should handle |
| `AwaitedWorkflowMaxStepRetriesExceeded { workflow_id }` | A sub-workflow exhausted step retries | No -- check sub-workflow config |
| `WorkflowUnexpectedType { workflow_id, expected_type, actual_type }` | Workflow output type mismatch in `TypedWorkflowHandle` | No -- fix type annotations |
| `WorkflowUnexpectedInputType { workflow_name, expected_type, actual_type }` | Workflow input type mismatch | No -- fix input serialization |

### Step Errors

| Variant | When It Occurs | Retryable |
|---------|---------------|-----------|
| `StepExecution(String)` | Step closure returned an error, or disallowed operation inside step | Depends on cause |
| `UnexpectedStep { workflow_id, step_id, expected, recorded }` | Replay detected non-deterministic step sequence | No -- fix determinism bug |
| `MaxStepRetriesExceeded { workflow_id, step_name, max_retries }` | All configured retry attempts exhausted | No at step level; workflow can catch and compensate |
| `StepTimeout { step_name, timeout_ms }` | Step exceeded its configured timeout | Maybe -- increase timeout or optimize |

### Queue Errors

| Variant | When It Occurs | Retryable |
|---------|---------------|-----------|
| `QueueNotFound(String)` | Referenced an unregistered queue name | No -- register the queue |
| `QueueDeduplicated { workflow_id, queue_name, deduplication_id }` | Workflow with same dedup ID already on queue | No -- this is expected dedup behavior |
| `QueueFull { queue_name }` | Queue reached maximum depth | Yes -- retry after delay |

### Infrastructure Errors

| Variant | When It Occurs | Retryable |
|---------|---------------|-----------|
| `Database(sqlx::Error)` | Database connection failure, query error, constraint violation | Sometimes -- see `is_retryable()` |
| `Serialization(String)` | JSON encode/decode failed | No -- fix type definitions |
| `NotFound(String)` | Generic resource not found | No |
| `HttpRequest(String)` | HTTP request in declarative workflow failed | Yes -- configure step retries |
| `Internal(String)` | Internal engine error | No -- report as bug |

### Patching Errors

| Variant | When It Occurs | Retryable |
|---------|---------------|-----------|
| `PatchingNotEnabled` | Called `patch()` or `deprecate_patch()` without `enable_patching: true` | No -- enable in config |

### Declarative Workflow Errors

| Variant | When It Occurs | Retryable |
|---------|---------------|-----------|
| `DeclarativeParse(String)` | YAML/JSON syntax error in workflow definition | No -- fix the definition |
| `DeclarativeValidation(String)` | Workflow definition fails validation | No -- fix the definition |
| `UnknownStepType(String)` | Unknown step type in declarative workflow | No -- check step type name |
| `ExpressionError(String)` | Expression evaluation failed in declarative workflow | No -- fix the expression |
| `DeclarativeStepExecution { step_name, message }` | Declarative step execution failed | Depends on cause |

### Checking Retryability

Use the `is_retryable()` method to check if a database error is transient:

```rust
match result {
    Err(ref e) if e.is_retryable() => {
        // Transient DB error (serialization failure 40001, deadlock 40P01,
        // I/O error, pool timeout) -- safe to retry
        tracing::warn!(error = %e, "retryable error, will retry");
    }
    Err(ref e) if e.is_unique_violation() => {
        // Unique constraint violation (PG 23505) -- do not retry,
        // the record already exists
        tracing::info!(error = %e, "duplicate detected");
    }
    Err(e) => {
        // Non-retryable error
        return Err(e);
    }
    Ok(value) => { /* success */ }
}
```

---

## Related

- [Project Setup](01-project-setup.md) -- initial configuration including `max_recovery_attempts`
- [Workflow Patterns](02-workflow-patterns.md) -- saga, fan-out, and other structural patterns
- [Testing](05-testing.md) -- testing error handling and replay behavior
- [Queues & Scaling](06-queues-and-scaling.md) -- queue-level error handling and DLQ monitoring
- [Steps](../steps.md) -- `StepConfig`, `RetryConfig`, checkpoint mechanics
- [Recovery](../recovery.md) -- recovery internals, cancel, resume, fork
- [Error Handling Reference](../error-handling.md) -- full error enum documentation
