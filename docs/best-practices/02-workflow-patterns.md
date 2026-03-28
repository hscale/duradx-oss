# Workflow Patterns

Practical patterns for structuring DuraDX workflows in production. Each section
covers when to use the pattern, a complete code example, common pitfalls, and
pointers to related guides.

> **Prerequisites** -- read [Project Setup](01-project-setup.md) first so you
> have a running DuraDX application to try these examples in.

---

## 1. Sequential Steps

The simplest workflow shape: steps execute one after another and each step can
use the output of previous steps. Every step is checkpointed, so a crash at
step 3 replays steps 1-2 from the database and re-executes only step 3.

### When to use

- Linear business processes (validate -> process -> notify).
- Any pipeline where each step depends on the previous step's output.

### Example

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct OnboardInput {
    user_id: String,
    email: String,
}

async fn onboard_user(wf_ctx: WorkflowContext, input: OnboardInput) -> Result<String> {
    let config = StepConfig {
        retries: RetryConfig {
            max_retries: 3,
            base_interval_ms: 100,
            max_interval_ms: 30_000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    // Step 1 — create the account
    let account_id: String = wf_ctx.run_as_step(
        "create_account",
        &config,
        || {
            let uid = input.user_id.clone();
            async move {
                // call account service ...
                Ok::<String, DuradxError>(format!("acct_{uid}"))
            }
        },
    ).await?;

    // Step 2 — provision resources (uses account_id from step 1)
    let _resource_id: String = wf_ctx.run_as_step(
        "provision_resources",
        &config,
        || {
            let aid = account_id.clone();
            async move {
                // call provisioning service ...
                Ok::<String, DuradxError>(format!("res_{aid}"))
            }
        },
    ).await?;

    // Step 3 — send welcome email
    wf_ctx.run_as_step(
        "send_welcome_email",
        &config,
        || {
            let email = input.email.clone();
            async move {
                // call email service ...
                tracing::info!(email = %email, "welcome email sent");
                Ok::<(), DuradxError>(())
            }
        },
    ).await?;

    Ok(account_id)
}
```

### Pitfalls

- **Non-deterministic branching outside steps.** Do not use `rand()` or
  `SystemTime::now()` outside a step to decide which steps to call. On replay
  the branch may take a different path and trigger `UnexpectedStep`. Wrap
  non-deterministic values in their own step so the result is checkpointed.
- **Forgetting retries.** `StepConfig::default()` sets `max_retries: 0`.
  Always configure retries for steps that call external services.
- **Large step outputs.** Every step output is stored in the database. Avoid
  returning megabytes of data from a step; write large payloads to object
  storage and return the key instead.

### Related

- [Steps reference](../steps.md) -- `run_as_step` API details
- [Error Handling guide](04-error-handling.md) -- retry strategies and determinism rules

---

## 2. Saga with Compensation

When a multi-step workflow fails partway through, earlier side effects (charges,
reservations, external writes) must be undone. The saga pattern runs
compensation steps in reverse order on failure.

### When to use

- Distributed transactions spanning multiple services (payment + inventory + shipping).
- Any workflow where partial completion leaves the system in an inconsistent state.

### Example

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct OrderInput {
    order_id: String,
    amount_cents: u64,
    address: String,
}

async fn order_saga(wf_ctx: WorkflowContext, input: OrderInput) -> Result<String> {
    let config = StepConfig {
        retries: RetryConfig {
            max_retries: 3,
            base_interval_ms: 100,
            max_interval_ms: 30_000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    // --- Forward step 1: charge payment ---
    let charge_id = wf_ctx.run_as_step(
        "charge_payment",
        &config,
        || {
            let oid = input.order_id.clone();
            let amount = input.amount_cents;
            async move {
                // call payment provider ...
                Ok::<String, DuradxError>(format!("ch_{oid}_{amount}"))
            }
        },
    ).await?;

    // --- Forward step 2: ship order ---
    // If shipping fails, compensate by refunding the charge.
    let tracking_id = match wf_ctx.run_as_step(
        "ship_order",
        &config,
        || {
            let addr = input.address.clone();
            async move {
                // call shipping API ...
                Ok::<String, DuradxError>(format!("trk_{addr}"))
            }
        },
    ).await {
        Ok(tid) => tid,
        Err(ship_err) => {
            // --- Compensation: refund payment ---
            wf_ctx.run_as_step(
                "refund_payment",
                &config,
                || {
                    let cid = charge_id.clone();
                    async move {
                        tracing::warn!(charge_id = %cid, "refunding after ship failure");
                        // call payment provider to refund ...
                        Ok::<(), DuradxError>(())
                    }
                },
            ).await?;
            return Err(ship_err);
        }
    };

    Ok(tracking_id)
}
```

Each compensation step is itself durable. If the process crashes during
compensation, recovery replays already-completed compensations from their
checkpoints and continues with the rest.

### Pitfalls

- **Compensation steps that can fail.** Give compensation steps generous
  retries. A failed refund is worse than a failed order. Consider an
  aggressive retry config for compensation:
  `StepConfig::new().with_max_retries(10).with_base_interval_ms(500)`.
- **Missing compensation for early steps.** When adding a third forward step,
  make sure its failure path compensates all previous steps, not just the
  immediately preceding one.
- **Compensation ordering.** Compensate in reverse order of the forward steps
  to avoid logical inconsistencies (e.g., release inventory before refunding
  payment).

### Related

- [Patterns reference](../patterns.md#saga-pattern-compensating-transactions) -- extended saga example with three forward steps
- [Error Handling guide](04-error-handling.md) -- what happens when compensation itself fails

---

## 3. Fan-Out / Fan-In

Process N items concurrently using `go_step`. Each concurrent step gets a
deterministic step ID assigned before spawning, so replay is safe regardless of
task scheduling order.

### When to use

- Batch processing (resize images, send notifications, run validations).
- Any situation where items are independent and can execute in parallel.

### Example

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct BatchInput {
    urls: Vec<String>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct FetchResult {
    url: String,
    status: u16,
}

async fn fetch_all(wf_ctx: WorkflowContext, input: BatchInput) -> Result<Vec<FetchResult>> {
    let config = StepConfig {
        retries: RetryConfig {
            max_retries: 3,
            base_interval_ms: 100,
            max_interval_ms: 30_000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    // Fan-out: spawn one go_step per URL
    let mut handles = Vec::with_capacity(input.urls.len());
    for (i, url) in input.urls.iter().enumerate() {
        let u = url.clone();
        let handle = wf_ctx.go_step(
            &format!("fetch_{i}"),
            &config,
            move || {
                let u = u.clone();
                async move {
                    // call HTTP endpoint ...
                    Ok::<FetchResult, DuradxError>(FetchResult {
                        url: u,
                        status: 200,
                    })
                }
            },
        )?;
        handles.push(handle);
    }

    // Fan-in: collect all results
    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        results.push(handle.await_result().await?);
    }

    Ok(results)
}
```

For very large batches, chunk the work to limit concurrency and avoid
overwhelming downstream services:

```rust
let chunk_size = 10;
let mut all_results = Vec::new();

for chunk in input.urls.chunks(chunk_size) {
    let mut handles = Vec::new();
    for (i, url) in chunk.iter().enumerate() {
        let u = url.clone();
        handles.push(wf_ctx.go_step(
            &format!("fetch_{}", all_results.len() + i),
            &config,
            move || {
                let u = u.clone();
                async move {
                    Ok::<FetchResult, DuradxError>(FetchResult {
                        url: u,
                        status: 200,
                    })
                }
            },
        )?);
    }
    for handle in handles {
        all_results.push(handle.await_result().await?);
    }
}
```

### Pitfalls

- **Non-unique step names.** If you use the URL itself as the step name and
  the same URL appears twice, you get a checkpoint collision. Use an index or a
  hash to guarantee uniqueness.
- **Unbounded parallelism.** Spawning 10,000 `go_step` calls at once can
  exhaust database connections and memory. Chunk large batches.
- **Error handling.** A single failed `await_result()` propagates the error
  and stops collecting subsequent results. If you need partial results, wrap
  each `await_result()` in a match and collect both successes and failures.

### Related

- [Steps reference](../steps.md#go_step) -- `go_step` and `StepHandle` API
- [Queues & Scaling guide](06-queues-and-scaling.md) -- concurrency limits

---

## 4. Scheduled Workflows

Register a workflow to run on a cron schedule. Missed executions (e.g., the
process was down) are automatically fired on the next startup.

### When to use

- Nightly batch jobs, periodic data syncs, cleanup tasks.
- Any recurring job that needs durability and retry guarantees.

### Example

```rust
use duradx::prelude::*;
use duradx::context::DuradxContext;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;

async fn daily_cleanup(wf_ctx: WorkflowContext, _input: String) -> Result<u64> {
    let config = StepConfig {
        retries: RetryConfig {
            max_retries: 3,
            base_interval_ms: 100,
            max_interval_ms: 30_000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    let deleted: u64 = wf_ctx.run_as_step(
        "delete_expired_sessions",
        &config,
        || async {
            // DELETE FROM sessions WHERE expires_at < NOW() ...
            Ok::<u64, DuradxError>(42)
        },
    ).await?;

    wf_ctx.run_as_step(
        "vacuum_orphaned_files",
        &config,
        || async {
            // remove files with no DB reference ...
            Ok::<(), DuradxError>(())
        },
    ).await?;

    Ok(deleted)
}

async fn setup(ctx: &DuradxContext) {
    // Register the workflow
    ctx.register_workflow("daily_cleanup", daily_cleanup, 50, None);

    // Schedule it: every day at 08:00 UTC
    ctx.schedule_workflow("daily_cleanup", "0 8 * * *").await;
}
```

### Pitfalls

- **Overlapping executions.** If a scheduled workflow is still running when
  the next fire time arrives, a new instance is enqueued independently. There
  is no built-in "skip if running" mechanism. Use deduplication IDs or
  application-level locking if you need single-instance semantics.
- **Sub-minute resolution.** The scheduler's minimum interval is 1 minute.
  For sub-minute polling, use a workflow with a durable `sleep` loop instead.
- **Schedule before launch.** `schedule_workflow` must be called before
  `ctx.launch()`. Scheduling after launch has no effect.

### Related

- [Scheduler reference](../scheduler.md) -- cron expression format and missed execution behavior
- [Operations guide](../operations.md) -- monitoring scheduled workflows

---

## 5. Long-Running Workflows

Workflows that span days or weeks, waiting for external events or sleeping
between phases. DuraDX's durable `sleep` and `recv` make this safe across
restarts and deployments.

### When to use

- Approval chains that wait for human decisions.
- Multi-day onboarding sequences with timed reminders.
- Polling an external system until a condition is met.

### Example

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;
use std::time::Duration;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct TrialInput {
    user_id: String,
    plan: String,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct UpgradeSignal {
    new_plan: String,
}

async fn trial_workflow(wf_ctx: WorkflowContext, input: TrialInput) -> Result<String> {
    let config = StepConfig {
        retries: RetryConfig {
            max_retries: 3,
            base_interval_ms: 100,
            max_interval_ms: 30_000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    // Step 1 — activate the trial
    wf_ctx.run_as_step(
        "activate_trial",
        &config,
        || {
            let uid = input.user_id.clone();
            async move {
                // call billing service to start trial ...
                tracing::info!(user_id = %uid, "trial activated");
                Ok::<(), DuradxError>(())
            }
        },
    ).await?;

    // Durable sleep for 7 days.
    // If the process restarts after 3 days, it sleeps only the remaining 4 days.
    wf_ctx.sleep(Duration::from_secs(7 * 24 * 3600)).await?;

    // Step 2 — send a reminder before trial ends
    wf_ctx.run_as_step(
        "send_reminder",
        &config,
        || {
            let uid = input.user_id.clone();
            async move {
                // send "your trial ends in 7 days" email ...
                tracing::info!(user_id = %uid, "reminder sent");
                Ok::<(), DuradxError>(())
            }
        },
    ).await?;

    // Wait up to 7 more days for the user to upgrade.
    // An external process calls `client.send(workflow_id, signal, "upgrade")`
    // when the user clicks "Upgrade" in the UI.
    let upgrade: Option<UpgradeSignal> = wf_ctx.recv(
        "upgrade",
        Some(Duration::from_secs(7 * 24 * 3600)),
    ).await?;

    match upgrade {
        Some(signal) => {
            wf_ctx.run_as_step(
                "activate_paid_plan",
                &config,
                || {
                    let plan = signal.new_plan.clone();
                    async move {
                        // switch to paid plan ...
                        Ok::<String, DuradxError>(format!("upgraded_to_{plan}"))
                    }
                },
            ).await
        }
        None => {
            wf_ctx.run_as_step(
                "deactivate_trial",
                &config,
                || {
                    let uid = input.user_id.clone();
                    async move {
                        // deactivate the account ...
                        Ok::<String, DuradxError>(format!("deactivated_{uid}"))
                    }
                },
            ).await
        }
    }
}
```

### Pitfalls

- **Using `tokio::time::sleep` instead of `wf_ctx.sleep`.** A bare tokio
  sleep is not durable. If the process restarts, the sleep starts over from
  zero. Always use the workflow context's sleep.
- **Indefinite waits without a timeout.** Every `recv` should have a
  meaningful timeout. A workflow waiting forever cannot be garbage-collected
  and will accumulate recovery attempts if the process restarts repeatedly.
- **Deploying code changes during long waits.** If the step sequence changes
  between the start and resumption of a long-running workflow, you get
  `UnexpectedStep`. Use [patching](../workflows.md#patching) to safely
  migrate in-flight workflows.

### Related

- [Communication reference](../communication.md) -- `sleep`, `recv`, `send` API details
- [Human-in-the-Loop guide](03-human-in-the-loop.md) -- approval gates and external signals
- [Recovery reference](../recovery.md) -- how long-running workflows survive restarts

---

## 6. Sub-Workflows

Compose large workflows from smaller, reusable workflows. The parent waits for
the child to complete and checkpoints the result as a durable step.

### When to use

- Reusing a workflow (e.g., "send notification") across multiple parent workflows.
- Breaking a complex workflow into independently testable units.
- Running a child workflow on a different queue with its own concurrency limits.

### Example

```rust
use duradx::prelude::*;
use duradx::workflow::{WorkflowContext, SubWorkflowConfig};
use duradx::error::DuradxError;

// ---------- Child workflow ----------

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct NotifyInput {
    channel: String,
    message: String,
}

async fn send_notification(wf_ctx: WorkflowContext, input: NotifyInput) -> Result<String> {
    let config = StepConfig {
        retries: RetryConfig {
            max_retries: 3,
            base_interval_ms: 100,
            max_interval_ms: 30_000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    wf_ctx.run_as_step(
        "deliver",
        &config,
        || {
            let ch = input.channel.clone();
            let msg = input.message.clone();
            async move {
                // call Slack / email / SMS provider ...
                Ok::<String, DuradxError>(format!("sent_to_{ch}: {msg}"))
            }
        },
    ).await
}

// ---------- Parent workflow ----------

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct OrderCompleteInput {
    order_id: String,
    customer_email: String,
}

async fn order_complete(wf_ctx: WorkflowContext, input: OrderCompleteInput) -> Result<String> {
    let config = StepConfig {
        retries: RetryConfig {
            max_retries: 3,
            base_interval_ms: 100,
            max_interval_ms: 30_000,
            backoff_factor: 2.0,
        },
        ..Default::default()
    };

    // Step 1 — finalize the order
    wf_ctx.run_as_step(
        "finalize_order",
        &config,
        || {
            let oid = input.order_id.clone();
            async move {
                Ok::<String, DuradxError>(format!("finalized_{oid}"))
            }
        },
    ).await?;

    // Step 2 — run the notification as a sub-workflow (option A: run_subworkflow)
    let notify_input = NotifyInput {
        channel: "email".into(),
        message: format!("Order {} is complete!", input.order_id),
    };
    let sub_config = SubWorkflowConfig {
        workflow_name: "send_notification".to_string(),
        input: serde_json::to_string(&notify_input)?,
        options: vec![WorkflowOption::WithQueue("notifications".into())],
    };
    let notification_result: String = wf_ctx.run_subworkflow(&sub_config).await?;

    // Step 3 — or use run_workflow for more control (option B)
    let sms_input = serde_json::to_string(&NotifyInput {
        channel: "sms".into(),
        message: format!("Order {} shipped!", input.order_id),
    })?;
    let child_handle = wf_ctx.run_workflow(
        "send_notification",
        &sms_input,
        vec![WorkflowOption::WithWorkflowID(
            format!("sms-{}", input.order_id),
        )],
    ).await?;
    let _sms_result = child_handle.get_result_raw().await?;

    Ok(notification_result)
}
```

### Pitfalls

- **Circular dependencies.** Workflow A calling workflow B which calls
  workflow A creates a deadlock. DuraDX does not detect circular sub-workflow
  chains at registration time; you must avoid them by design.
- **Forgetting to register the child.** Both parent and child workflows must
  be registered before `launch()`. A missing registration causes a runtime
  error when the parent tries to invoke the child.
- **`run_workflow` vs `run_subworkflow`.** `run_subworkflow` wraps the child
  invocation as a single durable step and automatically awaits the result.
  `run_workflow` gives you a handle for more control (e.g., fire-and-forget)
  but you must await the result yourself and manage checkpointing.

### Related

- [Workflows reference](../workflows.md#child-workflows) -- `run_subworkflow` and `run_workflow` API
- [Queues & Scaling guide](06-queues-and-scaling.md) -- putting child workflows on dedicated queues

---

## 7. DAG Workflows

DAG (Directed Acyclic Graph) workflows execute nodes in topological order with
bounded parallelism. Nodes without dependencies start immediately; nodes with
dependencies wait until all predecessors complete.

### When to use

- ETL pipelines where extraction steps are independent but the load step
  depends on all extractions.
- CI/CD pipelines with parallel build stages.
- Any workflow where the dependency graph is more complex than a linear chain.

### Programmatic Example (Rust)

```rust
use duradx::prelude::*;
use duradx::context::DuradxContext;
use duradx::dag::{DagWorkflow, DagNode, FailurePolicy};

fn register_etl_dag(ctx: &DuradxContext) -> Result<()> {
    let dag = DagWorkflow {
        name: "etl_pipeline".to_string(),
        nodes: vec![
            // Two extraction nodes with no dependencies — run in parallel
            DagNode {
                id: "extract_orders".to_string(),
                deps: vec![],
                handler_name: "http".to_string(),
                config: serde_json::json!({
                    "method": "GET",
                    "url": "https://api.example.com/orders?date=${input.date}"
                }),
                on_failure: FailurePolicy::FailFast,
                max_concurrency: None,
                retry: Some(serde_json::json!({
                    "max_retries": 3,
                    "base_interval_ms": 100,
                    "max_interval_ms": 30000,
                    "backoff_factor": 2.0
                })),
                timeout_ms: Some(60_000),
            },
            DagNode {
                id: "extract_payments".to_string(),
                deps: vec![],
                handler_name: "http".to_string(),
                config: serde_json::json!({
                    "method": "GET",
                    "url": "https://api.example.com/payments?date=${input.date}"
                }),
                on_failure: FailurePolicy::FailFast,
                max_concurrency: None,
                retry: Some(serde_json::json!({
                    "max_retries": 3,
                    "base_interval_ms": 100,
                    "max_interval_ms": 30000,
                    "backoff_factor": 2.0
                })),
                timeout_ms: Some(60_000),
            },
            // Transform depends on both extractions
            DagNode {
                id: "transform".to_string(),
                deps: vec![
                    "extract_orders".to_string(),
                    "extract_payments".to_string(),
                ],
                handler_name: "transform".to_string(),
                config: serde_json::json!({
                    "expression": "merge(steps.extract_orders.output, steps.extract_payments.output)"
                }),
                on_failure: FailurePolicy::FailFast,
                max_concurrency: None,
                retry: None,
                timeout_ms: None,
            },
            // Load depends on transform
            DagNode {
                id: "load".to_string(),
                deps: vec!["transform".to_string()],
                handler_name: "http".to_string(),
                config: serde_json::json!({
                    "method": "POST",
                    "url": "https://warehouse.example.com/load",
                    "body": "${steps.transform.output}"
                }),
                on_failure: FailurePolicy::FailFast,
                max_concurrency: None,
                retry: Some(serde_json::json!({
                    "max_retries": 3,
                    "base_interval_ms": 100,
                    "max_interval_ms": 30000,
                    "backoff_factor": 2.0
                })),
                timeout_ms: Some(120_000),
            },
        ],
        max_parallel: 8,
    };

    ctx.register_dag_workflow(dag, 50)?;
    Ok(())
}
```

### Declarative Example (YAML)

The same pipeline defined in YAML. Load it with `WorkflowLoader::load_file`
and register it via `DeclarativeWorkflowEngine::register_workflow`.

```yaml
name: etl_pipeline
type: dag
max_parallel: 8

nodes:
  - id: extract_orders
    type: http
    config:
      method: GET
      url: "https://api.example.com/orders?date=${input.date}"
    retry:
      max_retries: 3
      base_interval_ms: 100
      max_interval_ms: 30000
      backoff_factor: 2.0
    timeout_ms: 60000

  - id: extract_payments
    type: http
    config:
      method: GET
      url: "https://api.example.com/payments?date=${input.date}"
    retry:
      max_retries: 3
      base_interval_ms: 100
      max_interval_ms: 30000
      backoff_factor: 2.0
    timeout_ms: 60000

  - id: transform
    type: transform
    depends_on: [extract_orders, extract_payments]
    config:
      expression: "merge(steps.extract_orders.output, steps.extract_payments.output)"

  - id: load
    type: http
    depends_on: [transform]
    config:
      method: POST
      url: "https://warehouse.example.com/load"
      body: "${steps.transform.output}"
    retry:
      max_retries: 3
      base_interval_ms: 100
      max_interval_ms: 30000
      backoff_factor: 2.0
    timeout_ms: 120000
```

Register and optionally schedule the DAG:

```rust
let engine = DeclarativeWorkflowEngine::new();
let def = WorkflowLoader::load_file("workflows/etl_pipeline.yaml")?;
engine.register_workflow(&ctx, def)?;

// Run daily at 03:00 UTC
ctx.schedule_workflow("etl_pipeline", "0 3 * * *").await;
```

### Execution graph

```
extract_orders ────┐
                   ├── transform ── load
extract_payments ──┘
```

Nodes `extract_orders` and `extract_payments` have no dependencies and start
immediately in parallel. `transform` waits for both, then `load` runs last.

### Failure policies

| Policy | Behavior |
|--------|----------|
| `FailFast` (default) | First node failure cancels in-flight siblings and fails the workflow. |
| `Continue` | Sibling nodes keep running. Only nodes that depend on the failed node are skipped. |

Use `Continue` when partial results are acceptable (e.g., an analytics pipeline
where one data source failing should not block the others).

### Pitfalls

- **Cycles.** The DAG is validated at registration time using Kahn's algorithm.
  A cycle causes a registration error, not a runtime error.
- **Duplicate node IDs.** Each node `id` must be unique within the DAG.
  Duplicates cause a validation error.
- **Missing dependency references.** If a node's `depends_on` references a
  non-existent node ID, registration fails with a validation error.
- **Over-parallelism.** The default `max_parallel` is 64. For DAGs with many
  independent nodes that make external calls, set a lower value to avoid
  overwhelming downstream services.

### Related

- [DAG Workflows reference](../dag-workflows.md) -- full API reference and dynamic step expansion
- [Declarative Workflows reference](../declarative-workflows.md) -- YAML/JSON format and built-in step types
- [Patterns reference](../patterns.md#data-pipeline-etl) -- ETL example using declarative parallel steps

---

## Pattern Comparison

| Pattern | Parallelism | Durability | Complexity | Best for |
|---------|------------|------------|------------|----------|
| Sequential | None | Per-step checkpoint | Low | Simple pipelines |
| Saga | None | Per-step + compensation | Medium | Distributed transactions |
| Fan-out/fan-in | Within workflow | Per-step checkpoint | Medium | Batch processing |
| Scheduled | None | Cron + per-step | Low | Recurring jobs |
| Long-running | None | Sleep + recv durable | Medium | Multi-day processes |
| Sub-workflows | Across workflows | Independent checkpoints | Medium | Composition and reuse |
| DAG | Topological | Per-node checkpoint | High | Complex dependency graphs |

---

## Next Steps

- [Human-in-the-Loop](03-human-in-the-loop.md) -- approval gates and external signals
- [Error Handling](04-error-handling.md) -- retries, dead letter queues, determinism rules
- [Queues & Scaling](06-queues-and-scaling.md) -- concurrency control and multi-tenant isolation
