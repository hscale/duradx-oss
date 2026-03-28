# Patterns & Recipes

Practical patterns for building production applications with DuraDX. Each recipe
includes complete code that you can adapt to your domain.

## When to Use Which Pattern

| Situation | Pattern | Key API |
|---|---|---|
| HTTP request triggers background work | [Web Handler + Async Workflow](#web-handler--async-workflow) | `Client::enqueue`, `WorkflowOption::WithQueue` |
| Multi-step transaction with rollback | [Saga / Compensating Transactions](#saga-pattern-compensating-transactions) | `run_as_step`, manual compensation chain |
| Process N items concurrently | [Fan-Out / Fan-In](#fan-out--fan-in) | `go_step`, `StepHandle::await_result` |
| Workflow waits for human decision | [Human-in-the-Loop](#human-in-the-loop-approval) | `recv`, `Client::send` |
| Nightly / periodic batch job | [Scheduled Batch Processing](#scheduled-batch-processing) | `schedule_workflow`, `StepConfig::with_name` |
| ETL with parallel extraction | [Data Pipeline (ETL)](#data-pipeline-etl) | Declarative YAML with `parallel` steps |
| Report progress to external observer | [Long-Running with Progress](#long-running-workflow-with-progress) | `write_stream`, `Client::read_stream_async` |
| Transient failures in external calls | [Retry Strategies](#retry-strategies) | `StepConfig::with_max_retries`, `fork_workflow` |
| Multi-tenant SaaS workloads | [Multi-Tenant Queue Isolation](#multi-tenant-queue-isolation) | `WorkflowQueue::with_partition_queue` |
| External service enqueues work | [External Service Integration](#external-service-integration) | `Client::enqueue`, `Client::list_workflows` |
| Clean process termination | [Graceful Shutdown](#graceful-shutdown) | `shutdown_with_timeout` |
| Change step logic for running workflows | [Version Migration](#version-migration-with-patching) | `patch`, `deprecate_patch` |

---

## Web Handler + Async Workflow

An Axum handler accepts a request, enqueues a workflow, and returns the workflow
ID immediately. The client polls a status endpoint until the workflow completes.

```rust
use axum::{extract::State, Json, routing::{get, post}};
use duradx::prelude::*;
use duradx::client::{Client, ClientConfig};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

#[derive(Clone)]
struct AppState {
    client: Arc<Client>,
}

#[derive(Deserialize)]
struct CreateReportRequest {
    account_id: String,
    date_range: String,
}

#[derive(Serialize)]
struct CreateReportResponse {
    workflow_id: String,
}

#[derive(Serialize)]
struct StatusResponse {
    workflow_id: String,
    status: String,
    output: Option<String>,
}

async fn create_report(
    State(state): State<AppState>,
    Json(req): Json<CreateReportRequest>,
) -> Json<CreateReportResponse> {
    let input = serde_json::to_value(&req).unwrap();
    let handle = state.client
        .enqueue("reports", "generate_report", input, &[])
        .await
        .expect("enqueue failed");

    Json(CreateReportResponse {
        workflow_id: handle.get_workflow_id().to_string(),
    })
}

async fn get_status(
    State(state): State<AppState>,
    axum::extract::Path(wf_id): axum::extract::Path<String>,
) -> Json<StatusResponse> {
    let workflows = state.client
        .list_workflows(&[
            with_list_workflow_ids(vec![wf_id.clone()]),
            with_list_load_output(true),
        ])
        .await
        .unwrap();

    let status = workflows.first().map(|w| StatusResponse {
        workflow_id: w.id.clone(),
        status: w.status.clone(),
        output: w.output.clone(),
    }).unwrap_or(StatusResponse {
        workflow_id: wf_id,
        status: "NOT_FOUND".into(),
        output: None,
    });

    Json(status)
}

// In main():
// let client = Client::new(ClientConfig::new(db_url)).await.unwrap();
// let state = AppState { client: Arc::new(client) };
// let app = axum::Router::new()
//     .route("/reports", post(create_report))
//     .route("/reports/:id/status", get(get_status))
//     .with_state(state);
```

---

## Saga Pattern (Compensating Transactions)

When a multi-step workflow fails partway through, earlier side effects must be
undone. Each step records enough context to run its compensating action.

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

async fn order_saga(ctx: WorkflowContext, input: OrderInput) -> Result<String> {
    // Step 1: Charge payment
    let charge_id = ctx.run_as_step(
        "charge_payment",
        &StepConfig::new().with_max_retries(3).with_base_interval_ms(1000),
        || {
            let amount = input.amount_cents;
            let oid = input.order_id.clone();
            async move {
                // call payment provider ...
                Ok::<String, DuradxError>(format!("ch_{oid}"))
            }
        },
    ).await?;

    // Step 2: Reserve inventory — if this fails, refund the charge
    let reservation_id = match ctx.run_as_step(
        "reserve_inventory",
        &StepConfig::default(),
        || {
            let oid = input.order_id.clone();
            async move {
                // call inventory service ...
                Ok::<String, DuradxError>(format!("res_{oid}"))
            }
        },
    ).await {
        Ok(id) => id,
        Err(e) => {
            // Compensate: refund the charge
            ctx.run_as_step("refund_payment", &StepConfig::default(), || {
                let cid = charge_id.clone();
                async move {
                    // call payment provider to refund ...
                    tracing::info!(charge_id = %cid, "payment refunded");
                    Ok::<(), DuradxError>(())
                }
            }).await?;
            return Err(e);
        }
    };

    // Step 3: Ship order — if this fails, release inventory + refund
    match ctx.run_as_step(
        "ship_order",
        &StepConfig::default(),
        || {
            let addr = input.address.clone();
            async move {
                // call shipping API ...
                Ok::<String, DuradxError>(format!("trk_{}", &addr[..3]))
            }
        },
    ).await {
        Ok(tracking_id) => Ok(tracking_id),
        Err(e) => {
            // Compensate: release inventory
            ctx.run_as_step("release_inventory", &StepConfig::default(), || {
                let rid = reservation_id.clone();
                async move {
                    tracing::info!(reservation_id = %rid, "inventory released");
                    Ok::<(), DuradxError>(())
                }
            }).await?;
            // Compensate: refund payment
            ctx.run_as_step("refund_payment_after_ship_fail", &StepConfig::default(), || {
                let cid = charge_id.clone();
                async move {
                    tracing::info!(charge_id = %cid, "payment refunded");
                    Ok::<(), DuradxError>(())
                }
            }).await?;
            Err(e)
        }
    }
}
```

Each compensation step is itself a durable step -- if the process crashes during
compensation, recovery replays already-completed compensations from their
checkpoints and continues with the remaining ones.

---

## Fan-Out / Fan-In

Process N items concurrently using `go_step`. Each concurrent step gets a
deterministic step ID assigned before spawning, so replay is safe regardless of
task scheduling order.

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct BatchInput {
    image_urls: Vec<String>,
}

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct ThumbnailResult {
    url: String,
    thumbnail_path: String,
}

async fn generate_thumbnails(
    ctx: WorkflowContext,
    input: BatchInput,
) -> Result<Vec<ThumbnailResult>> {
    // Fan-out: spawn one go_step per image
    let mut handles = Vec::with_capacity(input.image_urls.len());
    for url in &input.image_urls {
        let u = url.clone();
        let handle = ctx.go_step(
            &format!("resize_{}", u),
            StepConfig::new().with_max_retries(2),
            move || {
                let u = u.clone();
                async move {
                    // call image processing service ...
                    Ok::<ThumbnailResult, DuradxError>(ThumbnailResult {
                        url: u.clone(),
                        thumbnail_path: format!("/thumbs/{}.webp", u.split('/').last().unwrap_or("img")),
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

For very large batches, chunk the work to limit concurrency:

```rust
for chunk in input.image_urls.chunks(10) {
    let mut handles = Vec::new();
    for url in chunk {
        handles.push(ctx.go_step(/* ... */)?);
    }
    for handle in handles {
        results.push(handle.await_result().await?);
    }
}
```

---

## Human-in-the-Loop Approval

A workflow reaches a decision point and waits for an external human to approve
or reject. The approval comes via `Client::send` from a web handler, CLI, or
any process with database access.

**Workflow side:**

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;
use std::time::Duration;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct ExpenseReport { id: String, amount_cents: u64, submitter: String }

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct ApprovalDecision { approved: bool, reviewer: String }

async fn expense_approval(ctx: WorkflowContext, report: ExpenseReport) -> Result<String> {
    // Step 1: Validate the expense report
    ctx.run_as_step("validate", &StepConfig::default(), || {
        let amt = report.amount_cents;
        async move {
            if amt == 0 { return Err(DuradxError::StepExecution("zero amount".into())); }
            Ok::<(), DuradxError>(())
        }
    }).await?;

    // Step 2: Publish workflow ID so the approver UI knows where to send the decision.
    // set_event makes the workflow ID discoverable by key.
    ctx.set_event("awaiting_approval", true).await?;

    // Step 3: Wait up to 7 days for a human decision via recv().
    let decision: Option<ApprovalDecision> = ctx
        .recv("approval", Duration::from_secs(7 * 24 * 3600))
        .await?;

    match decision {
        Some(d) if d.approved => {
            ctx.run_as_step("process_payment", &StepConfig::default(), || {
                let id = report.id.clone();
                async move {
                    // reimburse the submitter ...
                    Ok::<String, DuradxError>(format!("paid_{id}"))
                }
            }).await
        }
        Some(_) => Ok("rejected".into()),
        None => Ok("expired_no_response".into()),
    }
}
```

**External trigger (approval web handler):**

```rust
use duradx::client::{Client, ClientConfig};

async fn approve_expense(client: &Client, workflow_id: &str, reviewer: &str) {
    let decision = ApprovalDecision { approved: true, reviewer: reviewer.into() };
    client.send(workflow_id, decision, "approval").await.unwrap();
}
```

The `recv` call is durable: if the process restarts while waiting, the workflow
resumes and waits only for the remaining time until the 7-day deadline.

### Declarative (YAML) Approach

The same pattern is available as a built-in `approval` step type in declarative workflows — no Rust code needed:

```yaml
name: expense_approval
description: Submit expense report for manager approval

steps:
  - name: validate
    type: condition
    config:
      condition: "${input.amount_cents > 0}"
      then:
        - name: ok
          type: log
          config:
            message: "Expense report ${input.id} validated"
      else:
        - name: reject_zero
          type: log
          config:
            level: error
            message: "Zero amount expense rejected"

  - name: manager_review
    type: approval
    config:
      message: "Approve expense report ${input.id} for $${input.amount_cents / 100}?"
      topic: "expense_approval"
      timeout_seconds: 604800  # 7 days

  - name: process_decision
    type: condition
    config:
      condition: "${steps.manager_review.output.status == 'approved'}"
      then:
        - name: reimburse
          type: http
          config:
            method: POST
            url: "https://api.example.com/payments"
            body:
              employee: "${input.submitter}"
              amount: "${input.amount_cents}"
      else:
        - name: log_outcome
          type: log
          config:
            message: "Expense ${input.id}: ${steps.manager_review.output.status}"
```

Send the approval from any client:

```bash
curl -X POST https://duradx.example.com/api/workflows/{workflow_id}/notify \
  -d '{"topic": "expense_approval", "message": {"approved": true, "reviewer": "manager@co.com"}}'
```

The `approval` step output (`${steps.manager_review.output}`) contains `status` ("approved", "rejected", or "timeout"), `message`, `topic`, and the full `response` payload.

---

## Scheduled Batch Processing

Register a workflow to run on a cron schedule. Each item processed within the
batch uses a named step so that recovery after a crash skips already-completed
items.

```rust
use duradx::prelude::*;
use duradx::context::DuradxContext;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;

async fn nightly_sync(ctx: WorkflowContext, _input: ()) -> Result<()> {
    // Fetch the list of accounts to sync
    let accounts: Vec<String> = ctx.run_as_step(
        "fetch_accounts",
        &StepConfig::default(),
        || async {
            // query the accounts table ...
            Ok::<Vec<String>, DuradxError>(vec!["acct-1".into(), "acct-2".into(), "acct-3".into()])
        },
    ).await?;

    // Process each account as a named step.
    // On recovery, completed accounts are replayed from checkpoint.
    for (i, account_id) in accounts.iter().enumerate() {
        let aid = account_id.clone();
        ctx.run_as_step(
            &format!("sync_account_{i}"),
            &StepConfig::new().with_name(&format!("sync:{aid}")).with_max_retries(2),
            || {
                let aid = aid.clone();
                async move {
                    // call external CRM API for this account ...
                    tracing::info!(account_id = %aid, "synced");
                    Ok::<(), DuradxError>(())
                }
            },
        ).await?;
    }

    Ok(())
}

async fn setup(ctx: &DuradxContext) {
    ctx.register_workflow("nightly_sync", nightly_sync, 3, None);

    // Run every day at 02:00 UTC (7-field cron: sec min hour dom month dow year)
    ctx.schedule_workflow("nightly_sync", "0 0 2 * * * *").await;
}
```

---

## Data Pipeline (ETL)

For ETL workflows, the declarative YAML format lets you define parallel
extraction steps without writing Rust. The engine handles checkpointing,
retries, and step ordering automatically.

```yaml
name: daily_sales_etl
description: Extract from 3 sources, transform, load to warehouse
max_retries: 2

steps:
  # Parallel extraction from multiple sources
  - name: extract
    type: parallel
    config:
      steps:
        - name: extract_postgres
          type: http
          config:
            method: POST
            url: "https://etl.internal/extract/postgres"
            body:
              table: "orders"
              date: "${input.date}"
          retry:
            max_retries: 3
            base_interval_ms: 5000

        - name: extract_api
          type: http
          config:
            method: POST
            url: "https://etl.internal/extract/stripe"
            body:
              date: "${input.date}"
          retry:
            max_retries: 3
            base_interval_ms: 5000

  # Transform uses outputs from both extractors
  - name: transform
    type: http
    config:
      method: POST
      url: "https://etl.internal/transform"
      body:
        postgres_path: "${steps.extract.extract_postgres.output_path}"
        api_path: "${steps.extract.extract_api.output_path}"
    timeout_ms: 600000

  # Load to warehouse
  - name: load
    type: http
    config:
      method: POST
      url: "https://etl.internal/load"
      body:
        transformed_path: "${steps.transform.output_path}"
        target_table: "analytics.fct_daily_sales"
    retry:
      max_retries: 2
      base_interval_ms: 10000
```

Load and schedule from Rust:

```rust
ctx.load_declarative_workflow("workflows/daily_sales_etl.yaml")?;
ctx.schedule_workflow("daily_sales_etl", "0 0 3 * * * *").await;
```

---

## Long-Running Workflow with Progress

Use durable streams to report progress from a workflow. An external observer
reads the stream in real time via `Client::read_stream_async`.

**Workflow side:**

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;

#[derive(serde::Serialize, serde::Deserialize, Clone)]
struct ProgressUpdate {
    pct: u32,
    message: String,
}

async fn data_migration(ctx: WorkflowContext, _input: ()) -> Result<String> {
    let total_tables = 20u32;

    for i in 0..total_tables {
        // Each table migration is a durable step
        ctx.run_as_step(
            &format!("migrate_table_{i}"),
            &StepConfig::default(),
            || async move {
                // migrate table i ...
                Ok::<(), DuradxError>(())
            },
        ).await?;

        // Report progress via durable stream
        let update = ProgressUpdate {
            pct: ((i + 1) * 100) / total_tables,
            message: format!("migrated table {}/{}", i + 1, total_tables),
        };
        ctx.write_stream("progress", update).await?;
    }

    ctx.close_stream("progress").await?;
    Ok("migration_complete".into())
}
```

**Observer side (e.g., a web handler or CLI):**

```rust
use duradx::client::{Client, ClientConfig};

async fn watch_progress(client: &Client, workflow_id: &str) {
    let mut rx = client.read_stream_async::<ProgressUpdate>(workflow_id, "progress");

    while let Some(item) = rx.recv().await {
        if item.closed {
            println!("stream closed — migration complete");
            break;
        }
        if let Some(update) = item.value {
            println!("{}% — {}", update.pct, update.message);
        }
        if let Some(err) = item.error {
            eprintln!("stream error: {err}");
            break;
        }
    }
}
```

Each `write_stream` is a durable step -- if the process restarts, already-written
entries are not duplicated.

---

## Retry Strategies

DuraDX offers three levels of retry. Choose based on the failure mode:

| Strategy | Scope | When to Use |
|---|---|---|
| **Step retries** (`StepConfig::with_max_retries`) | Single step | Transient errors in external calls (HTTP 503, timeouts) |
| **Workflow recovery** (automatic on restart) | Entire workflow | Process crash, OOM, node failure |
| **Fork from failure** (`fork_workflow`) | New workflow from checkpoint | Bug fix deployed, need to re-run from a specific step |

### Step retries (exponential backoff)

```rust
let config = StepConfig::new()
    .with_max_retries(5)
    .with_base_interval_ms(200)      // first retry after 200ms
    .with_max_interval_ms(30_000)    // cap at 30s
    .with_backoff_factor(2.0);       // 200ms, 400ms, 800ms, 1600ms, 3200ms

ctx.run_as_step("call_api", &config, || async {
    // HTTP call that might fail transiently
    Ok::<_, DuradxError>(response)
}).await?;
```

### Workflow recovery

Recovery is automatic. When a DuraDX executor starts, it scans for PENDING
workflows that were assigned to it and re-executes them. Steps that already
completed are replayed from their checkpoints (no re-execution). Configure the
maximum recovery attempts in `Config`:

```rust
let mut config = Config::new("my-app", db_url);
config.max_recovery_attempts = 10;  // default: 50
```

After exhausting recovery attempts, the workflow status becomes
`MAX_RECOVERY_ATTEMPTS_EXCEEDED`. Resume it manually:

```rust
ctx.resume_workflow("wf-abc-123").await?;
```

### Fork from failure

After deploying a bug fix, fork from the last successful step:

```rust
use duradx::prelude::*;

let handle = ctx.fork_workflow(ForkWorkflowParams {
    source_workflow_id: "wf-original-id".into(),
    start_from_step: 5,  // re-run from step 5 onward
    ..Default::default()
}).await?;
// The new workflow reuses steps 1-4 from the source and re-executes 5+.
```

### Decision matrix

```
Is the failure in a single external call?
  YES -> StepConfig::with_max_retries(N)
  NO  -> Did the whole process crash?
           YES -> Automatic workflow recovery handles it
           NO  -> Is new code deployed to fix the bug?
                    YES -> fork_workflow from the last good step
                    NO  -> resume_workflow to retry from scratch
```

---

## Multi-Tenant Queue Isolation

Use partitioned queues to isolate tenant workloads. Each tenant gets its own
partition with independent concurrency and rate limiting, preventing one noisy
tenant from starving others.

```rust
use duradx::prelude::*;
use duradx::context::DuradxContext;
use std::time::Duration;

fn setup_tenant_queues(ctx: &DuradxContext) {
    // Single queue with partition-based isolation
    let tenant_queue = WorkflowQueue::new("tenant-jobs")
        .with_partition_queue()           // enable partition mode
        .with_worker_concurrency(20)      // 20 concurrent across all tenants
        .with_global_concurrency(100)     // 100 globally across all workers
        .with_rate_limit(QueueRateLimiter {
            limit: 50,
            period: Duration::from_secs(60),  // 50 workflows per minute per partition
        });

    ctx.register_queue(tenant_queue);
}

// Enqueue with tenant isolation:
async fn enqueue_tenant_job(ctx: &DuradxContext, tenant_id: &str) -> Result<()> {
    let input = encode(&serde_json::json!({"tenant": tenant_id}))?;
    ctx.run_workflow(
        "process_tenant_data",
        Some(input),
        &[
            WorkflowOption::WithQueue("tenant-jobs".into()),
            WorkflowOption::WithQueuePartitionKey(tenant_id.into()),
        ],
    ).await?;
    Ok(())
}
```

Each partition key (tenant ID) gets independent rate limiting and ordering.
Priority can further differentiate within a partition:

```rust
WorkflowOption::WithPriority(1),  // lower number = higher priority
```

---

## External Service Integration

Use `Client` from any process that has database access -- web servers, CLI tools,
cron jobs -- to enqueue work and monitor results without running an executor.

```rust
use duradx::prelude::*;
use duradx::client::{Client, ClientConfig, with_enqueue_priority, with_enqueue_deduplication_id};
use std::time::Duration;

async fn integration_example() -> Result<()> {
    let client = Client::new(ClientConfig::new("postgres://localhost/duradx")).await?;

    // Enqueue a workflow with deduplication
    let handle = client.enqueue(
        "reports",
        "generate_monthly_report",
        serde_json::json!({"month": "2026-03"}),
        &[
            with_enqueue_deduplication_id("report-2026-03"),
            with_enqueue_priority(1),
        ],
    ).await?;

    let wf_id = handle.get_workflow_id().to_string();
    println!("enqueued: {wf_id}");

    // Poll until complete
    loop {
        let statuses = client.list_workflows(&[
            with_list_workflow_ids(vec![wf_id.clone()]),
            with_list_load_output(true),
        ]).await?;

        if let Some(wf) = statuses.first() {
            match wf.status.as_str() {
                "SUCCESS" => {
                    println!("done: {:?}", wf.output);
                    break;
                }
                "ERROR" | "CANCELLED" => {
                    eprintln!("failed: {:?}", wf.error);
                    break;
                }
                _ => tokio::time::sleep(Duration::from_secs(2)).await,
            }
        }
    }

    // Inspect step history
    let steps = client.get_workflow_steps(&wf_id).await?;
    for step in &steps {
        println!("  step {}: {} ({:?})", step.function_id, step.function_name, step.error);
    }

    client.shutdown(Duration::from_secs(5)).await;
    Ok(())
}
```

---

## Graceful Shutdown

Handle SIGTERM properly so in-flight workflows can complete or checkpoint before
the process exits. Workflows that are interrupted mid-step will be recovered
automatically on the next startup.

```rust
use duradx::prelude::*;
use duradx::context::DuradxContext;
use std::time::Duration;

#[tokio::main]
async fn main() {
    let config = Config::new("my-service", std::env::var("DATABASE_URL").unwrap());
    let ctx = DuradxContext::new(config).await.unwrap();

    // Register workflows ...
    ctx.register_workflow("my_workflow", my_workflow, 3, None);

    ctx.launch().await.unwrap();

    // Wait for SIGTERM or SIGINT
    let shutdown_signal = async {
        let mut sigterm = tokio::signal::unix::signal(
            tokio::signal::unix::SignalKind::terminate()
        ).unwrap();
        let ctrl_c = tokio::signal::ctrl_c();
        tokio::select! {
            _ = sigterm.recv() => tracing::info!("received SIGTERM"),
            _ = ctrl_c => tracing::info!("received SIGINT"),
        }
    };

    shutdown_signal.await;

    // Give in-flight workflows 15 seconds to finish their current step.
    // After timeout, the cancellation token fires and workflows stop at
    // the next checkpoint boundary.
    ctx.shutdown_with_timeout(Duration::from_secs(15)).await;
    tracing::info!("shutdown complete");
}
```

The `shutdown_with_timeout` method:
1. Fires the cancellation token (all `recv`, `sleep`, and queue polling loops stop).
2. Waits up to the timeout for background tasks (queue runner, notification listener) to finish.
3. Closes the database connection pool.

Any workflows that were mid-step when the timeout fires will be recovered on
the next startup by the automatic recovery scan.

---

## Version Migration with Patching

When you need to change the step sequence of a workflow that has in-flight
executions, use `patch` and `deprecate_patch` to safely branch between old and
new code paths. Requires `enable_patching: true` in `Config`.

### Adding a new step to existing workflows

```rust
use duradx::prelude::*;
use duradx::workflow::WorkflowContext;
use duradx::error::DuradxError;

async fn order_workflow(ctx: WorkflowContext, input: OrderInput) -> Result<String> {
    let validated = ctx.run_as_step("validate", &StepConfig::default(), || {
        async { Ok::<bool, DuradxError>(true) }
    }).await?;

    // Patch: add fraud check for new executions.
    // - New workflows: patch() returns true -> run the fraud check.
    // - Old in-flight workflows (started before this deploy): patch()
    //   returns false -> skip the fraud check, preserving step order.
    let is_new = ctx.patch("add-fraud-check-v1").await?;
    if is_new {
        ctx.run_as_step("fraud_check", &StepConfig::default(), || {
            async { Ok::<bool, DuradxError>(true) }
        }).await?;
    }

    let result = ctx.run_as_step("charge", &StepConfig::default(), || {
        async { Ok::<String, DuradxError>("charged".into()) }
    }).await?;

    Ok(result)
}
```

### Removing an old patch

Once all workflows started before the patch deploy have completed, deprecate
the patch so the branching code can be cleaned up:

```rust
async fn order_workflow_v3(ctx: WorkflowContext, input: OrderInput) -> Result<String> {
    let validated = ctx.run_as_step("validate", &StepConfig::default(), || {
        async { Ok::<bool, DuradxError>(true) }
    }).await?;

    // This was formerly a patch() call. Now all workflows use the new path,
    // but old workflows may still have the patch marker in their checkpoint
    // history. deprecate_patch() skips over it during replay.
    ctx.deprecate_patch("add-fraud-check-v1").await?;

    // Fraud check is now unconditional
    ctx.run_as_step("fraud_check", &StepConfig::default(), || {
        async { Ok::<bool, DuradxError>(true) }
    }).await?;

    let result = ctx.run_as_step("charge", &StepConfig::default(), || {
        async { Ok::<String, DuradxError>("charged".into()) }
    }).await?;

    Ok(result)
}
```

### Migration lifecycle

1. **Deploy with `patch("name")`**: new workflows take the new path; old ones
   continue on the old path.
2. **Wait** until all pre-patch workflows have completed (monitor via
   `list_workflows` with `with_list_app_version`).
3. **Deploy with `deprecate_patch("name")`**: the old patch marker is skipped
   during replay. The new code path is now unconditional.
4. **Clean up**: remove the `deprecate_patch` call entirely once no workflows
   from the patch-era could possibly be recovered.
