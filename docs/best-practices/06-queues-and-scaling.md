# Queues & Scaling

How to architect your DuraDX application for production workloads — from a single process to a multi-executor cluster.

## When to use queues

| Scenario | Direct execution | Queue |
|----------|-----------------|-------|
| Synchronous request-response | Yes | No |
| Background processing | No | Yes |
| Rate-limited external APIs | No | Yes |
| Multi-tenant isolation | No | Yes |
| Priority scheduling | No | Yes |
| Horizontal scaling | No | Yes |

**Rule of thumb:** If the caller doesn't need to wait for the result, use a queue.

## Queue configuration

```rust
use duradx::{WorkflowQueue, RateLimiter};
use std::time::Duration;

// General-purpose background queue
let background = WorkflowQueue::new("background")
    .with_worker_concurrency(20);       // max 20 concurrent per executor

// API-bound queue with rate limiting
let api_calls = WorkflowQueue::new("external-api")
    .with_worker_concurrency(5)
    .with_global_concurrency(10)        // max 10 across all executors
    .with_rate_limit(RateLimiter {
        limit: 100,                     // 100 workflows
        period: Duration::from_secs(60), // per minute
    });

// Per-tenant isolation
let tenant_work = WorkflowQueue::new("tenant-jobs")
    .with_worker_concurrency(5)
    .with_partition_queue(true);         // concurrency per partition key

// Priority queue for SLA tiers
let tasks = WorkflowQueue::new("tasks")
    .with_worker_concurrency(50)
    .with_priority(true)                // lower number = higher priority
    .with_max_depth(10000);             // reject if queue full

ctx.register_queue(background);
ctx.register_queue(api_calls);
ctx.register_queue(tenant_work);
ctx.register_queue(tasks);
```

## Enqueuing workflows

```rust
use duradx::WorkflowOption;

// Basic enqueue
ctx.run_workflow("send_email", &email_data, vec![
    WorkflowOption::WithQueue("background".to_string()),
]).await?;

// With priority (0 = highest)
ctx.run_workflow("critical_alert", &alert, vec![
    WorkflowOption::WithQueue("tasks".to_string()),
    WorkflowOption::WithPriority(0),
]).await?;

// With tenant isolation
ctx.run_workflow("process_order", &order, vec![
    WorkflowOption::WithQueue("tenant-jobs".to_string()),
    WorkflowOption::WithQueuePartitionKey(tenant_id.clone()),
]).await?;

// With deduplication (prevents double-processing)
ctx.run_workflow("process_payment", &payment, vec![
    WorkflowOption::WithQueue("background".to_string()),
    WorkflowOption::WithDeduplicationID(format!("payment-{}", payment.id)),
]).await?;
```

## Concurrency tuning guide

### Worker concurrency (per executor)

```
worker_concurrency = min(
    available_CPU_cores * 2,       // CPU-bound workflows
    available_DB_connections - 10,  // leave headroom for admin/health
    external_API_rate_limit / num_executors  // if API-bound
)
```

### Global concurrency (across cluster)

```
global_concurrency = min(
    total_DB_pool_connections * 0.6, // 60% for workflow execution
    external_API_rate_limit,          // if API-bound
    downstream_capacity               // whatever the bottleneck is
)
```

### Database connection pool

```
max_connections = 2 * max_concurrent_workflows + 10
```

Each running workflow needs ~2 connections (one for step execution, one for checkpoint write). The +10 covers admin API, health checks, and recovery scans.

## Scaling patterns

### Single executor (simple)

```
┌─────────────────────┐     ┌──────────┐
│  DuraDX Executor    │────▶│ Postgres │
│  (all queues)       │     │          │
└─────────────────────┘     └──────────┘
```

Good for: < 100 concurrent workflows.

### Multiple executors (horizontal)

```
┌──────────────┐
│ Executor A   │──┐
│ queue: api   │  │     ┌──────────┐
└──────────────┘  ├────▶│ Postgres │
┌──────────────┐  │     │          │
│ Executor B   │──┤     └──────────┘
│ queue: batch │  │
└──────────────┘  │
┌──────────────┐  │
│ Executor C   │──┘
│ queue: batch │
└──────────────┘
```

Each executor calls `ctx.listen_queues(vec!["queue-name"])` to subscribe to specific queues. Multiple executors can listen to the same queue for load balancing.

```rust
// Executor A: handles API-bound work
ctx.register_queue(api_queue);
ctx.listen_queues(vec!["external-api"]);

// Executor B & C: handle batch processing
ctx.register_queue(batch_queue);
ctx.listen_queues(vec!["batch"]);
```

### Shard-based partitioning

For very high throughput, partition workflows across executors by shard:

```rust
let mut config = Config::new("my-app", db_url);
config.shard_count = Some(4);   // 4 total shards
config.shard_id = Some(0);      // this executor handles shard 0
```

Each executor only recovers and processes workflows assigned to its shard.

## Rolling deployment

DuraDX uses `application_version` to scope recovery. This enables zero-downtime deployments:

```
1. Deploy new version (v2) alongside old (v1)
2. Route new traffic to v2
3. v1 drains: completes in-flight workflows
4. v2 recovers: picks up any v2 workflows that crashed
5. v1 workflows stay in DB — v1 executor handles them
6. When v1 queue is empty, shut down v1
```

```bash
# Check if old version has drained
curl -s -X POST http://localhost:3001/workflows \
  -H 'Content-Type: application/json' \
  -d '{"status": "PENDING", "limit": 1}' | jq length
# When 0, safe to shut down old version
```

### Graceful shutdown

```rust
// In signal handler or shutdown hook
ctx.shutdown_with_timeout(Duration::from_secs(30)).await;
// Stops accepting new work, waits up to 30s for in-flight to complete
```

For Kubernetes:

```yaml
terminationGracePeriodSeconds: 60
lifecycle:
  preStop:
    httpGet:
      path: /deactivate   # stops queue polling
      port: 3001
```

## Monitoring checklist

### Key metrics to track

| Metric | Query | Warning | Critical |
|--------|-------|---------|----------|
| Pending workflows | `POST /workflows {"status":"PENDING"}` | > 100 | > 500 |
| Error rate (5min) | `POST /workflows {"status":"ERROR","start_time":...}` | > 10 | > 50 |
| Dead letter queue | `POST /workflows {"status":"MAX_RECOVERY_ATTEMPTS_EXCEEDED"}` | > 0 | > 10 |
| Queue depth | Check `queue_depth` table | > 1000 | > 5000 |
| Recovery attempts avg | Check `workflow_status.recovery_attempts` | > 5 | > 30 |

### Health check endpoint

```bash
curl http://localhost:3001/duradx-healthz
# Returns: {"status": "ok", "executor_id": "...", "version": "..."}
```

Use this for load balancer health checks, Kubernetes probes, and uptime monitoring.

### Logging configuration

```bash
# Production
RUST_LOG=info

# Debug queue issues
RUST_LOG=duradx::queue=debug,duradx=info

# Debug step execution
RUST_LOG=duradx::step=debug,duradx=info

# Full trace (noisy)
RUST_LOG=duradx=trace
```

## Database maintenance

### Garbage collection

Old completed workflows accumulate. Clean them up:

```bash
# Via admin API
curl -X POST http://localhost:3001/duradx-garbage-collect \
  -H 'Content-Type: application/json' \
  -d '{"cutoff": "2024-01-01T00:00:00Z", "rows_threshold": 10000}'

# Via CLI
duradx admin gc --cutoff 2024-01-01 --rows-threshold 10000
```

### Backup strategy

- **PostgreSQL:** `pg_dump` daily, WAL archiving for point-in-time recovery
- **SQLite:** File copy (ensure no active writers) or `.backup` command
- **CockroachDB:** Built-in backup/restore

### Connection pool monitoring

Watch for connection exhaustion:

```sql
-- PostgreSQL: check active connections
SELECT count(*) FROM pg_stat_activity WHERE datname = 'duradx';
```

If connections spike, reduce `worker_concurrency` or increase `max_connections`.
