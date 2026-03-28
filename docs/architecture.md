# Architecture

System design overview for `duradx-rust`. This document covers the checkpoint model, database schema, recovery guarantees, and component relationships.

## Design Principles

DuraDX is built on one core idea: use a durable database as the single source of truth for workflow state. Every side-effect inside a workflow is wrapped in a checkpoint — the result is written to the database before it is returned to the caller. If the process crashes at any point, workflows resume from the last completed checkpoint.

This gives you:

- **Exactly-once step execution** — completed steps are never re-executed on recovery.
- **At-least-once workflow execution** — every started workflow will eventually complete (or be moved to the dead-letter queue after exceeding max recovery attempts).
- **Pluggable storage** — PostgreSQL, CockroachDB, SQLite, RocksDB, and FoundationDB are all supported. The backend is selected from the `database_url` scheme at startup. No Redis, no message broker, no separate state store.

## Component Overview

```
                    +-------------------+
                    |   Your Rust App   |
                    +--------+----------+
                             |
                    register_workflow / run_workflow
                             |
                    +--------v----------+
                    |   DuradxContext   |
                    |  (runtime handle) |
                    +---+---+---+---+---+
                        |   |   |   |
          +-------------+   |   |   +----------------+
          |                 |   |                    |
    +-----v------+  +------v---v-----+  +-----------v-----------+
    | Workflow    |  | Queue Runner   |  | Recovery / Scheduler  |
    | Engine      |  | (per-queue     |  | (startup scan,        |
    | (execute,   |  |  polling loop) |  |  cron triggers)       |
    | checkpoint) |  +-------+--------+  +-----------+-----------+
    +-----+------+          |                        |
          |                 |                        |
          +----+---+--------+------------------------+
               |   |
    +----------v-+ +----------v----------+
    | DAG        | | Worker Pool          |
    | Scheduler  | | (worker_registry,    |
    | (graph     | |  step_leases,        |
    |  resolve,  | |  task pulling)       |
    |  expand)   | +----------+----------+
    +-----+------+            |
          |                   |
          +--------+----------+
                   |
          +--------v---------+
          |  SystemDatabase   |
          |  (backend facade) |
          +--------+----------+
                   |
          +--------v-------------------------------------------+
          |              DatabaseBackend trait                  |
          +------+------+------+----------+-------------------+
                 |      |      |          |                   |
           Postgres  CockroachDB  SQLite  RocksDB  FoundationDB
```

### DuradxContext

The top-level runtime handle. Created with a `Config`, it:

1. Connects to the configured database backend and runs migrations.
2. Accepts workflow, queue, and schedule registrations.
3. On `launch()`, starts background tasks: recovery scan, queue polling loops, cron scheduler, admin HTTP server, and Conductor WebSocket client (if configured).
4. Exposes `run_workflow()` to start new workflow executions.
5. On `shutdown()`, cancels all background tasks and waits for in-flight workflows.

### Workflow Engine

The execution core. When `run_workflow()` is called:

1. A row is inserted into `workflow_status` with status `PENDING`.
2. The registered workflow function is invoked with a `WorkflowContext`.
3. Inside the workflow, each call to `run_as_step()`, `send()`, `recv()`, `set_event()`, `get_event()`, `sleep()`, `write_stream()`, or `close_stream()` is a **checkpoint operation**.
4. On completion, the workflow status is updated to `SUCCESS` or `ERROR` and the output is stored.

### WorkflowContext

Per-execution state passed to every workflow function. It holds:

- The workflow ID and metadata.
- A step counter (`next_step_id`) that auto-increments with each checkpoint.
- A reference to the `SystemDatabase` for checkpoint reads/writes.
- A `CancellationToken` for cooperative cancellation.

### SystemDatabase

The database facade. Wraps a `DatabaseBackend` implementation and exposes a unified API regardless of which backend is active. Responsibilities:

- Backend selection from `database_url` at startup.
- Embedded migrations (run on startup, backend-specific format).
- Notification delivery: LISTEN/NOTIFY (PostgreSQL) or in-process channels (SQLite, RocksDB, FoundationDB) or polling (CockroachDB).
- All query operations for workflows, steps, queues, notifications, events, and streams.

The `DatabaseBackend` trait in `src/db/backend.rs` defines the contract every backend must implement. Adding a new backend means implementing this trait — no changes to the workflow engine or queue runner are needed.

### Queue Runner

Background tokio tasks (one per registered queue) that:

1. Poll the database for enqueued workflows.
2. Respect concurrency limits (worker-local via semaphore, global via DB query).
3. Apply rate limiting and priority ordering.
4. Execute dequeued workflows through the workflow engine.
5. Use adaptive polling intervals with exponential backoff and scaleback.

### Recovery

On `launch()`, duradx scans for all `PENDING` workflows that match the current executor ID and application version, then re-executes them. Because step outputs are already checkpointed, completed steps return their stored results instantly -- only incomplete steps are actually executed.

### Scheduler

Cron-based scheduling using 7-field cron expressions. Each schedule entry runs in its own tokio task. Workflow IDs are deterministic (`sched-{name}-{time}`) so duplicate fires across restarts are safely deduplicated by the database.

### Admin Server

An optional axum HTTP server (default port 3001) that exposes health checks, workflow listing/inspection, and management operations (cancel, resume, fork, recovery trigger). API authentication is configurable via the `api_auth` config field (see [Configuration](configuration.md)) — options include no auth, static bearer token, or custom authentication middleware.

### Conductor Client

An optional WebSocket client that maintains a persistent connection to the DuraDX Conductor service for distributed recovery coordination, workflow management, and observability.

## Checkpoint Model

Every side-effect inside a workflow follows the same checkpoint pattern:

```
1. Advance step counter: step_id = next_step_id++
2. Check if step was already recorded (replay path):
   - SELECT from operation_outputs WHERE workflow_uuid = ? AND function_id = ?
   - If found: deserialize and return the stored result (skip execution)
3. Execute the side-effect (first-run path)
4. Record the result:
   - INSERT into operation_outputs (workflow_uuid, function_id, output, error)
5. Return the result to the workflow
```

For transactional operations like `send()` and `set_event()`, steps 3 and 4 happen in the same database transaction -- the side-effect (notification insert) and the checkpoint (operation output record) are committed atomically.

This model guarantees:

- **Idempotency** -- replaying a workflow produces the same sequence of results.
- **Determinism** -- the step counter must advance in the same order on every execution. Non-deterministic control flow (e.g., branching on wall-clock time) breaks recovery. Use `sleep()` (durable) and steps for all side-effects.
- **Failure atomicity** -- if the process crashes between step execution and checkpoint recording, the step will be re-executed on recovery (at-most-once is not guaranteed for un-checkpointed work; this is why steps should be idempotent or side-effect-free).

For DAG workflows, checkpoints use a path-based `step_id_text` (e.g. `"stage/step-name"`) instead of the integer `function_id` counter. This allows parallel branches to checkpoint independently without contending over a shared counter. The `operation_outputs` table supports both keying strategies.

## Database Schema

All backends use the same logical schema. The physical representation differs by backend:

- **PostgreSQL / CockroachDB / SQLite** — SQL tables under a configurable schema name (default: `duradx`).
- **RocksDB** — Column families (one per logical table).
- **FoundationDB** — Key namespaces (one per logical table, using tuple-encoded keys).

### Core Tables

| Logical Table | Purpose |
|---------------|---------|
| `workflow_status` | One row per workflow execution. Stores ID, name, status, input/output, timestamps, executor ID, application version, queue assignment, recovery attempts. v2 adds `workflow_type` (standard or DAG), `dag_definition` (JSON graph for DAG workflows), and `shard_id` (partition assignment for multi-shard deployments). |
| `operation_outputs` | Checkpoint storage. One row per completed step. Keyed by `(workflow_uuid, function_id)` or `(workflow_uuid, step_id_text)` for DAG workflows. Stores the serialized output or error. |
| `notifications` | Inter-workflow messages (send/recv). Keyed by `(destination_uuid, topic)`. Consumed on read. |
| `workflow_events` | Key-value events (set_event/get_event). Keyed by `(workflow_uuid, key)`. Persisted until workflow is garbage-collected. |
| `workflow_queue` | Queue membership. Links a workflow to a named queue with optional priority, deduplication ID, and partition key. |
| `scheduler_state` | Tracks the last fire time for each cron schedule to avoid duplicate triggers. |
| `workflow_streams` | Append-only stream entries. Keyed by `(workflow_uuid, seq)`. Includes a closed-sentinel marker. |
| `worker_registry` | Registered workers. Tracks worker ID, heartbeat, capabilities, and status. Workers pull and execute steps. |
| `step_leases` | Time-limited locks on individual steps. A worker acquires a lease before executing; expired leases can be reclaimed by other workers. |
| `workflow_events_log` | Append-only audit log of workflow lifecycle events (created, started, completed, failed, cancelled, etc.). |
| `workflow_permissions` | Access control entries for workflows. Maps principals to permitted operations on specific workflows or workflow names. |
| `queue_depth` | Materialized queue depth counters. Tracks pending/running counts per queue for fast observability queries. |

### Key Indexes (SQL backends)

- `workflow_status` is indexed by `(executor_id, application_version, status)` for efficient recovery scans.
- `workflow_queue` is indexed by `(queue_name, created_at)` for FIFO dequeue ordering and by `(deduplication_id)` for dedup checks.
- `operation_outputs` is indexed by `(workflow_uuid, function_id)` for fast checkpoint lookups.

### Schema Migration

Migrations are embedded in the binary and run automatically on startup via `SystemDatabase::new()`. The migration system tracks applied versions in a `duradx_migrations` table (SQL) or equivalent key prefix (key-value backends). Each migration runs exactly once.

## Serialization

All data stored in any backend uses a JSON-over-base64 wire format:

- Values are serialized to JSON, then base64-encoded.
- `None` / nil values are stored as the sentinel string `__DURADX_NIL`.
- This encoding is consistent across all backends and ensures that workflow checkpoints written by one backend can be read by tooling that understands the wire format (e.g. the CLI, the admin API, and the Conductor).

## Concurrency Model

- duradx runs on the tokio multi-threaded runtime.
- All public types implement `Send + Sync`.
- Shared state (workflow registry, active workflow tracking, queue registry) uses `DashMap` for lock-free concurrent access.
- Per-workflow cancellation uses `tokio_util::CancellationToken`.
- Queue worker concurrency is enforced via `tokio::sync::Semaphore` (local) and database-level checks (global).

## Application Versioning

Each duradx instance is tagged with an application version:

1. **Explicit** -- set via `Config.application_version` or `DURADX__APPVERSION` env var.
2. **Computed** -- SHA-256 hash of the current binary (default if no explicit version).
3. **Patching** -- if `enable_patching` is true and no explicit version, version is set to `PATCHING_ENABLED`.

On recovery, only workflows matching the current application version are recovered. This prevents a new binary from replaying workflows that were started by an incompatible older version.

## Executor Identity

Each process has an executor ID (default: `local`, overridden by `DURADX__VMID` env var or `Config.executor_id`). The executor ID is recorded in `workflow_status` and used to scope recovery scans -- only workflows that were running on this executor are recovered on startup.

## Related

- [Backends](backends.md) — backend comparison, setup guides, and feature matrix
- [Configuration](configuration.md) — all Config fields and environment variables
- [Workflows](workflows.md) — registration, execution, and handles
- [Steps](steps.md) — checkpoint mechanics and retry configuration
- [Recovery](recovery.md) — startup recovery, cancel, resume, fork
- [Error Handling](error-handling.md) — error types and retry semantics