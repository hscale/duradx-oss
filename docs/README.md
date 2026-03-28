# DuraDX

Durable workflow engine for Rust. Use it as an embedded library or run it as a standalone server. Write workflows as ordinary async Rust functions or define them declaratively in YAML/JSON — every step is checkpointed to the database. If your process crashes, restarts, or is redeployed, workflows resume from the last completed step. No work is lost, no step is executed twice.

DuraDX is an open source project by [DuraDX Contributors](https://netadx.ai).

## Backends

DuraDX supports multiple storage backends via Cargo features:

| Backend | Feature Flag | URL Scheme | Notes |
|---------|-------------|------------|-------|
| **PostgreSQL** | `postgres` (default) | `postgres://` | Production-grade. Full feature support including LISTEN/NOTIFY. |
| **CockroachDB** | `cockroachdb` | `cockroachdb://` | Postgres wire protocol. Distributed SQL. No LISTEN/NOTIFY (polling fallback). |
| **SQLite** | `sqlite` | `sqlite://` or `sqlite::memory:` | Embedded, zero-config. Ideal for local dev and testing. |
| **RocksDB** | `rocksdb` | `rocksdb://` | Embedded key-value store. High throughput, no server required. |
| **FoundationDB** | `foundationdb` | `fdb://` | Distributed key-value store. Requires FDB C client installed. |

Enable a backend in `Cargo.toml`:

```toml
[dependencies]
duradx = { version = "0.1", features = ["rocksdb"] }
```

Or use multiple backends in the same binary:

```toml
duradx = { version = "0.1", features = ["postgres", "rocksdb", "sqlite"] }
```

The backend is selected automatically from the `database_url` scheme at runtime.

## Key Concepts

**Workflow** — An async function registered with DuraDX. The unit of durable execution. Each workflow has a unique ID, a status (Pending, Executing, Success, Error, Cancelled), and checkpointed state in the database.

**Step** — An atomic unit of work inside a workflow. Steps are checkpointed: on first execution the result is written to the database; on replay the stored result is returned without re-executing. Steps support configurable retries with exponential backoff.

**DuradxContext** — The runtime handle. Create one at startup, register workflows and queues, then call `launch()`. It manages the connection pool, recovery, queue polling, scheduling, and the admin server.

**WorkflowContext** — Passed to every workflow function. Provides step execution (`run_as_step`, `go_step`, `select_step`), inter-workflow communication (`send`, `recv`, `set_event`, `get_event`), durable streams, and sleep.

**System Database** — Tables under a configurable schema (default `duradx`) that store workflow status, step outputs, notifications, events, queue state, and stream data. Migrations run automatically on startup.

**Client** — An external handle that connects directly to the system database without running the DuraDX runtime. Use it from CLIs, side-processes, or external services to enqueue workflows, query status, and read streams.

**DAG Workflow** — A workflow defined as a directed acyclic graph of steps with explicit dependency edges. Steps without dependencies run concurrently. DAG workflows use path-based step IDs (`step_id_text`) instead of an integer counter, enabling parallel branches.

**Dynamic Expansion** — A DAG step can emit new child steps at runtime. The scheduler merges them into the running graph so downstream dependents wait for the expanded steps to complete before proceeding.

**Worker** — A registered process that pulls and executes workflow steps. Workers announce themselves in the `worker_registry` table and acquire step leases to guarantee exclusive execution.

**Step Lease** — A time-limited lock on a step acquired by a worker. If the worker crashes or fails to renew the lease, another worker can reclaim the step. Tracked in the `step_leases` table.

## Quickstart

Add the dependency:

```toml
[dependencies]
duradx = { version = "0.1" }
tokio = { version = "1", features = ["full"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
```

Minimal example:

```rust
use duradx::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    // 1. Configure — use any supported database URL
    let config = Config::new("my-app", "postgres://postgres:password@localhost:5432/mydb");
    // Or SQLite for local dev:
    // let config = Config::new("my-app", "sqlite://duradx.db");

    // 2. Create context
    let ctx = DuradxContext::new(config).await?;

    // 3. Register a workflow
    ctx.register_workflow(
        "my_workflow",
        |wf_ctx, input: String| async move {
            let result: String = wf_ctx.run_as_step(
                None,
                |_step_ctx| async move {
                    Ok(format!("processed: {input}"))
                },
            ).await?;
            Ok(result)
        },
        50,
        None,
    );

    // 4. Launch (starts recovery, queue polling, admin server, etc.)
    ctx.launch().await?;

    // 5. Run a workflow (or use DAG workflows for parallel step graphs — see dag-workflows.md)
    let handle = ctx.run_workflow(
        "my_workflow",
        &serde_json::to_string("hello")?,
        vec![],
    ).await?;

    // 6. Get the result
    let status = handle.get_result().await?;
    println!("Output: {:?}", status.output);

    ctx.shutdown().await;
    Ok(())
}
```

## Project Structure

```
src/
  lib.rs              Public API and prelude
  config.rs           Config / ProcessedConfig
  context.rs          DuradxContext (runtime handle)
  workflow.rs         Workflow engine, registration, execution, handles
  step.rs             Step execution, retries, concurrent steps
  communication.rs    send/recv, set_event/get_event, durable sleep
  stream.rs           Durable append-only streams
  queue.rs            Workflow queues with flow control
  debouncer.rs        Debounce rapid workflow invocations
  recovery.rs         Startup recovery, cancel, resume, fork
  scheduler.rs        Cron-based workflow scheduling
  client.rs           External client (no runtime needed)
  admin.rs            HTTP admin server (axum)
  conductor.rs        Conductor WebSocket client
  serialization.rs    JSON/base64 wire format
  error.rs            Unified error types
  db/
    mod.rs            SystemDatabase handle
    pool.rs           Connection pool setup and retry
    migrations.rs     Embedded SQL migrations
    backend.rs        DatabaseBackend trait and BackendKind enum
    backends/
      postgres.rs       PostgreSQL backend
      cockroachdb.rs    CockroachDB backend
      sqlite.rs         SQLite backend
      rocksdb_backend.rs  RocksDB backend
      foundationdb_backend.rs  FoundationDB backend
    queries/          SQL query implementations (postgres/cockroachdb/sqlite)
  declarative/
    engine.rs         DeclarativeWorkflowEngine
    definition.rs     WorkflowDefinition, StepDefinition
    loader.rs         YAML/JSON file loader
    validator.rs      Definition validation
    expression.rs     Expression evaluation (${...} syntax)
    handler.rs        StepHandler trait
    handlers/         Step type handlers (http, log, transform, condition, loop, parallel, sleep, workflow, llm, tool)
  dag/
    mod.rs            DagWorkflow, DagNode, FailurePolicy
    scheduler.rs      Topological scheduling with bounded parallelism
    expand.rs         Dynamic step expansion
  worker/
    mod.rs            WorkerConfig
    registry.rs       Worker registration and health
    lease.rs          Step lease management
  security/
    auth.rs           API authentication middleware
    rbac.rs           Role-based access control
  observability/
    events.rs         Workflow event logging
  bin/
    duradx.rs         CLI tool
    dev_server.rs     Development server with sample workflows
```

## Documentation

| Document | Description |
|----------|-------------|
| [Architecture](architecture.md) | System design, checkpoint model, database schema, backend internals |
| [Configuration](configuration.md) | Config fields, environment variables, defaults, backend selection |
| [Backends](backends.md) | Backend comparison, setup guides, feature matrix |
| [Workflows](workflows.md) | Registration, execution, handles, status types |
| [Steps](steps.md) | Step execution, retries, concurrent steps |
| [Communication](communication.md) | send/recv, events, durable sleep |
| [Streams](streams.md) | Durable append-only streams |
| [Queues](queues.md) | Flow control, rate limiting, priority, partitioning |
| [Recovery](recovery.md) | Startup recovery, cancel, resume, fork |
| [Scheduler](scheduler.md) | Cron-based workflow scheduling |
| [DAG Workflows](dag-workflows.md) | DAG definitions, parallel steps, dynamic expansion, path-based step IDs |
| [Declarative Workflows](declarative-workflows.md) | YAML/JSON workflow definitions (sequential + DAG), expression syntax, step types |
| [Client](client.md) | External client for enqueue/monitor/control |
| [Workers](workers.md) | Worker registration, step leases, task pulling |
| [Security](security.md) | API authentication modes, middleware configuration |
| [Observability](observability.md) | Metrics, tracing, workflow event logging |
| [Admin API](admin-api.md) | HTTP admin endpoints reference |
| [CLI](cli.md) | Command-line tool reference |
| [Error Handling](error-handling.md) | Error types and retry semantics |
| [AI Integration Guide](ai-integration-guide.md) | Complete guide for AI agents integrating DuraDX |
| [Patterns & Recipes](patterns.md) | Real-world patterns: saga, fan-out, approval gates, ETL pipelines |
| [Operations Guide](operations.md) | Production ops: monitoring, scaling, DR, troubleshooting, runbooks |
| [Console](console.md) | DuraDX Console UI |
| [Development](development.md) | Local development setup, env vars, test database, console dev server |
| [Deployment](deployment.md) | Production deployment to localhost:3001 — PM2, nginx, DB, DNS, smoke tests |
| **[Best Practices](best-practices/README.md)** | **Comprehensive guide: project setup, patterns, human-in-the-loop, testing, scaling, AI workflows** |

## Requirements

- Rust 1.75+ (stable)
- tokio async runtime
- **PostgreSQL backend**: PostgreSQL 14+ (or CockroachDB)
- **SQLite backend**: no external dependency
- **RocksDB backend**: no external dependency (compiled from source via `librocksdb-sys`)
- **FoundationDB backend**: FoundationDB 7.1+ C client library (`libfdb_c`) installed on the system

## License

MIT — built by [DuraDX Contributors](https://netadx.ai)