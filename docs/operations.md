# Operations Guide

Practical reference for running DuraDX in production. Written for DevOps/SRE teams who need to deploy, monitor, scale, and troubleshoot DuraDX.

## Overview

DuraDX is a durable workflow engine backed by a database (PostgreSQL, CockroachDB, SQLite, RocksDB, or FoundationDB). Every workflow step is checkpointed to the database. If a process crashes, workflows resume from the last checkpoint on restart.

What ops teams need to know:

- **Single dependency**: the database is the only external dependency. No Redis, no message broker.
- **Recovery is automatic**: on startup, each executor scans for interrupted workflows and re-executes them from their checkpoints.
- **Version scoping**: each binary is tagged with an application version (explicit or SHA-256 of the binary). Recovery only replays workflows that match the current version.
- **Admin API**: an HTTP server (default port 3001) exposes health checks, workflow inspection, and management endpoints.
- **CLI tooling**: the `duradx` CLI provides database management, workflow inspection, backup/restore, and migration commands.

## Health Monitoring

### Health Endpoint

```
GET /
```

Returns `200 OK` when the runtime is alive. Use this for liveness probes.

A more detailed health check is available at:

```
GET /duradx-healthz
```

Returns `{"status":"ok"}` with HTTP 200.

### Kubernetes Probes

```yaml
livenessProbe:
  httpGet:
    path: /duradx-healthz
    port: 3001
  initialDelaySeconds: 10
  periodSeconds: 30

readinessProbe:
  httpGet:
    path: /duradx-healthz
    port: 3001
  initialDelaySeconds: 5
  periodSeconds: 10
```

### What to Monitor

| Signal | Source | Alert Threshold |
|--------|--------|-----------------|
| Health endpoint response | `GET /duradx-healthz` | Non-200 for > 30s |
| Process uptime | PM2 / systemd | Restart count > 3 in 10 min |
| Database connectivity | Connection pool errors in logs | Any connection refused |
| Admin API latency | `POST /workflows` response time | p99 > 2s |
| Worker heartbeat staleness | `GET /workers` — check `last_heartbeat` | Stale > 2x `heartbeat_interval` |

### PM2 Health Check

```bash
pm2 show duradx_server_8034 | grep -E "status|restarts|uptime"

# Programmatic check
curl -sf http://localhost:3001/duradx-healthz || echo "UNHEALTHY"
```

## Metrics to Watch

DuraDX does not expose a Prometheus `/metrics` endpoint natively. Use the admin API and CLI to build dashboards.

### Workflow Counts by Status

```bash
# Snapshot of workflow distribution
for status in PENDING ENQUEUED SUCCESS ERROR CANCELLED MAX_RECOVERY_ATTEMPTS_EXCEEDED; do
  count=$(curl -s -X POST http://localhost:3001/workflows \
    -H 'Content-Type: application/json' \
    -d "{\"status\": \"$status\", \"limit\": 0}" | jq length)
  echo "$status: $count"
done
```

### Queue Depths

```bash
# Enqueued workflows per queue
curl -s -X POST http://localhost:3001/queues \
  -H 'Content-Type: application/json' \
  -d '{}' | jq 'group_by(.QueueName) | map({queue: .[0].QueueName, depth: length})'

# Queue metadata endpoint
curl -s http://localhost:3001/duradx-workflow-queues-metadata
```

### Key Metrics and Thresholds

| Metric | How to Measure | Warning | Critical |
|--------|---------------|---------|----------|
| Workflows in PENDING | Admin API count | > 100 sustained | > 500 sustained |
| Workflows in ERROR | Admin API count | > 10 in 5 min | > 50 in 5 min |
| DLQ size | Filter `MAX_RECOVERY_ATTEMPTS_EXCEEDED` | > 0 | > 10 |
| Queue depth | `POST /queues` count | > 1000 | > 5000 |
| Step duration | Query `operation_outputs` timestamps | p95 > 30s | p99 > 60s |
| Recovery attempts | `Attempts` field on workflows | avg > 5 | any > 30 |
| Database size | `duradx db status` | > 10 GB | > 50 GB |

## Logging

### RUST_LOG Configuration

DuraDX uses the `tracing` crate with `RUST_LOG` environment variable for log filtering.

```bash
# Production default
RUST_LOG=info

# Debug workflow execution
RUST_LOG=duradx=debug

# Debug queue polling
RUST_LOG=duradx::queue=debug,duradx=info

# Full trace (very verbose, dev only)
RUST_LOG=duradx=trace

# Suppress noisy dependencies
RUST_LOG=info,sqlx=warn,hyper=warn
```

### Structured JSON Logging

Configure structured output in your application entrypoint:

```rust
tracing_subscriber::fmt()
    .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
    .json()
    .init();
```

This produces structured JSON lines with `workflow_id`, `step_name`, `queue_name`, and `executor_id` fields attached as span context.

### Log Patterns to Alert On

| Pattern | Severity | Meaning |
|---------|----------|---------|
| `DeadLetterQueue` | CRITICAL | Workflow exceeded max recovery attempts |
| `UnexpectedStep` | ERROR | Step name mismatch on replay -- non-deterministic workflow |
| `connection refused` | ERROR | Database connection lost |
| `QueueFull` | WARNING | Queue backpressure triggered |
| `MaxRecoveryAttempts` | WARNING | Workflow approaching DLQ threshold |
| `lease expired` | WARNING | Worker died mid-step, lease being reassigned |
| `recovery_attempts` | INFO | Normal recovery on restart, but watch for high counts |

### PM2 Log Management

```bash
# Tail live logs
pm2 logs duradx_server_8034 --lines 200

# Log files
tail -f /opt/apps/duradx-server/logs/out.log
tail -f /opt/apps/duradx-server/logs/err.log

# Rotate logs
pm2 install pm2-logrotate
pm2 set pm2-logrotate:max_size 50M
pm2 set pm2-logrotate:retain 7
```

## Database Operations

### Backup and Restore

```bash
# Full backup (PostgreSQL)
duradx db backup --output /data/backups/duradx-$(date +%Y-%m-%d) --compress

# Restore from backup (destructive -- overwrites all data)
duradx db backup --output /data/backups/duradx-pre-restore  # safety backup first
duradx db restore --input /data/backups/duradx-2026-03-11.dump --yes

# Export to portable NDJSON format
duradx db export --output /data/exports/duradx-$(date +%Y-%m-%d).ndjson

# Import from NDJSON (skip duplicates)
duradx db import --input /data/exports/duradx-2026-03-11.ndjson --conflict skip
```

### Migration Safety

Migrations run automatically on startup. To preview before deploying:

```bash
# Dry-run: exits 2 if migrations are pending, 0 if current
duradx db migrate --dry-run

# Apply with role grants
duradx db migrate --app-role app_user

# Check current schema version
duradx db status --json | jq '.schema_version'
```

Migrations run in transactions. A failed migration rolls back and the process exits. Fix the issue and restart.

### Connection Pool Tuning

When providing a `system_db_pool`, tune the pool for your workload:

```rust
let pool = sqlx::postgres::PgPoolOptions::new()
    .max_connections(20)          // match expected concurrency
    .min_connections(5)           // keep warm connections
    .acquire_timeout(Duration::from_secs(10))
    .idle_timeout(Duration::from_secs(300))
    .connect("postgres://...").await?;

config.system_db_pool = Some(pool);
```

Rule of thumb: set `max_connections` to `2 * max_concurrent_workflows + 10` (overhead for queue polling, recovery scans, and admin API queries).

### Vacuuming and Maintenance

For PostgreSQL, schedule regular maintenance:

```bash
# Analyze tables for query planner
psql -h $DB_HOST -U $DB_USER -d duradx \
  -c "ANALYZE duradx.workflow_status; ANALYZE duradx.operation_outputs; ANALYZE duradx.workflow_queue;"

# Check table bloat
duradx db status

# Purge completed workflows older than 30 days (manual SQL)
psql -h $DB_HOST -U $DB_USER -d duradx -c "
  DELETE FROM duradx.operation_outputs
  WHERE workflow_uuid IN (
    SELECT workflow_uuid FROM duradx.workflow_status
    WHERE status IN ('SUCCESS', 'CANCELLED')
    AND updated_at < extract(epoch from now() - interval '30 days') * 1000
  );
  DELETE FROM duradx.workflow_status
  WHERE status IN ('SUCCESS', 'CANCELLED')
  AND updated_at < extract(epoch from now() - interval '30 days') * 1000;
"
```

## Scaling

### Horizontal Scaling with Multiple Executors

Each DuraDX process is an independent executor. Multiple executors can run against the same database:

```bash
# Executor 1
DURADX__VMID=executor-1 DURADX__APPVERSION=v2.1.0 ./duradx-server

# Executor 2
DURADX__VMID=executor-2 DURADX__APPVERSION=v2.1.0 ./duradx-server
```

Each executor:
- Gets its own `executor_id` for recovery scoping.
- Runs its own queue polling loops.
- Independently recovers workflows it was running if it restarts.

### Conductor for Coordination

For distributed deployments, connect executors to the Conductor service:

```rust
config.conductor_url = Some("wss://conductor.example.com/ws".to_string());
config.conductor_api_key = Some("your-api-key".to_string());
```

Conductor provides centralized recovery coordination, cross-executor workflow management, and observability.

### Shard-Based Partitioning

For high-throughput deployments, partition workflows across executor shards:

```rust
// Executor shard 0 of 4
config.shard_count = Some(4);
config.shard_id = Some(0);

// Executor shard 1 of 4
config.shard_count = Some(4);
config.shard_id = Some(1);
```

Each executor only processes and recovers workflows assigned to its shard. Workflows are assigned to shards automatically based on their ID.

### Queue Partitioning Strategies

Use partitioned queues for per-tenant or per-resource isolation:

```rust
let queue = WorkflowQueue::new("tenant-work")
    .with_partition_queue(true)
    .with_worker_concurrency(5)
    .with_global_concurrency(50);
```

Each partition key gets its own concurrency budget within the same queue. One noisy tenant cannot starve others.

### Selective Queue Listening

Dedicate executors to specific queues:

```rust
ctx.listen_queues(vec!["critical-queue".to_string()]);
```

This executor only dequeues from `critical-queue`, even if other queues are registered. Use this to isolate high-priority work on dedicated hardware.

## Disaster Recovery

### What Happens on Crash

1. The process terminates. Running workflows are left in `PENDING` status in the database.
2. PM2/systemd restarts the process (configure `autorestart: true`).
3. On startup, `DuradxContext::launch()` runs `recover_pending_workflows`.
4. All `PENDING` workflows matching the current executor ID and application version are re-executed from their last checkpoint.
5. Queued workflows have their queue assignment cleared and are re-enqueued for the queue runner.

### Recovery Guarantees

- **Exactly-once step execution**: completed steps return cached results on replay.
- **At-least-once workflow execution**: every started workflow will eventually complete or land in the DLQ.
- **No duplicate workflows**: workflow IDs are database primary keys; upsert logic prevents duplicates.

### max_recovery_attempts

Default: `50`. When a workflow's `recovery_attempts` counter exceeds this value, the workflow is moved to `MAX_RECOVERY_ATTEMPTS_EXCEEDED` status (the dead-letter queue).

```rust
config.max_recovery_attempts = 20;  // lower for fail-fast
```

A workflow that crashes the process on step 3 every time will be recovered up to 50 times before being DLQ'd. Monitor for workflows with high `Attempts` values -- they indicate a persistent bug.

### Dead-Letter Queue Monitoring

```bash
# Count DLQ workflows
duradx workflow list --status MAX_RECOVERY_ATTEMPTS_EXCEEDED | jq length

# Alert if any DLQ workflows exist
DLQ_COUNT=$(curl -s -X POST http://localhost:3001/workflows \
  -H 'Content-Type: application/json' \
  -d '{"status": "MAX_RECOVERY_ATTEMPTS_EXCEEDED", "limit": 1}' | jq length)

if [ "$DLQ_COUNT" -gt 0 ]; then
  echo "ALERT: $DLQ_COUNT workflows in dead-letter queue"
fi
```

## Dead-Letter Queue Management

### Finding DLQ Workflows

```bash
# List all DLQ workflows
duradx workflow list --status MAX_RECOVERY_ATTEMPTS_EXCEEDED

# Via admin API
curl -s -X POST http://localhost:3001/workflows \
  -H 'Content-Type: application/json' \
  -d '{"status": "MAX_RECOVERY_ATTEMPTS_EXCEEDED", "limit": 50, "sort_desc": true}' | jq '.[] | {id: .WorkflowUUID, name: .WorkflowName, attempts: .Attempts}'
```

### Diagnosing Root Causes

```bash
WF_ID="the-workflow-id"

# Get workflow details
duradx workflow get $WF_ID | jq '{status: .Status, error: .Error, attempts: .Attempts, name: .WorkflowName}'

# Inspect step history -- find where it fails
duradx workflow steps $WF_ID | jq '.[] | {id: .function_id, name: .function_name, error: .error}'

# Check event log
curl -s "http://localhost:3001/workflows/$WF_ID/events" | jq '.[] | {type: .event_type, node: .node_id, payload: .payload}'
```

### Resume vs Fork Strategies

**Resume** -- re-execute the entire workflow from the beginning (steps replay from cache until the failure point):

```bash
duradx workflow resume $WF_ID
```

Use resume when: the root cause was transient (network blip, resource exhaustion) and the bug is fixed.

**Fork** -- create a new workflow that copies checkpoints up to a specific step and re-executes from there:

```bash
# Find the last successful step
LAST_STEP=$(duradx workflow steps $WF_ID | jq '[.[] | select(.output != null)] | last | .function_id')

# Fork from the next step
duradx workflow fork $WF_ID --step $((LAST_STEP + 1))
```

Use fork when: you need to re-execute with a new application version, or you want to preserve the original workflow record for audit.

### Bulk DLQ Recovery

```bash
# Resume all DLQ workflows
duradx workflow list --status MAX_RECOVERY_ATTEMPTS_EXCEEDED | \
  jq -r '.[].id' | \
  xargs -I{} duradx workflow resume {}
```

## Performance Tuning

### Queue Polling Intervals

```rust
let queue = WorkflowQueue::new("tasks")
    .with_base_polling_interval(Duration::from_millis(500))   // responsive
    .with_max_polling_interval(Duration::from_secs(10))       // idle ceiling
    .with_max_tasks_per_iteration(20);                        // batch size
```

- **Low-latency queues**: `base_polling_interval` = 100-500ms, `max_polling_interval` = 5s.
- **Background queues**: `base_polling_interval` = 2-5s, `max_polling_interval` = 30s.
- Adaptive backoff automatically scales between these bounds. When work is found, the interval decreases. When idle, it backs off.

### Worker Concurrency

```rust
let queue = WorkflowQueue::new("cpu-bound")
    .with_worker_concurrency(4);    // match CPU cores

let queue = WorkflowQueue::new("io-bound")
    .with_worker_concurrency(50);   // higher for I/O-bound work
```

### Global Concurrency

```rust
let queue = WorkflowQueue::new("api-calls")
    .with_global_concurrency(100);  // cap across all executors
```

Global concurrency is enforced at the database level. The dequeue query counts active (`PENDING`) workflows for the queue before pulling more work.

### Rate Limiting

```rust
let queue = WorkflowQueue::new("email-sends")
    .with_rate_limit(RateLimiter {
        limit: 100,
        period: Duration::from_secs(60),
    });
```

Rate limits use a sliding window at the database level. Slight overruns are possible under high concurrency.

### Backpressure with max_depth

```rust
let queue = WorkflowQueue::new("bounded")
    .with_max_depth(5000);
```

When the queue reaches `max_depth` enqueued workflows, further `enqueue` calls return `DuradxError::QueueFull` (HTTP 429). Callers should implement retry-with-backoff or shed load upstream.

## Deployment Strategies

### Rolling Deployments with Application Versioning

DuraDX's version scoping prevents cross-version recovery conflicts. The deployment flow:

1. Build new binary (new SHA-256 hash = new application version, or set `DURADX__APPVERSION` explicitly).
2. Drain the old instance: `curl -X GET http://localhost:3001/deactivate` -- stops accepting new work, in-flight workflows complete.
3. Stop the old process.
4. Start the new binary. It recovers only workflows matching its own version.
5. Workflows from the old version that were in `PENDING` remain in the database. They will be recovered when an executor with the matching version starts, or they can be resumed/forked.

```bash
# Pin version explicitly for controlled rollouts
DURADX__APPVERSION=v2.1.0 ./duradx-server
```

### Blue-Green Deployment

1. Deploy new version on green instances with a new `DURADX__APPVERSION`.
2. Route new traffic to green.
3. Wait for blue instances to drain (all `PENDING` workflows for blue's version complete).
4. Verify: `duradx workflow list --status PENDING --application-version $OLD_VERSION | jq length` should be 0.
5. Shut down blue instances.

### Canary Deployment

1. Start one executor with the new version alongside existing executors.
2. The canary only processes new workflows (version scoping isolates it).
3. Monitor error rates on the canary.
4. If healthy, roll out to remaining executors. If not, stop the canary -- old executors continue unaffected.

### Rollback

```bash
# Keep previous binary
cp /opt/apps/duradx-server/duradx-server /opt/apps/duradx-server/duradx-server.prev

# Roll back
cp /opt/apps/duradx-server/duradx-server.prev /opt/apps/duradx-server/duradx-server
pm2 restart duradx_server_8034
```

## Troubleshooting

### UnexpectedStep Error

**Symptom**: workflow fails with `UnexpectedStep` error on recovery.

**Cause**: the workflow function's step order changed between the version that started the workflow and the version recovering it. Step names are validated against recorded checkpoints.

**Fix**:
1. Check the workflow steps: `duradx workflow steps $WF_ID`
2. Compare step names with the current code.
3. If the code changed, fork the workflow with the correct `--application-version` to match the code that will run it.
4. Prevent by using `DURADX__APPVERSION` to control version scoping.

### Connection Timeouts

**Symptom**: logs show `connection refused` or `pool timed out` errors.

**Fix**:
1. Verify database reachability: `psql -h $DB_HOST -U $DB_USER -d duradx -c "SELECT 1"`
2. Check connection pool limits -- too many executors sharing one database with small pool sizes.
3. Increase `max_connections` on the pool and PostgreSQL's `max_connections` setting.
4. Check for long-running transactions holding connections: `SELECT * FROM pg_stat_activity WHERE state = 'active';`

### Recovery Loops

**Symptom**: a workflow keeps being recovered, crashing, and being recovered again. High `Attempts` count.

**Fix**:
1. Identify the workflow: `duradx workflow list --status PENDING | jq '.[] | select(.Attempts > 10)'`
2. Check what step causes the crash: `duradx workflow steps $WF_ID`
3. Fix the bug in the step code.
4. If the workflow is stuck, cancel it: `duradx workflow cancel $WF_ID`
5. After fixing, fork from the last successful step.

### Queue Starvation

**Symptom**: workflows stay in `ENQUEUED` status and are never picked up.

**Fix**:
1. Check that the queue is registered and being listened to by at least one executor.
2. Check worker concurrency -- if `worker_concurrency` workflows are already `PENDING`, no more are dequeued.
3. Check global concurrency -- database-level limit may be reached.
4. Check rate limits -- the rate limiter may be throttling dequeues.
5. Check queue runner logs: `RUST_LOG=duradx::queue=debug`
6. Verify the executor is running: `curl http://localhost:3001/workers`

## Operational Runbooks

### Runbook: Workflow Stuck in PENDING

1. Identify: `duradx workflow list --status PENDING --limit 20`
2. Check if the executor that owns it is alive: look at `ExecutorID` field.
3. If the executor is dead and will not return, cancel the workflow: `duradx workflow cancel $WF_ID`
4. Resume it on a live executor: `duradx workflow resume $WF_ID`
5. If the workflow keeps getting stuck, check for deadlocks in the workflow code (e.g., `recv()` waiting for a message that will never arrive).

### Runbook: Queue Not Draining

1. Check queue depth: `curl -s -X POST http://localhost:3001/queues -H 'Content-Type: application/json' -d '{}' | jq length`
2. Check active executors: `curl http://localhost:3001/workers`
3. Check if concurrency limits are reached:
   - Count `PENDING` workflows on the queue.
   - Compare with `worker_concurrency` and `global_concurrency` settings.
4. Check rate limiter -- if configured, workflows may be intentionally throttled.
5. Check for errors in queue runner logs: `pm2 logs duradx_server_8034 | grep -i "queue\|error"`
6. Restart the executor if the queue runner appears stuck: `pm2 restart duradx_server_8034`

### Runbook: High Error Rate

1. List recent errors: `duradx workflow list --status ERROR --sort-desc --limit 20`
2. Inspect a sample: `duradx workflow get $WF_ID | jq '.Error'`
3. Check step-level failures: `duradx workflow steps $WF_ID | jq '.[] | select(.error != null)'`
4. Check if errors correlate with a deployment (new application version).
5. Check external dependencies (APIs, databases) for outages.
6. If the error is from a code bug, fix and deploy. Then fork or resume affected workflows.

### Runbook: Database Migration Failed

1. The process exits on migration failure. Check the error in logs.
2. Inspect current schema version: `duradx db status`
3. Try dry-run to see pending migrations: `duradx db migrate --dry-run`
4. Common causes:
   - Permissions: the database user lacks `CREATE` on the schema. Fix: `GRANT CREATE ON SCHEMA duradx TO $DB_USER;`
   - Concurrent migration: two executors starting simultaneously. Only one should run migrations; the other waits.
   - Schema drift: manual table modifications. Compare with expected schema.
5. After fixing, restart the process. Migrations are idempotent (tracked in `duradx_migrations`).

## Security Checklist

### Admin Port Binding

The admin server listens on all interfaces by default. In production:

- Bind to localhost via a reverse proxy (nginx).
- Do not expose the admin port to the public internet.
- Use firewall rules to restrict access to internal networks.

```nginx
location /api/ {
    proxy_pass http://127.0.0.1:3001/;
    # ... proxy headers
}
```

### Bearer Token Authentication

```rust
config.api_auth = ApiAuth::BearerToken("strong-random-token-here".to_string());
```

All admin API requests (except `GET /`) require `Authorization: Bearer <token>`.

```bash
# Authenticated request
curl -H "Authorization: Bearer $DURADX_API_TOKEN" \
  -X POST http://localhost:3001/workflows \
  -H 'Content-Type: application/json' \
  -d '{"limit": 10}'
```

### RBAC

Use workflow-level permissions to restrict operations:

```rust
// Grant execute permission to a team
ctx.system_db().set_permission(&SetPermissionInput {
    workflow_name: "critical_pipeline".to_string(),
    principal: "team-backend".to_string(),
    permission: "execute".to_string(),
}).await?;
```

Permission types: `execute`, `read`, `cancel`, `admin`.

### Network Isolation

- Database: use TLS (`?sslmode=require` in the connection string). Restrict access to application servers via security groups.
- Admin API: internal network only. Use HTTPS termination at the reverse proxy (nginx + Cloudflare, or nginx + Let's Encrypt).
- Conductor WebSocket: authenticate with `conductor_api_key`.

### Secrets Management

- Never put `database_url` with passwords in source control.
- Use environment variables: `DURADX_DB_URL` for the CLI, or inject via PM2/systemd env.
- The CLI config file supports `${ENV_VAR}` expansion: `database_url: postgres://user:${PGPASSWORD}@host/db`.
- Rotate bearer tokens by updating the config and restarting.

## Backup Schedule

### Recommended Cadence

| Environment | Backup Type | Frequency | Retention |
|-------------|-------------|-----------|-----------|
| Production | Full backup (`db backup --compress`) | Every 6 hours | 7 days |
| Production | NDJSON export (`db export`) | Daily | 30 days |
| Staging | Full backup | Daily | 3 days |
| Development | None required | -- | -- |

### Cron Examples

```bash
# Full compressed backup every 6 hours
0 */6 * * * duradx db backup \
  --output /data/backups/duradx-$(date +\%Y-\%m-\%d-\%H\%M) \
  --compress \
  --db-url "$DURADX_DATABASE_URL" \
  2>> /var/log/duradx-backup.log

# Daily NDJSON export
0 3 * * * duradx db export \
  --output /data/exports/duradx-$(date +\%Y-\%m-\%d).ndjson \
  --db-url "$DURADX_DATABASE_URL" \
  2>> /var/log/duradx-export.log

# Cleanup backups older than 7 days
0 4 * * * find /data/backups/ -name "duradx-*" -mtime +7 -delete

# Cleanup exports older than 30 days
0 4 * * * find /data/exports/ -name "duradx-*.ndjson" -mtime +30 -delete
```

### Point-in-Time Recovery

For PostgreSQL, enable WAL archiving for point-in-time recovery:

```bash
# postgresql.conf
archive_mode = on
archive_command = 'cp %p /data/wal-archive/%f'
wal_level = replica
```

Combine WAL archiving with periodic `duradx db backup` for full PITR capability. Restore to a specific point by restoring the base backup and replaying WAL files.

### Backup Verification

Periodically verify backups are restorable:

```bash
# Restore to a test database
createdb duradx_test
duradx db restore --input /data/backups/duradx-latest.dump \
  --db-url "postgres://localhost/duradx_test" --yes

# Verify schema and row counts
duradx db status --db-url "postgres://localhost/duradx_test"

# Cleanup
dropdb duradx_test
```

## Related

- [Configuration](configuration.md) -- all Config fields and environment variables
- [Admin API](admin-api.md) -- HTTP endpoint reference
- [CLI](cli.md) -- command-line tool reference
- [Recovery](recovery.md) -- recovery, cancel, resume, and fork semantics
- [Security](security.md) -- authentication and RBAC details
- [Deployment](deployment.md) -- deployment infrastructure and scripts
- [Queues](queues.md) -- queue configuration and concurrency control
- [Observability](observability.md) -- event logging and tracing
- [Workers](workers.md) -- distributed worker pools
