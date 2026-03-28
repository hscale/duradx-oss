# Distributed Workers

Scale DuraDX workflow execution across multiple processes, machines, or container instances. Workers register with the system, acquire exclusive leases on steps, and send heartbeats to maintain liveness. If a worker dies, its leases expire and work is automatically reassigned.

## When to use distributed workers

| Scenario | Single executor | Distributed workers |
|----------|-----------------|---------------------|
| < 50 concurrent workflows | Yes | Overkill |
| CPU-intensive steps (ML, video) | Maybe | Yes — isolate heavy work |
| Multi-machine deployment | No | Yes |
| Capability-based routing (GPU, browser) | No | Yes — match steps to workers |
| Fault isolation per step type | No | Yes — one worker crash doesn't affect others |
| Horizontal auto-scaling | No | Yes — add/remove workers dynamically |

## Architecture

```
┌────────────────────┐     ┌────────────────────┐     ┌────────────────────┐
│  Main Executor     │     │  Worker: LLM        │     │  Worker: Build     │
│  - orchestrates    │     │  - capabilities:    │     │  - capabilities:   │
│  - runs queues     │     │    [gpu, cuda]      │     │    [docker]        │
│  - admin server    │     │  - max_concurrency: │     │  - max_concurrency:│
│                    │     │    4                 │     │    2               │
└──────┬─────────────┘     └──────┬──────────────┘     └──────┬─────────────┘
       │                          │                           │
       └──────────────┬───────────┴───────────────────────────┘
                      │
               ┌──────▼──────┐
               │  PostgreSQL  │
               │  - worker_   │
               │    registry  │
               │  - step_     │
               │    leases    │
               └──────────────┘
```

All workers share the same database. Coordination happens through the `worker_registry` and `step_leases` tables — no message broker needed.

## Quick start

### 1. Configure the worker

```rust
use duradx::worker::WorkerConfig;
use std::time::Duration;

let config = WorkerConfig {
    worker_id: format!("worker-{}", hostname()),    // unique per instance
    worker_type: "general".to_string(),              // category name
    capabilities: vec!["gpu".to_string()],           // what this worker can do
    max_concurrency: 4,                              // max parallel steps
    heartbeat_interval: Duration::from_secs(10),     // liveness signal
    lease_duration: Duration::from_secs(60),         // lease expiry timeout
};
```

### 2. Register with the system

```rust
use duradx::db::queries::worker::RegisterWorkerInput;

ctx.system_db().register_worker(&RegisterWorkerInput {
    worker_id: config.worker_id.clone(),
    worker_type: config.worker_type.clone(),
    capabilities: serde_json::to_string(&config.capabilities)?,
    max_concurrency: config.max_concurrency as i32,
    metadata: Some(serde_json::to_string(&serde_json::json!({
        "hostname": hostname(),
        "pid": std::process::id(),
    }))?),
}).await?;
```

Registration is idempotent — calling it again updates the existing record and resets status to `active`.

### 3. Start the heartbeat loop

```rust
let db = ctx.system_db().clone();
let worker_id = config.worker_id.clone();
let interval = config.heartbeat_interval;

tokio::spawn(async move {
    loop {
        if let Err(e) = db.heartbeat_worker(&worker_id).await {
            tracing::warn!(worker = %worker_id, "heartbeat failed: {e}");
        }
        tokio::time::sleep(interval).await;
    }
});
```

### 4. Pull and execute steps

```rust
use duradx::db::queries::lease::AcquireLeaseInput;

loop {
    // Find work (your routing logic here)
    let pending_step = find_next_step_for_worker(&config).await?;

    let Some(step) = pending_step else {
        tokio::time::sleep(Duration::from_secs(1)).await;
        continue;
    };

    // Acquire exclusive lease
    let now_ms = chrono::Utc::now().timestamp_millis();
    let acquired = ctx.system_db().acquire_lease(&AcquireLeaseInput {
        workflow_uuid: step.workflow_id.clone(),
        step_id: step.step_id.clone(),
        worker_id: config.worker_id.clone(),
        expires_at: now_ms + config.lease_duration.as_millis() as i64,
    }).await?;

    if !acquired {
        // Another worker got it first — skip
        continue;
    }

    // Execute with lease renewal
    let result = execute_with_renewal(
        ctx.system_db(),
        &step,
        &config,
    ).await;

    // Release lease on completion
    ctx.system_db().release_lease(&step.workflow_id, &step.step_id).await?;
}
```

### 5. Renew leases during long-running steps

```rust
async fn execute_with_renewal(
    db: &SystemDatabase,
    step: &StepInfo,
    config: &WorkerConfig,
) -> Result<StepOutput> {
    let renewal_interval = config.lease_duration / 3; // renew at 1/3 of lease time

    let execute_fut = execute_step(step);

    let renew_fut = async {
        loop {
            tokio::time::sleep(renewal_interval).await;
            if let Err(e) = db.renew_lease(
                &step.workflow_id,
                &step.step_id,
                &config.worker_id,
            ).await {
                tracing::warn!("lease renewal failed: {e}");
                break;
            }
        }
    };

    // Race: execute the step while renewing the lease in the background
    tokio::select! {
        result = execute_fut => result,
        _ = renew_fut => Err(anyhow::anyhow!("lease renewal loop exited")),
    }
}
```

### 6. Run the lease reaper (on the main executor)

```rust
// Background task: expire abandoned leases every 30s
tokio::spawn(async move {
    loop {
        match db.expire_leases().await {
            Ok(count) if count > 0 => {
                tracing::info!(expired = count, "Expired abandoned step leases");
            }
            Err(e) => {
                tracing::warn!("Lease expiry check failed: {e}");
            }
            _ => {}
        }
        tokio::time::sleep(Duration::from_secs(30)).await;
    }
});
```

## Step lease lifecycle

```
                    acquire_lease()
                         │
                         ▼
                    ┌─────────┐
          ┌────────│  active  │────────┐
          │        └─────────┘        │
          │             │              │
     renew_lease()      │         [timeout]
     (extends expiry)   │              │
          │             │              ▼
          └─────────────┘        ┌──────────┐
                                 │ expired  │  ← reaper sets this
                                 └──────────┘
                    │
              release_lease()
                    │
                    ▼
              ┌───────────┐
              │ completed │
              └───────────┘
```

| State | Meaning |
|-------|---------|
| `active` | Worker holds the lease and is executing |
| `completed` | Worker finished execution and released |
| `expired` | Worker died or timed out; step can be reassigned |

## Worker status lifecycle

| Status | Meaning | How to set |
|--------|---------|------------|
| `active` | Healthy, accepting work | Set by `register_worker()` |
| `draining` | Finishing current work, no new leases | Manual DB update or future API |
| `dead` | Removed from service | Manual DB update |

Workers automatically become effectively "dead" if they stop sending heartbeats — the lease reaper will expire their leases after `lease_duration`.

## Deployment patterns

### Pattern 1: Specialized worker types

```
Main Executor (orchestrator + admin server)
  └── Queue: default (concurrency: 20)

Worker Pool A: "llm" (3 instances, GPU machines)
  └── Capabilities: [gpu, cuda]
  └── Max concurrency: 4 each

Worker Pool B: "build" (2 instances, Docker-enabled)
  └── Capabilities: [docker, network]
  └── Max concurrency: 2 each
```

### Pattern 2: Homogeneous scaling

```
Main Executor + Worker (same binary, different config)
  └── worker_id: "executor-1"
  └── max_concurrency: 10

Worker 2 (same binary)
  └── worker_id: "executor-2"
  └── max_concurrency: 10

Worker 3 (same binary)
  └── worker_id: "executor-3"
  └── max_concurrency: 10
```

### Pattern 3: Kubernetes with auto-scaling

```yaml
apiVersion: apps/v1
kind: Deployment
metadata:
  name: duradx-worker-llm
spec:
  replicas: 3
  template:
    spec:
      containers:
      - name: worker
        image: duradx-worker:latest
        env:
        - name: WORKER_ID
          valueFrom:
            fieldRef:
              fieldPath: metadata.name  # unique per pod
        - name: WORKER_TYPE
          value: "llm"
        - name: WORKER_CAPABILITIES
          value: '["gpu"]'
        - name: MAX_CONCURRENCY
          value: "4"
        - name: DURADX_DB_URL
          valueFrom:
            secretKeyRef:
              name: duradx-secrets
              key: database-url
        resources:
          limits:
            nvidia.com/gpu: 1
```

## Monitoring workers

### Via admin API

```bash
# List all workers
curl -s https://your-domain.example.com/api/workers | jq

# Check for stale workers (heartbeat > 2 minutes ago)
curl -s https://your-domain.example.com/api/workers | \
  jq --argjson cutoff "$(date -d '2 minutes ago' +%s000)" \
  '[.[] | select(.last_heartbeat < $cutoff)]'
```

### Via console

The Workers page (`/workers`) shows:
- All registered workers with status, heartbeat, load, capabilities
- In single-executor mode: executor info, registered queues, workflow/schedule counts

### Key metrics

| Metric | Warning | Critical |
|--------|---------|----------|
| Worker heartbeat age | > 30s | > 60s (lease_duration) |
| Worker utilization | > 80% sustained | > 95% sustained |
| Expired leases (per minute) | > 5 | > 20 |
| Active leases without heartbeat | > 0 | > 5 |

## Configuration recommendations

| Worker type | max_concurrency | lease_duration | heartbeat_interval |
|-------------|-----------------|----------------|-------------------|
| General (CPU) | 10-20 | 60s | 10s |
| LLM (GPU) | 2-4 | 120s | 15s |
| Build (Docker) | 1-2 | 300s | 30s |
| Browser automation | 2-4 | 60s | 10s |

**Rules of thumb:**
- `lease_duration` > 2x `heartbeat_interval` — ensures at least 2 heartbeat cycles before expiry
- `max_concurrency` <= available CPU cores (for CPU-bound) or GPU count (for GPU-bound)
- Set `worker_id` to something unique and stable — hostname + PID, Kubernetes pod name, or UUID

## Anti-patterns

**Don't skip heartbeats:**
```rust
// BAD: no heartbeat loop
ctx.system_db().register_worker(&input).await?;
// worker executes steps... but leases expire because no heartbeat

// GOOD: start heartbeat immediately after registration
ctx.system_db().register_worker(&input).await?;
start_heartbeat_loop(ctx.system_db(), &config);
```

**Don't hold leases longer than lease_duration without renewal:**
```rust
// BAD: long step without renewal
let acquired = db.acquire_lease(&input).await?;
long_running_step().await; // takes 5 minutes, lease expires at 60s
db.release_lease(...).await?; // too late, another worker may have started

// GOOD: renew during execution
execute_with_renewal(db, &step, &config).await;
```

**Don't use sequential worker IDs in auto-scaling environments:**
```rust
// BAD: collision risk
let worker_id = format!("worker-{}", worker_count);

// GOOD: guaranteed unique
let worker_id = format!("worker-{}", uuid::Uuid::new_v4());
// or use Kubernetes pod name
let worker_id = std::env::var("HOSTNAME").unwrap_or_else(|_| uuid::Uuid::new_v4().to_string());
```

## See also

- [Workers Reference](../workers.md) — API reference and table schemas
- [Queues & Scaling](06-queues-and-scaling.md) — queue-based scaling without workers
- [DAG Workflows](../dag-workflows.md) — DAG execution model
- [Operations](../operations.md) — production monitoring
