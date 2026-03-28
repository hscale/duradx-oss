# Workflows

Reference for workflow registration, execution, handles, status types, and lifecycle management in `duradx-rust`.

## Overview

A workflow is an async function registered with duradx. Workflows are the unit of durable execution -- every step inside a workflow is checkpointed to the database so that if the process crashes, the workflow resumes from the last completed step.

Each workflow has:

- A unique ID (auto-generated UUID or caller-supplied).
- A status (Pending, Enqueued, Success, Error, Cancelled, MaxRecoveryAttemptsExceeded).
- Checkpointed step outputs stored in the system database.
- Optional queue assignment, priority, deduplication ID, and timeout.

## Registration

Workflows must be registered before `launch()` is called. There are two registration methods.

### register_workflow

Register a workflow with a closure:

```rust
ctx.register_workflow(
    "my_workflow",
    |wf_ctx, input: String| async move {
        let result: String = wf_ctx.run_as_step(
            "greet",
            &Default::default(),
            || async { Ok(format!("Hello, {input}!")) },
        ).await?;
        Ok(result)
    },
    50,   // max recovery retries
    None, // no custom display name
);
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `name` | `&str` | Fully-qualified workflow name. Must be unique across the application. Used in the DB and for lookup. |
| `func` | closure | Async function `(WorkflowContext, I) -> Result<O>` where `I` and `O` are `Serialize + DeserializeOwned`. |
| `max_retries` | `i32` | Maximum number of recovery attempts before the workflow is moved to the dead-letter queue. |
| `display_name` | `Option<&str>` | Optional human-readable name. If provided, both `name` and `display_name` resolve to the same workflow function. |

### register_workflow_fn

Register a standalone async function:

```rust
async fn process_order(ctx: WorkflowContext, order_id: String) -> Result<String> {
    // workflow body
    Ok(order_id)
}

ctx.register_workflow_fn("process_order", process_order, 50, None);
```

The function signature must be `async fn(WorkflowContext, I) -> Result<O>`.

### register_dag_workflow

Register a DAG (directed acyclic graph) workflow where nodes declare explicit dependencies:

```rust
use duradx::dag::{DagWorkflow, DagNode, FailurePolicy};

let dag = DagWorkflow {
    name: "etl_pipeline".to_string(),
    nodes: vec![
        DagNode {
            id: "extract_users".to_string(),
            deps: vec![],
            handler_name: "http".to_string(),
            config: serde_json::json!({"method": "GET", "url": "https://api.example.com/users"}),
            on_failure: FailurePolicy::FailFast,
            max_concurrency: None,
            retry: None,
            timeout_ms: None,
        },
        DagNode {
            id: "extract_products".to_string(),
            deps: vec![],
            handler_name: "http".to_string(),
            config: serde_json::json!({"method": "GET", "url": "https://api.example.com/products"}),
            on_failure: FailurePolicy::FailFast,
            max_concurrency: None,
            retry: None,
            timeout_ms: None,
        },
        DagNode {
            id: "load".to_string(),
            deps: vec!["extract_users".to_string(), "extract_products".to_string()],
            handler_name: "http".to_string(),
            config: serde_json::json!({"method": "POST", "url": "https://api.example.com/load"}),
            on_failure: FailurePolicy::FailFast,
            max_concurrency: None,
            retry: None,
            timeout_ms: None,
        },
    ],
    max_parallel: 8,
};

ctx.register_dag_workflow(dag, 50)?;
```

DAG nodes execute in topological order. Nodes without dependencies start immediately. Nodes with dependencies wait until all predecessors complete. The scheduler uses the same built-in step handlers as declarative workflows (http, transform, llm, tool, etc.).

DAG workflows can also be defined in YAML/JSON using `type: dag` with `nodes` and registered via `DeclarativeWorkflowEngine::register_workflow` — see [Declarative Workflows](declarative-workflows.md#dag-workflows).

### Registration Rules

- All workflows must be registered before `ctx.launch()` is called. Registering after launch returns `DuradxError::AlreadyLaunched`.
- Workflow names must be unique. Duplicate registration returns `DuradxError::ConflictingRegistration`.
- If a `display_name` is provided, both the FQN and the display name are added to the name map. Either can be used to invoke the workflow.

## Execution

### run_workflow

Start a workflow and get a handle:

```rust
let handle = ctx.run_workflow(
    "my_workflow",
    &serde_json::to_string(&"hello")?,
    vec![],
).await?;
```

Parameters:

| Parameter | Type | Description |
|-----------|------|-------------|
| `workflow_name` | `&str` | Name or display name of the registered workflow. |
| `input` | `&str` | JSON-encoded workflow input. |
| `options` | `Vec<WorkflowOption>` | Optional configuration for this invocation. |

Returns a `Box<dyn WorkflowHandle>`.

### run_workflow_typed

Start a workflow with typed input, returning a `TypedWorkflowHandle<O>`:

```rust
let handle: TypedWorkflowHandle<String> = ctx.run_workflow_typed(
    "my_workflow",
    "hello".to_string(),
    vec![],
).await?;

let result: String = handle.get_result().await?;
```

### WorkflowOption

Options passed to `run_workflow` or `run_workflow_typed`:

| Variant | Description |
|---------|-------------|
| `WithWorkflowID(String)` | Use a specific workflow ID instead of auto-generating a UUID. |
| `WithQueue(String)` | Place the workflow on a named queue. |
| `WithTimeout(Duration)` | Set a deadline for the workflow. |
| `WithDeduplicationID(String)` | Deduplicate within a queue by this ID. |
| `WithPriority(i32)` | Queue priority (lower = higher priority). |
| `WithQueuePartitionKey(String)` | Partition key for partitioned queues. |
| `WithAuthenticatedUser(String)` | Set the authenticated user for this workflow. |
| `WithAssumedRole(String)` | Set the assumed role. |
| `WithAuthenticatedRoles(Vec<String>)` | Set the authenticated roles. |
| `WithApplicationVersion(String)` | Override the application version for this workflow. |
| `AsRecovery` | Internal flag indicating this is a recovery re-execution. |

### Child Workflows

Workflows can start other workflows from within a workflow function using `WorkflowContext`:

```rust
let child_handle = wf_ctx.run_workflow(
    "child_workflow",
    &serde_json::to_string(&child_input)?,
    vec![WorkflowOption::WithWorkflowID("child-123".to_string())],
).await?;

let child_result = child_handle.get_result_raw().await?;
```

Child workflows are tracked via `parent_workflow_id` in the workflow status. They are independent durable executions -- the parent does not automatically cancel or wait for children unless explicitly coded to do so.

### SubWorkflowConfig and run_subworkflow

For tighter child workflow integration, use `SubWorkflowConfig` and `run_subworkflow()`:

```rust
let config = SubWorkflowConfig {
    workflow_name: "child_workflow".to_string(),
    input: serde_json::to_string(&child_input)?,
    options: vec![WorkflowOption::WithQueue("tasks".to_string())],
};

let child_result: String = wf_ctx.run_subworkflow(&config).await?;
```

`run_subworkflow()` wraps child workflow invocation as a durable step, automatically waiting for the child's result and checkpointing the outcome in the parent workflow.

## Workflow Handles

All workflow invocations return a handle that implements the `WorkflowHandle` trait:

```rust
pub trait WorkflowHandle: Send + Sync {
    fn get_workflow_id(&self) -> &str;
    fn get_result_raw(&self) -> Pin<Box<dyn Future<Output = Result<WorkflowOutcome>>>>;
    fn get_result_raw_with_opts(&self, opts: &[GetResultOption]) -> Pin<Box<dyn Future<Output = Result<WorkflowOutcome>>>>;
    fn get_status_raw(&self) -> Pin<Box<dyn Future<Output = Result<WorkflowStatus>>>>;
}
```

### Handle Types

| Type | Description |
|------|-------------|
| `LocalWorkflowHandle` | Returned when the workflow runs locally. Awaits the in-process result via a oneshot channel, then falls back to DB polling if the channel is dropped. |
| `PollingWorkflowHandle` | Returned for enqueued or recovered workflows. Polls the database until the workflow reaches a terminal status. |
| `TypedWorkflowHandle<R>` | Generic wrapper that deserializes the raw output into type `R`. |

### Getting Results

```rust
// Wait indefinitely for the result (default: 60s timeout, 1s polling)
let outcome = handle.get_result_raw().await?;

// With custom options
let outcome = handle.get_result_raw_with_opts(&[
    with_handle_timeout(Duration::from_secs(120)),
    with_handle_polling_interval(Duration::from_millis(500)),
]).await?;
```

`GetResultOption` functions:

| Function | Description |
|----------|-------------|
| `with_handle_timeout(Duration)` | Maximum time to wait for the result. Default: 60 seconds. |
| `with_handle_polling_interval(Duration)` | How often to poll the DB for status. Default: 1 second. |

### Getting Status

```rust
let status: WorkflowStatus = handle.get_status_raw().await?;
println!("Status: {}", status.status);
println!("Output: {:?}", status.output);
```

## WorkflowStatus

The `WorkflowStatus` struct contains the full state of a workflow:

| Field | Type | Description |
|-------|------|-------------|
| `id` | `String` | Unique workflow identifier. |
| `status` | `String` | Current status string (see status types below). |
| `name` | `String` | Workflow function name. |
| `authenticated_user` | `Option<String>` | User who initiated the workflow. |
| `assumed_role` | `Option<String>` | Role assumed for this execution. |
| `authenticated_roles` | `Option<String>` | JSON array of authenticated roles. |
| `request` | `Option<String>` | Serialized request metadata. |
| `output` | `Option<String>` | Serialized workflow output (on success). |
| `error` | `Option<String>` | Error message (on failure). |
| `executor_id` | `Option<String>` | ID of the executor that ran this workflow. |
| `created_at` | `Option<i64>` | Creation timestamp (epoch ms). |
| `updated_at` | `Option<i64>` | Last update timestamp (epoch ms). |
| `application_version` | `Option<String>` | Application version that created this workflow. |
| `application_id` | `Option<String>` | Application identifier. |
| `recovery_attempts` | `Option<i32>` | Number of recovery attempts so far. |
| `queue_name` | `Option<String>` | Queue the workflow was placed on, if any. |
| `inputs` | `Option<String>` | Serialized workflow input. |
| `started_at_epoch_ms` | `Option<i64>` | When execution started (epoch ms). |
| `deduplication_id` | `Option<String>` | Deduplication ID within its queue. |
| `priority` | `Option<i32>` | Queue priority value. |
| `queue_partition_key` | `Option<String>` | Queue partition key. |
| `forked_from` | `Option<String>` | ID of the workflow this was forked from. |
| `parent_workflow_id` | `Option<String>` | ID of the parent workflow (for child workflows). |
| `workflow_timeout_ms` | `Option<i64>` | Timeout duration in milliseconds. |
| `workflow_deadline_epoch_ms` | `Option<i64>` | Absolute deadline (epoch ms). |

## WorkflowStatusType

| Status | DB String | Description |
|--------|-----------|-------------|
| `Pending` | `"PENDING"` | Workflow is currently executing. |
| `Enqueued` | `"ENQUEUED"` | Workflow is waiting in a queue to be dequeued and executed. |
| `Success` | `"SUCCESS"` | Workflow completed successfully. |
| `Error` | `"ERROR"` | Workflow completed with an error. |
| `Cancelled` | `"CANCELLED"` | Workflow was cancelled via `cancel_workflow`. |
| `MaxRecoveryAttemptsExceeded` | `"MAX_RECOVERY_ATTEMPTS_EXCEEDED"` | Workflow exceeded the configured max recovery attempts and was moved to the dead-letter queue. |

Terminal statuses: Success, Error, Cancelled, MaxRecoveryAttemptsExceeded. These workflows will not be recovered on restart.

## StepInfo

Step execution records can be retrieved for any workflow:

```rust
let steps: Vec<StepInfo> = ctx.get_workflow_steps("wf-123").await?;
```

| Field | Type | Description |
|-------|------|-------------|
| `workflow_uuid` | `String` | Parent workflow ID. |
| `function_id` | `i32` | Step index within the workflow. |
| `function_name` | `String` | Step function name. |
| `output` | `Option<String>` | Serialized step output. |
| `error` | `Option<String>` | Error message if the step failed. |
| `child_workflow_id` | `Option<String>` | ID of a child workflow started by this step. |
| `started_at_epoch_ms` | `Option<i64>` | When the step started. |
| `completed_at_epoch_ms` | `Option<i64>` | When the step completed. |
| `step_id_text` | `Option<String>` | Path-based step ID for DAG/dynamic workflows (e.g. `"dag/node_a/step_1"`). `None` for sequential workflows that use integer step counters. |

## WorkflowContext

`WorkflowContext` is passed to every workflow function. It provides:

| Method | Description |
|--------|-------------|
| `workflow_id()` | Returns the current workflow's ID. |
| `step_id()` | Returns the current step counter value. |
| `is_child_workflow()` | Returns `true` if this workflow was started from within another workflow. |
| `parent_workflow_id()` | Returns the parent workflow's ID, if any. |
| `system_db()` | Access to the underlying `SystemDatabase`. |
| `cancellation_token()` | The `CancellationToken` for this workflow. |
| `application_version()` | The application version string. |
| `application_id()` | The application identifier. |
| `executor_id()` | The executor ID. |
| `list_registered_workflows()` | List all registered workflow entries. |
| `list_registered_queues()` | List all registered queue names. |
| `run_subworkflow(config)` | Start a child workflow and await its result as a durable step. See [Child Workflows](#child-workflows). |
| `step_stream()` | Return a stream handle for writing incremental step output during long-running steps. |
| `expand_steps(steps)` | Dynamically expand a step into multiple sub-steps at runtime. Useful for data-dependent fan-out patterns. |

Step execution methods (`run_as_step`, `go_step`, `select_step`) are covered in the [Steps](steps.md) reference.

Communication methods (`send`, `recv`, `set_event`, `get_event`, `sleep`) are covered in the [Communication](communication.md) reference.

Stream methods (`write_stream`, `close_stream`, `read_stream`, `read_stream_async`) are covered in the [Streams](streams.md) reference.

Lifecycle methods (`cancel_workflow`, `resume_workflow`, `fork_workflow`, `list_workflows`, `retrieve_workflow`) are covered in the [Recovery](recovery.md) reference.

## Patching

The patching system allows safe code migration by marking workflow regions that have changed between versions.

### patch

```rust
if wf_ctx.patch("migration-v2").await? {
    // New code path
    wf_ctx.run_as_step("new_step", &Default::default(), || async {
        Ok(new_logic())
    }).await?;
} else {
    // Old code path (replayed from checkpoint)
    wf_ctx.run_as_step("old_step", &Default::default(), || async {
        Ok(old_logic())
    }).await?;
}
```

`patch(patch_id)` checks whether this workflow should run the new code path or replay the old one:

- If the workflow has no recorded checkpoint for this patch ID, it records `true` and returns `true` (new path).
- If the workflow has a recorded checkpoint, it returns the stored value (replay path).

Requires `Config.enable_patching = true`. Returns `DuradxError::PatchingNotEnabled` otherwise.

### deprecate_patch

```rust
wf_ctx.deprecate_patch("migration-v2").await?;
```

Marks a patch as deprecated. Always records and returns `false`, meaning the old code path is permanently skipped. Use this after all in-flight workflows from the old version have completed.

## Idempotency and Determinism

Workflow functions must be deterministic with respect to their step sequence. On recovery, the workflow function is re-executed from the beginning, but completed steps return their cached results from the database instead of re-running.

Rules:

- The sequence of step calls must be the same on every execution for a given workflow ID.
- Do not branch on non-deterministic values (random numbers, current time) outside of steps.
- Side effects (HTTP calls, file I/O) must be wrapped in steps.
- Use `patch()` when changing the step sequence between application versions.

If a step name mismatch is detected during replay, `DuradxError::UnexpectedStep` is returned.

## Listing and Querying Workflows

From `DuradxContext`:

```rust
// List workflows with filters
let workflows = ctx.list_workflows(&ListWorkflowsInput {
    status: vec!["SUCCESS".to_string()],
    limit: Some(20),
    ..Default::default()
}).await?;

// Get a single workflow by ID
let status = ctx.retrieve_workflow("wf-123").await?;
```

From `WorkflowContext` (inside a workflow):

```rust
let workflows = wf_ctx.list_workflows(&ListWorkflowsInput {
    workflow_name: Some("my_workflow".to_string()),
    ..Default::default()
}).await?;
```

## Related

- [Steps](steps.md) -- step execution, retries, concurrent steps
- [Communication](communication.md) -- send/recv, events, durable sleep
- [Queues](queues.md) -- queue-based workflow execution
- [Recovery](recovery.md) -- startup recovery, cancel, resume, fork
- [Configuration](configuration.md) -- application version and executor ID
- [Error Handling](error-handling.md) -- error types returned by workflow operations