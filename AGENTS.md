# AGENTS.md — DuraDX

## Project

DuraDX is a durable workflow library for Rust with multi-database support.
Every step inside a workflow is checkpointed. Process crashes, restarts, or redeploys are handled automatically — workflows resume from the last completed step.

Repository: `duradx-oss/duradx`
Language: Rust (edition 2021, MSRV 1.75)
Runtime: tokio (multi-threaded)
Databases: PostgreSQL 14+, CockroachDB, SQLite, RocksDB, FoundationDB
License: MIT

## Architecture

```
DuradxContext (runtime handle)
  ├── SystemDatabase (multi-backend facade)
  │     ├── DatabaseBackend trait + implementations (Postgres, CockroachDB, SQLite, RocksDB, FDB)
  │     ├── migrations (14 versions, embedded, auto-run on startup)
  │     ├── NotificationHub (LISTEN/NOTIFY for Postgres, polling for others)
  │     └── queries/ (workflow, operation, queue, notification, stream, sleep, patch,
  │                    events, worker, lease, permissions)
  ├── WorkflowRegistry (name -> fn map, registered before launch)
  ├── DAG Scheduler (topological execution, bounded parallelism, failure policies)
  ├── Dynamic Expansion (replay-safe expand_steps, checkpointed suffix lists)
  ├── QueueRunner (per-queue polling, semaphore concurrency, backpressure)
  ├── Scheduler (cron-based, fires on _duradx_internal queue)
  ├── AdminServer (axum HTTP, 20+ endpoints incl. /state, /events, /streams, /workers)
  ├── Conductor (optional WebSocket client to DuraDX Conductor)
  ├── DeclarativeWorkflowEngine (YAML/JSON, 10 handlers: http, transform, condition,
  │     sleep, log, parallel, loop, workflow, llm, tool)
  ├── Security (ApiAuth bearer token middleware, RBAC workflow permissions)
  ├── Worker Registry + Step Leases (distributed worker management)
  ├── Observability (workflow event log, structured tracing)
  └── Recovery (startup scan for PENDING workflows, recursive child cancellation)
```

## Source Layout

```
src/
  lib.rs                Public API, prelude
  config.rs             Config / ProcessedConfig (incl. api_auth, shard_count, shard_id)
  context.rs            DuradxContext — runtime handle (incl. register_dag_workflow)
  workflow.rs           Workflow engine, registration, SubWorkflowConfig, run_subworkflow
  step.rs               Step execution, retries, concurrent steps, path-based step IDs
  communication.rs      send/recv messages, set_event/get_event, durable sleep
  stream.rs             Durable streams, StepOutputStream, step_stream()
  queue.rs              WorkflowQueue (incl. max_depth backpressure), QueueRunner
  debouncer.rs          Debounce rapid workflow invocations
  recovery.rs           Startup recovery, cancel (recursive child propagation), resume, fork
  scheduler.rs          Cron-based workflow scheduling
  client.rs             External client (no runtime needed)
  admin.rs              HTTP admin server (axum) — 20+ endpoints incl. /state, /events, /streams, /workers, /send
  conductor.rs          Conductor WebSocket client
  serialization.rs      JSON/base64 wire format
  error.rs              DuradxError (incl. QueueFull), Result type alias
  dag/
    mod.rs              DagWorkflow, DagNode, FailurePolicy, validation (cycle/dup/missing dep)
    scheduler.rs        Topological DAG execution with bounded parallelism
    expand.rs           Dynamic step expansion (replay-safe, checkpointed suffixes)
  declarative/
    mod.rs              Declarative workflow public API
    definition.rs       WorkflowDefinition, StepDefinition (incl. workflow queue/timeout)
    engine.rs           DeclarativeWorkflowEngine (10 built-in handlers)
    loader.rs           YAML/JSON file loader
    validator.rs        Definition validation
    expression.rs       Expression evaluation (${...} syntax)
    handlers/
      http.rs           HTTP step handler
      transform.rs      Data transform step handler
      condition.rs      Conditional branching step handler
      sleep.rs          Durable sleep step handler
      log.rs            Logging step handler
      parallel.rs       Parallel branches step handler
      loop.rs           Loop/iteration step handler
      workflow.rs       Sub-workflow step handler (with timeout_ms, queue)
      llm.rs            LLM step handler (OpenAI, Anthropic, Ollama, custom)
      tool.rs           Tool/shell step handler (with timeout, sandboxing)
  worker/
    mod.rs              WorkerConfig type
    registry.rs         Worker registration re-exports
    lease.rs            Step lease re-exports
  security/
    mod.rs              ApiAuth enum (None, BearerToken)
    auth.rs             Axum bearer token middleware
    rbac.rs             RBAC permissions (set/check/list/delete on workflow_permissions)
  observability/
    mod.rs              Module exports
    events.rs           Workflow event log re-exports
  db/
    mod.rs              SystemDatabase facade
    pool.rs             Connection pool, retry, identifier sanitization
    backend.rs          DatabaseBackend trait and BackendKind enum
    migrations.rs       Embedded SQL migrations (14 versions)
    listener.rs         PostgreSQL LISTEN/NOTIFY, in-process channels
    backends/
      postgres.rs cockroachdb.rs sqlite.rs rocksdb_backend.rs foundationdb_backend.rs
    queries/
      mod.rs            Query module re-exports
      workflow.rs       Workflow CRUD, status updates, listing
      operation.rs      Step checkpoint read/write (dual integer + text step IDs)
      queue.rs          Enqueue, dequeue, priority, rate-limit, depth tracking
      notification.rs   send/recv, set_event/get_event
      stream.rs         Stream write/read/close
      sleep.rs          Durable sleep checkpointing
      patch.rs          Workflow patching queries
      events.rs         Workflow event log (record/list)
      worker.rs         Worker registry (register/heartbeat/deregister/list)
      lease.rs          Step leases (acquire/renew/release/expire)
      permissions.rs    RBAC permissions re-exports
  bin/
    duradx.rs           CLI binary
    dev_server.rs       Development server with sample workflows
tests/                  Integration tests (require DURADX_TEST_DATABASE_URL)
docs/                   Documentation (22 files)
duradx-console/         SvelteKit web UI for monitoring
examples/               Example app and declarative workflow files
```

## Key Types

| Type | Location | Purpose |
|------|----------|---------|
| `DuradxContext` | `src/context.rs` | Runtime handle. Create, register workflows/queues, launch, shutdown. |
| `WorkflowContext` | `src/workflow.rs` | Passed to workflow fns. Provides steps, communication, streams, sleep. |
| `Config` | `src/config.rs` | User-facing configuration. |
| `ProcessedConfig` | `src/config.rs` | Validated/resolved config used internally. |
| `DuradxError` | `src/error.rs` | Unified error enum (Database, Serialization, Workflow, Step, ...). |
| `WorkflowHandle` | `src/workflow.rs` | Handle to a running workflow. `get_result().await` to wait. |
| `WorkflowQueue` | `src/queue.rs` | Queue config builder (concurrency, rate limit, priority, partition). |
| `QueueRunner` | `src/queue.rs` | Owns polling loops, dequeues and dispatches workflows. |
| `Client` / `ClientConfig` | `src/client.rs` | External client — connect to DB without runtime. |
| `SystemDatabase` | `src/db/mod.rs` | Multi-backend database facade. All queries go through this. |
| `DatabaseBackend` | `src/db/backend.rs` | Trait for pluggable database backends. |
| `DeclarativeWorkflowEngine` | `src/declarative/engine.rs` | Executes YAML/JSON workflow definitions. |
| `AdminServer` | `src/admin.rs` | Axum HTTP server for health, recovery, queue metadata. |
| `DagWorkflow` / `DagNode` | `src/dag/mod.rs` | DAG workflow definition with topological validation. |
| `FailurePolicy` | `src/dag/mod.rs` | Per-node failure policy (FailFast, Continue). |
| `SubWorkflowConfig` | `src/workflow.rs` | Config for child workflows (timeout, retry, queue). |
| `StepOutputStream` | `src/stream.rs` | Scoped stream for step output streaming. |
| `WorkerConfig` | `src/worker/mod.rs` | Distributed worker configuration. |
| `ApiAuth` | `src/security/mod.rs` | API authentication config (None, BearerToken). |

## Environment Variables

| Variable | Purpose |
|----------|---------|
| `DURADX_DATABASE_URL` | PostgreSQL connection string |
| `DURADX_TEST_DATABASE_URL` | PostgreSQL URL for integration tests |
| `DURADX_SYSTEM_DATABASE_URL` | CLI: system database URL override |
| `DURADX__APPVERSION` | Override application version tag |
| `DURADX__VMID` | Override executor VM identifier |
| `DURADX_ADMIN_PORT` | Admin server port (default: 3001) |

## Database Schema

Default schema name: `duradx`. All tables created under this schema.

Core tables: `workflow_status` (incl. workflow_type, dag_definition, shard_id),
`operation_outputs` (incl. step_id_text), `notifications`, `workflow_events`,
`workflow_inputs`, `workflow_queue`, `workflow_stream`, `scheduler_state`,
`application_versions`, `duradx_migrations`.

v2 tables (migration 14): `worker_registry`, `step_leases`, `workflow_events_log`,
`workflow_permissions`, `queue_depth`.

Triggers: `duradx_notifications_trigger`, `duradx_workflow_events_trigger`.
Channels: `duradx_notifications_channel`, `duradx_workflow_events_channel`.

## Admin API Routes

| Method | Path | Purpose |
|--------|------|---------|
| GET | `/duradx-healthz` | Health check |
| POST | `/duradx-workflow-recovery` | Trigger workflow recovery |
| GET | `/deactivate` | Deactivate this executor |
| GET | `/duradx-workflow-queues-metadata` | List registered queues with metadata |
| POST | `/duradx-garbage-collect` | Garbage collect (stub) |
| POST | `/duradx-global-timeout` | Cancel workflows before cutoff |
| POST | `/workflows` | List workflows with filters |
| GET | `/workflows/{id}` | Get single workflow |
| GET | `/workflows/{id}/steps` | List workflow steps |
| POST | `/workflows/{id}/cancel` | Cancel a workflow |
| POST | `/workflows/{id}/resume` | Resume a workflow |
| POST | `/workflows/{id}/fork` | Fork a workflow |
| POST | `/queues` | List queued workflows |
| POST | `/enqueue` | Enqueue a workflow for deferred execution |
| POST | `/workflow/run` | Run inline declarative workflow |
| GET | `/workflow/run/{id}` | Poll inline run status |
| GET | `/workflows/{id}/state` | Workflow state with progress info |
| GET | `/workflows/{id}/events` | Workflow event log |
| GET | `/workflows/{id}/streams/{key}` | Step output stream entries |
| POST | `/workflows/{id}/send` | Send event to running workflow |
| GET | `/workers` | List registered workers |

## Internal Constants

| Constant | Value | Location |
|----------|-------|----------|
| `DURADX_INTERNAL_QUEUE_NAME` | `_duradx_internal` | `src/queue.rs` |
| `DURADX_NULL_TOPIC` | `""` | `src/db/mod.rs` |
| `DURADX_STREAM_CLOSED_SENTINEL` | sentinel value | `src/db/queries/stream.rs` |
| `DURADX_MIGRATION_TABLE` | `duradx_migrations` | `src/db/migrations.rs` |

Wire protocol function prefixes use `DURADX.` (e.g. `DURADX.sleep`, `DURADX.send`, `DURADX.cancelWorkflow`).
Nil marker: `__DURADX_NIL`.
Patch prefix: `DURADX.patch-`.

## Dependencies

Runtime: tokio, tokio-util, axum, tower-http, tokio-tungstenite, futures-util
Database: sqlx (postgres, sqlite, chrono, uuid, json)
Serialization: serde, serde_json, serde_yaml, base64
Utilities: uuid, chrono, tracing, thiserror, sha2, cron, dashmap, rand, clap, bollard, anyhow, urlencoding, reqwest
Optional backends: rocksdb (feature: rocksdb), foundationdb (feature: foundationdb)
Dev: tokio-test, tempfile

## Conventions

- All async code runs on tokio multi-threaded runtime.
- Workflows must be registered before `DuradxContext::launch()`.
- Steps are checkpointed — on replay, stored results are returned without re-execution.
- Queue polling uses exponential backoff with jitter on serialization/lock errors.
- Recovery runs automatically on `launch()` for PENDING workflows matching executor ID.
- Config defaults: schema `"duradx"`, executor_id `"local"`, admin port 3001.
- Vietnamese text in code must use proper UTF-8 with diacritics.
- Integration tests require `DURADX_TEST_DATABASE_URL` env var; they skip gracefully if unset.
- CLI binary: `cargo run --bin duradx -- <command>`.

## Documentation

Full docs in `docs/` (22 files): architecture, configuration, backends, workflows, steps,
communication, streams, queues, recovery, scheduler, declarative-workflows, client, admin-api,
cli, error-handling, ai-integration-guide, console, development, deployment,
dag-workflows, workers, security, observability.

## Contributing

- Focus on core functionality first, then optimize later.
- Keep it minimal and efficient — avoid over-engineering.
- Prioritize readability and maintainability.
- Test thoroughly but avoid excessive test cases that add little value.

---

Built by [DuraDX Contributors](https://github.com/duradx-oss)