# Queues

Reference for workflow queues, rate limiting, concurrency control, priority, and partitioning in `duradx-rust`.

## Overview

Workflow queues provide flow control for workflow execution. Instead of running a workflow immediately, you place it on a named queue. A background `QueueRunner` dequeues and executes workflows according to the queue's concurrency limits, rate limits, and priority rules.

Queues are backed by the system database -- enqueued workflows survive process restarts and are picked up by the queue runner on recovery.

Key capabilities:

- **Concurrency limiting** -- cap how many workflows from a queue run simultaneously, per-worker or globally.
- **Rate limiting** -- cap throughput (e.g. 100 workflows per minute).
- **Priority** -- dequeue higher-priority workflows first.
- **Partitioning** -- isolate concurrency limits by partition key.
- **Deduplication** -- prevent duplicate enqueues using a deduplication ID.

## Creating a Queue

```rust
let queue = WorkflowQueue::new("order-processing")
    .with_worker_concurrency(10)
    .with_global_concurrency(50)
    .with_rate_limit(RateLimiter { limit: 100, period: Duration::from_secs(60) })
    .with_priority(true);
```

### WorkflowQueue

Builder for queue configuration:

| Method | Description |
|--------|-------------|
| `new(name)` | Create a queue with the given name and default settings. |
| `with_worker_concurrency(n)` | Maximum concurrent workflows from this queue per worker (executor). Default: unlimited. |
| `with_global_concurrency(n)` | Maximum concurrent workflows from this queue across all workers. Default: unlimited. |
| `with_rate_limit(limiter)` | Apply a rate limiter. Default: none. |
| `with_priority(enabled)` | Enable priority-based dequeuing. Default: `false`. |
| `with_partition_queue(enabled)` | Enable partition-based concurrency isolation. Default: `false`. |
| `with_base_polling_interval(d)` | Base interval between queue polls. Default: 1 second. |
| `with_max_polling_interval(d)` | Maximum interval between polls (adaptive backoff ceiling). Default: 30 seconds. |
| `with_max_tasks_per_iteration(n)` | Maximum workflows dequeued per poll iteration. Default: 10. |
| `with_max_depth(n)` | Maximum number of workflows allowed in the queue. Enqueue attempts beyond this limit are rejected. Default: unlimited. |

### RateLimiter

```rust
pub struct RateLimiter {
    pub limit: i32,
    pub period: Duration,
}
```

| Field | Type | Description |
|-------|------|-------------|
| `limit` | `i32` | Maximum number of workflows to start within the period. |
| `period` | `Duration` | Time window for the rate limit. |

Example: `RateLimiter { limit: 50, period: Duration::from_secs(60) }` allows at most 50 workflow starts per minute.

## Registering a Queue

Queues must be registered with `DuradxContext` before `launch()`:

```rust
let ctx = DuradxContext::new(config).await?;

let queue = WorkflowQueue::new("emails")
    .with_worker_concurrency(5)
    .with_rate_limit(RateLimiter { limit: 100, period: Duration::from_secs(60) });

ctx.register_queue(queue);
ctx.launch().await?;
```

Multiple queues can be registered. Each queue runs its own independent polling loop after launch.

### listen_queues

By default, a launched executor listens on all registered queues. To restrict which queues this executor processes:

```rust
ctx.listen_queues(vec!["emails".to_string(), "reports".to_string()]);
```

Queues not in the listen list are still registered (for enqueue operations) but their workflows will not be dequeued by this executor.

## Enqueuing Workflows

### From DuradxContext (in-process)

Use `WorkflowOption::WithQueue` when calling `run_workflow`:

```rust
let handle = ctx.run_workflow(
    "send_email",
    &serde_json::to_string(&email_input)?,
    vec![
        WorkflowOption::WithQueue("emails".to_string()),
        WorkflowOption::WithPriority(1),
    ],
).await?;
```

The workflow is created with status `ENQUEUED` in the database. The queue runner picks it up according to concurrency and rate limits.

### From WorkflowContext (child workflow on queue)

```rust
let handle = wf_ctx.run_workflow(
    "child_task",
    &serde_json::to_string(&task_input)?,
    vec![WorkflowOption::WithQueue("tasks".to_string())],
).await?;
```

### From External Client

```rust
let client = Client::new(config).await?;
let handle = client.enqueue(
    "emails",
    "send_email",
    &serde_json::to_string(&email_input)?,
    &[
        with_enqueue_priority(1),
        with_enqueue_deduplication_id("email-user-123".to_string()),
    ],
).await?;
```

See the [Client](client.md) reference for the full enqueue API.

## Dequeuing and Execution

The `QueueRunner` is started automatically by `DuradxContext::launch()` for each registered (and listened) queue. It runs a polling loop:

1. Query the database for workflows in `ENQUEUED` status on this queue, respecting concurrency and rate limits.
2. For each dequeued workflow, set its status to `PENDING` and assign it to this executor.
3. Look up the workflow function in the registry and execute it.
4. On completion, the workflow status is set to `SUCCESS` or `ERROR`.

### Adaptive Polling

The queue runner uses adaptive backoff to balance responsiveness and database load:

- Starts at `base_polling_interval` (default: 1 second).
- If no work is found, increases the interval by `BACKOFF_FACTOR` (2x) up to `max_polling_interval`.
- If work is found, decreases the interval by `SCALEBACK_FACTOR` (0.8x) down to `base_polling_interval`.
- A small random jitter is applied to each interval to prevent thundering herd across multiple executors.

## Concurrency Control

### Worker Concurrency

`with_worker_concurrency(n)` limits how many workflows from this queue can run simultaneously on a single executor process. If the limit is reached, the queue runner stops dequeuing until a running workflow completes.

### Global Concurrency

`with_global_concurrency(n)` limits how many workflows from this queue can run simultaneously across all executors. This is enforced at the database level -- the dequeue query counts active (PENDING) workflows for the queue and only returns rows if the count is below the limit.

### Combined

When both are set, the effective concurrency is `min(worker_concurrency, global_concurrency)` from any single executor's perspective, and `global_concurrency` across the cluster.

## Priority

When `with_priority(true)` is set, the dequeue query orders by the `priority` column (ascending -- lower values are dequeued first).

Set priority when enqueuing:

```rust
WorkflowOption::WithPriority(1)   // high priority
WorkflowOption::WithPriority(100) // low priority
```

Default priority is 0 when not specified.

## Partitioning

When `with_partition_queue(true)` is set, concurrency limits are applied per partition key rather than globally across the queue.

Set a partition key when enqueuing:

```rust
vec![
    WorkflowOption::WithQueue("per-tenant".to_string()),
    WorkflowOption::WithQueuePartitionKey("tenant-abc".to_string()),
    WorkflowOption::WithPriority(1),
]
```

This allows, for example, per-tenant rate limiting: each tenant gets its own concurrency budget within the same queue.

## Deduplication

Prevent duplicate enqueues by setting a deduplication ID:

```rust
WorkflowOption::WithDeduplicationID("process-order-42".to_string())
```

If a workflow with the same deduplication ID already exists in the queue (regardless of status), the enqueue is rejected with `DuradxError::QueueDeduplicated`.

Deduplication is scoped to the queue -- the same deduplication ID can exist on different queues.

## Internal Queue

DuraDX uses an internal queue named `_duradx_internal` for system operations:

- Scheduled workflow firings (from the cron scheduler).
- Resumed workflows (from `resume_workflow`).
- Forked workflows (from `fork_workflow`).

This queue is automatically registered and does not need to be created manually.

## Queue Registry

The `QueueRegistry` manages all registered queues:

```rust
let registry = QueueRegistry::new();
registry.register(WorkflowQueue::new("my-queue"));
let queue = registry.get("my-queue");
let names: Vec<String> = registry.list();
```

In practice, you interact with queues through `DuradxContext` rather than the registry directly.

## Patterns

### Batch Processing with Rate Limit

```rust
let queue = WorkflowQueue::new("batch")
    .with_worker_concurrency(20)
    .with_rate_limit(RateLimiter { limit: 1000, period: Duration::from_secs(60) });

ctx.register_queue(queue);

// Enqueue many items
for item in items {
    ctx.run_workflow(
        "process_item",
        &serde_json::to_string(&item)?,
        vec![WorkflowOption::WithQueue("batch".to_string())],
    ).await?;
}
```

At most 20 run concurrently on this worker, and at most 1000 start per minute.

### Per-Tenant Isolation

```rust
let queue = WorkflowQueue::new("tenant-work")
    .with_partition_queue(true)
    .with_worker_concurrency(5);

ctx.register_queue(queue);

// Each tenant's work is isolated
ctx.run_workflow(
    "tenant_job",
    &serde_json::to_string(&job)?,
    vec![
        WorkflowOption::WithQueue("tenant-work".to_string()),
        WorkflowOption::WithQueuePartitionKey(tenant_id.to_string()),
    ],
).await?;
```

Tenant A's concurrency does not affect Tenant B.

### Priority Task Queue

```rust
let queue = WorkflowQueue::new("tasks")
    .with_priority(true)
    .with_global_concurrency(100);

ctx.register_queue(queue);

// Critical task
ctx.run_workflow("handle_alert", &input, vec![
    WorkflowOption::WithQueue("tasks".to_string()),
    WorkflowOption::WithPriority(0),
]).await?;

// Background task
ctx.run_workflow("generate_report", &input, vec![
    WorkflowOption::WithQueue("tasks".to_string()),
    WorkflowOption::WithPriority(100),
]).await?;
```

Alerts are processed before reports.

## Queue Backpressure

Use `with_max_depth(n)` to set a maximum queue depth. When the number of `ENQUEUED` workflows on a queue reaches this limit, further enqueue attempts are rejected.

```rust
let queue = WorkflowQueue::new("bounded-queue")
    .with_worker_concurrency(5)
    .with_max_depth(1000);
```

When the queue is full:

- `run_workflow` and `enqueue` return `DuradxError::QueueFull`.
- The admin HTTP server returns HTTP `429 Too Many Requests` with a JSON body containing `{ "error": "QueueFull", "queue": "<queue_name>" }`.
- Callers should implement retry-with-backoff or shed load upstream.

This provides backpressure to prevent unbounded queue growth and protect downstream resources.

## Restrictions

- Queues must be registered before `launch()` is called.
- Queue names must be unique within the application.
- The internal queue `_duradx_internal` is reserved and cannot be used for user workflows.
- Deduplication is evaluated at enqueue time, not at dequeue time.
- Rate limits are approximate -- they are enforced at the database level using a sliding window, and slight overruns are possible under high concurrency.

## Related

- [Workflows](workflows.md) -- WorkflowOption for queue, priority, deduplication
- [Client](client.md) -- external enqueue API
- [Recovery](recovery.md) -- queue assignment clearing during recovery
- [Scheduler](scheduler.md) -- scheduled workflows use the internal queue
- [Configuration](configuration.md) -- executor and application settings