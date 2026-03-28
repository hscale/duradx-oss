# Scheduler

Reference for cron-based workflow scheduling in `duradx-rust`.

> **Note**: The scheduler works at the **workflow level only**, not for individual steps. To schedule a specific operation, wrap it in a workflow. This is the same design as Temporal, AWS Step Functions, and other workflow engines.

## Overview

The scheduler allows you to register workflows to run on a cron schedule. At each scheduled time, the runtime automatically enqueues a workflow execution on the internal queue (`_duradx_internal`). Scheduled workflows are durable -- if the process is down when a scheduled time occurs, the missed execution is fired on the next startup.

The scheduler uses standard cron expressions (5-field) and is backed by the system database to track the last fired time.

## Scheduling a Workflow

Use `DuradxContext::schedule_workflow` before calling `launch()`:

```rust
ctx.schedule_workflow(
    "daily_report",           // workflow name (must be registered)
    "0 8 * * *",              // cron expression: every day at 08:00
).await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `workflow_name` | `&str` | Name of a previously registered workflow. |
| `cron_expression` | `&str` | Standard 5-field cron expression. |

The cron expression follows the standard format:

```
minute (0-59)
hour (0-23)
day of month (1-31)
month (1-12)
day of week (0-6, Sunday=0)
```

Examples:

| Expression | Description |
|------------|-------------|
| `* * * * *` | Every minute |
| `0 * * * *` | Every hour at minute 0 |
| `0 8 * * *` | Every day at 08:00 |
| `0 0 * * 1` | Every Monday at midnight |
| `*/5 * * * *` | Every 5 minutes |
| `0 9 1 * *` | First day of every month at 09:00 |
| `30 2 * * 0,6` | Saturdays and Sundays at 02:30 |

## How It Works

1. During `launch()`, the scheduler starts a background task for each registered cron schedule.
2. The scheduler reads the last fired time from the database (`duradx.scheduler_state` or equivalent tracking).
3. It computes the next fire time from the cron expression.
4. When the fire time arrives, it enqueues the workflow on the internal queue with an auto-generated workflow ID.
5. The `QueueRunner` for `_duradx_internal` picks up and executes the workflow.
6. The last fired time is updated in the database to prevent duplicate firings.

### Missed Executions

If the process was down when a scheduled time passed:

- On startup, the scheduler detects the gap between the last fired time and now.
- It fires all missed executions in order.
- This ensures at-least-once execution for every scheduled time slot.

### Duplicate Prevention

The scheduler uses the cron schedule and fire time to generate a deterministic workflow ID for each firing. This means:

- If two executors start simultaneously, only one firing per scheduled time is created (the database upsert deduplicates).
- Restarting the process does not re-fire already-completed scheduled executions.

## Workflow Input

Scheduled workflows receive their input as a JSON-serialized timestamp indicating the scheduled fire time. The workflow function should accept this or use a no-input signature depending on the registration.

## Full Example

```rust
use duradx::prelude::*;

#[tokio::main]
async fn main() -> Result<()> {
    let config = Config::new("scheduler-app", "postgres://localhost:5432/mydb");
    let ctx = DuradxContext::new(config).await?;

    // Register the workflow
    ctx.register_workflow(
        "cleanup_old_records",
        |wf_ctx, _input: String| async move {
            let deleted: i64 = wf_ctx.run_as_step(
                "delete_old",
                &Default::default(),
                || async { delete_records_older_than_30_days().await },
            ).await?;
            Ok(deleted)
        },
        50,
        None,
    );

    // Schedule it to run every day at 3am
    ctx.schedule_workflow("cleanup_old_records", "0 3 * * *").await?;

    ctx.launch().await?;

    // Keep running
    tokio::signal::ctrl_c().await?;
    ctx.shutdown().await;
    Ok(())
}
```

## Multiple Schedules

A workflow can have multiple schedules:

```rust
ctx.schedule_workflow("health_check", "*/5 * * * *").await?;  // every 5 minutes
ctx.schedule_workflow("full_report", "0 0 * * *").await?;     // daily at midnight
ctx.schedule_workflow("weekly_digest", "0 9 * * 1").await?;   // Monday 9am
```

Each schedule is tracked independently.

## Cron Expression in Registration

Alternatively, the cron schedule can be stored in the `WorkflowRegistryEntry.cron_schedule` field during registration. The scheduler checks this field during `launch()` and automatically starts the schedule.

## Restrictions

- **Scheduler is for workflows only** -- you cannot schedule individual steps. To schedule a step, create a workflow that contains that step.
- The workflow must be registered before scheduling it.
- Scheduling must happen before `launch()` is called.
- Cron expressions must be valid 5-field expressions. Invalid expressions return a parse error.
- Scheduled workflows use the internal queue (`_duradx_internal`). Custom queue settings do not apply to scheduled firings.
- The scheduler does not support sub-minute resolution. The minimum interval is 1 minute.
- If a scheduled workflow is still running when the next fire time arrives, a new instance is enqueued independently. There is no built-in "skip if running" mechanism -- use deduplication or application-level locking if needed.

## Related

- [Workflows](workflows.md) -- workflow registration
- [Queues](queues.md) -- the internal queue used for scheduled executions
- [Recovery](recovery.md) -- missed executions are recovered on startup
- [Configuration](configuration.md) -- application settings
- [CLI](cli.md) -- workflow list can filter by queue to see scheduled executions