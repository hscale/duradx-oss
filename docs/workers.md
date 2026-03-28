# Distributed Workers

Reference for distributed worker pools, step leasing, and capability-based routing in DuraDX.

## Overview

DuraDX supports distributed worker pools for scaling workflow execution across multiple processes or machines. Workers register with the system, acquire leases on steps, and send heartbeats to maintain their leases.

Key components:

- **Worker Registry** — tracks connected workers, their capabilities, and health.
- **Step Leases** — prevent duplicate step execution across workers.
- **Heartbeat** — workers periodically renew leases; expired leases are reassigned.
- **Capability Routing** — match steps to workers based on declared capabilities.

## Worker Configuration

```rust
use duradx::worker::WorkerConfig;
use std::time::Duration;

let config = WorkerConfig {
    worker_id: "worker-1".to_string(),
    worker_type: "llm".to_string(),
    capabilities: vec!["gpu".to_string(), "cuda".to_string()],
    max_concurrency: 4,
    heartbeat_interval: Duration::from_secs(10),
    lease_duration: Duration::from_secs(60),
};
```

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `worker_id` | String | required | Unique worker identifier. |
| `worker_type` | String | required | Worker category (e.g., "llm", "build", "browser", "general"). |
| `capabilities` | Vec\<String\> | [] | Declared capabilities (e.g., "gpu", "docker", "network"). |
| `max_concurrency` | usize | 1 | Maximum concurrent steps this worker can handle. |
| `heartbeat_interval` | Duration | 10s | How often the worker sends heartbeats. |
| `lease_duration` | Duration | 60s | How long a step lease is valid before expiry. |

## Worker Registration

Workers register via the system database:

```rust
use duradx::db::queries::worker::RegisterWorkerInput;

ctx.system_db().register_worker(&RegisterWorkerInput {
    worker_id: "worker-1".to_string(),
    worker_type: "llm".to_string(),
    capabilities: serde_json::to_string(&vec!["gpu"]).unwrap(),
    max_concurrency: 4,
}).await?;
```

Registration is idempotent — re-registering updates the existing record.

## Heartbeat

Workers must periodically send heartbeats to indicate they are alive:

```rust
ctx.system_db().heartbeat_worker("worker-1").await?;
```

If a worker fails to heartbeat within the `lease_duration`, its step leases expire and can be acquired by other workers.

## Step Leasing

Before executing a step, a worker acquires a lease:

```rust
use duradx::db::queries::lease::AcquireLeaseInput;

let acquired = ctx.system_db().acquire_lease(&AcquireLeaseInput {
    workflow_uuid: "wf-123".to_string(),
    step_id: "generate_backend".to_string(),
    worker_id: "worker-1".to_string(),
    expires_at: now_ms + 60_000,
}).await?;

if acquired {
    // Execute the step
    // ...
    // Release on completion
    ctx.system_db().release_lease("wf-123", "generate_backend").await?;
} else {
    // Another worker already has this lease
}
```

### Lease Lifecycle

1. Worker calls `acquire_lease` — INSERT into `step_leases` (returns false on conflict).
2. Worker periodically calls `renew_lease` — extends `expires_at`.
3. On completion, worker calls `release_lease` — sets status to 'completed'.
4. If worker dies, the lease reaper sets expired leases to 'expired' status.

### Lease Expiry

Run the lease reaper periodically to expire abandoned leases:

```rust
let expired_count = ctx.system_db().expire_leases().await?;
```

This updates all active leases where `expires_at < now()` to status 'expired'.

## Listing Workers

### Admin API

```
GET /workers
```

Returns a JSON array of all registered workers:

```json
[
  {
    "worker_id": "worker-1",
    "worker_type": "llm",
    "capabilities": "[\"gpu\"]",
    "last_heartbeat": 1710000000000,
    "status": "active",
    "current_load": 2,
    "max_concurrency": 4
  }
]
```

### Programmatic

```rust
let workers = ctx.system_db().list_workers().await?;
```

## Database Tables

### worker_registry

| Column | Type | Description |
|--------|------|-------------|
| `worker_id` | TEXT PK | Unique worker identifier. |
| `worker_type` | TEXT | Worker category. |
| `capabilities` | TEXT | JSON array of capability strings. |
| `last_heartbeat` | BIGINT | Last heartbeat timestamp (epoch ms). |
| `status` | TEXT | active, draining, dead. |
| `current_load` | INTEGER | Current number of active steps. |
| `max_concurrency` | INTEGER | Maximum concurrent steps. |
| `metadata` | TEXT | Optional JSON metadata. |
| `registered_at` | BIGINT | Registration timestamp. |

### step_leases

| Column | Type | Description |
|--------|------|-------------|
| `workflow_uuid` | TEXT | Workflow ID. |
| `step_id` | TEXT | Step ID (text-based for DAG nodes). |
| `worker_id` | TEXT | Worker holding the lease. |
| `leased_at` | BIGINT | When the lease was acquired. |
| `expires_at` | BIGINT | When the lease expires. |
| `renewed_at` | BIGINT | Last renewal timestamp. |
| `status` | TEXT | active, completed, expired. |

Primary key: `(workflow_uuid, step_id)`.

## Related

- [DAG Workflows](dag-workflows.md) — DAG execution model that workers can participate in
- [Architecture](architecture.md) — system design overview
- [Admin API](admin-api.md) — GET /workers endpoint
- [Configuration](configuration.md) — runtime settings
