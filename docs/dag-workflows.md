# DAG Workflows

Reference for DAG (Directed Acyclic Graph) workflow execution in DuraDX.

## Overview

DAG workflows execute nodes in topological order with bounded parallelism. Unlike sequential workflows where steps run one after another, DAG nodes can run in parallel when their dependencies are satisfied.

Key properties:

- **Topological scheduling** — nodes execute only when all dependencies are complete.
- **Bounded parallelism** — a workflow-level semaphore limits concurrent node executions (default: 64).
- **Failure policies** — per-node control over what happens when a node fails (FailFast or Continue).
- **Path-based step IDs** — each node uses its ID as `step_id_text` for replay-safe checkpointing.
- **Expression data flow** — nodes reference dependency outputs via `${steps.node_id.output}`.

## Defining a DAG Workflow

### Rust API

```rust
use duradx::dag::{DagWorkflow, DagNode, FailurePolicy};

let dag = DagWorkflow {
    name: "ai-app-generator".to_string(),
    nodes: vec![
        DagNode {
            id: "create_repo".to_string(),
            deps: vec![],
            handler_name: "http".to_string(),
            config: serde_json::json!({
                "method": "POST",
                "url": "https://api.github.com/repos"
            }),
            on_failure: FailurePolicy::FailFast,
            max_concurrency: None,
            retry: None,
            timeout_ms: None,
        },
        DagNode {
            id: "generate_backend".to_string(),
            deps: vec!["create_repo".to_string()],
            handler_name: "llm".to_string(),
            config: serde_json::json!({
                "provider": "openai",
                "model": "gpt-4o",
                "messages": [{"role": "user", "content": "Generate backend code"}]
            }),
            on_failure: FailurePolicy::FailFast,
            max_concurrency: None,
            retry: None,
            timeout_ms: Some(120000),
        },
        DagNode {
            id: "generate_frontend".to_string(),
            deps: vec!["create_repo".to_string()],
            handler_name: "llm".to_string(),
            config: serde_json::json!({
                "provider": "openai",
                "model": "gpt-4o",
                "messages": [{"role": "user", "content": "Generate frontend code"}]
            }),
            on_failure: FailurePolicy::FailFast,
            max_concurrency: None,
            retry: None,
            timeout_ms: Some(120000),
        },
        DagNode {
            id: "deploy".to_string(),
            deps: vec!["generate_backend".to_string(), "generate_frontend".to_string()],
            handler_name: "http".to_string(),
            config: serde_json::json!({
                "method": "POST",
                "url": "https://api.example.com/deploy"
            }),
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

### Declarative YAML/JSON

DAG workflows can be defined in YAML or JSON files using `type: dag` and `nodes`:

```yaml
name: ai-app-generator
type: dag
max_parallel: 8

nodes:
  - id: create_repo
    type: http
    config:
      method: POST
      url: "https://api.github.com/repos"
      body: '{"name": "${input.app_name}"}'

  - id: generate_backend
    type: llm
    depends_on: [create_repo]
    config:
      model: gpt-4o
      prompt: "Generate Rust backend for: ${input.spec}"

  - id: generate_frontend
    type: llm
    depends_on: [create_repo]
    config:
      model: gpt-4o
      prompt: "Generate SvelteKit frontend for: ${input.spec}"

  - id: deploy
    type: http
    depends_on: [generate_backend, generate_frontend]
    config:
      method: POST
      url: "https://api.example.com/deploy"
    on_failure: continue
```

Load and register via the declarative engine:

```rust
let engine = DeclarativeWorkflowEngine::new();
let def = WorkflowLoader::load_file("workflows/ai-app-generator.yaml")?;
engine.register_workflow(&ctx, def)?;  // automatically routes to DAG execution
```

Or submit inline via the admin API:

```
curl -X POST http://localhost:3001/workflow/run \
  -H 'Content-Type: application/json' \
  -d '{"definition": {"name": "my_dag", "type": "dag", "nodes": [...]}, "input": {...}}'
```

DAG node definitions use `depends_on` (the YAML/JSON field name) which maps to `deps` in the internal `DagNode` struct. The declarative engine automatically converts between the two formats.

### Node Definition (YAML/JSON)

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `id` | string | Yes | Unique node ID (used as `step_id_text` for checkpointing) |
| `type` | string | Yes | Step handler type (http, transform, llm, tool, etc.) |
| `config` | object | No | Handler-specific configuration |
| `depends_on` | string[] | No | Node IDs that must complete before this node runs |
| `on_failure` | string | No | `"fail_fast"` (default) or `"continue"` |
| `timeout_ms` | integer | No | Node execution timeout in milliseconds |
| `retry` | object | No | Per-node retry configuration |

## DagWorkflow

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `name` | string | required | Unique workflow name. |
| `nodes` | array | required | List of DAG nodes. |
| `max_parallel` | usize | 64 | Maximum concurrent node executions. |

## DagNode

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `id` | string | required | Unique node ID (used as step_id_text for checkpointing). |
| `deps` | string[] | [] | Node IDs that must complete before this node runs. |
| `handler_name` / `type` | string | required | Step handler type (http, transform, llm, tool, etc.). |
| `config` | object | {} | Handler-specific configuration. |
| `on_failure` | string | fail_fast | Failure policy: `fail_fast` or `continue`. |
| `max_concurrency` | usize? | None | Per-node concurrency limit (for future dynamic expansion). |
| `retry` | object? | None | Per-node retry config (max_retries, base_interval_ms, etc.). |
| `timeout_ms` | u64? | None | Node execution timeout in milliseconds. |

## Failure Policies

### FailFast (default)

When a node fails, all in-flight sibling nodes are cancelled and the workflow fails immediately.

### Continue

When a node fails, sibling nodes continue executing. The workflow completes with partial results. Dependent nodes of the failed node are skipped.

## Execution Model

```
create_repo ─────┬──── generate_backend ────┬──── deploy
                  │                          │
                  └──── generate_frontend ───┘
```

1. `create_repo` has no deps — starts immediately.
2. `generate_backend` and `generate_frontend` both depend on `create_repo` — start in parallel when it completes.
3. `deploy` depends on both — starts when both complete.

Each node execution is checkpointed as a durable step using the node's `id` as the `step_id_text`. On replay after a crash, completed nodes return cached results instantly.

## Graph Validation

The DAG is validated at registration time:

- **No duplicate node IDs** — each node must have a unique ID.
- **No missing dependencies** — every dep must reference an existing node ID.
- **No cycles** — Kahn's algorithm detects cycles and returns an error.

## Querying DAG State

Use the state query endpoint to get structured progress:

```
GET /workflows/{id}/state
```

Response:

```json
{
  "workflow_id": "abc-123",
  "name": "ai-app-generator",
  "workflow_type": "dag",
  "status": "PENDING",
  "progress": {
    "total_steps": 4,
    "completed": 2,
    "running": 2,
    "pending": 0,
    "failed": 0,
    "percentage": 0.50
  }
}
```

## Dynamic Step Expansion

Within a DAG workflow (or any workflow), you can dynamically expand a template into N parallel steps:

```rust
let files = vec!["main.rs", "lib.rs", "mod.rs"];
let dynamic_steps: Vec<DynamicStep<String>> = files
    .into_iter()
    .map(|f| DynamicStep {
        suffix: f.to_string(),
        input: f.to_string(),
    })
    .collect();

let result = wf_ctx.expand_steps(
    "generate_file",
    dynamic_steps,
    ExpansionConfig {
        max_concurrency: 10,
        on_failure: FailurePolicy::Continue,
    },
    |wf_ctx, filename| async move {
        Ok(format!("generated {filename}"))
    },
).await?;
```

The expansion list is checkpointed, so on replay the same set of dynamic steps is produced regardless of whether the expansion logic changes.

## Related

- [Declarative Workflows](declarative-workflows.md) — YAML/JSON workflow definitions including DAG type
- [Steps](steps.md) — path-based step IDs and checkpoint mechanics
- [Workflows](workflows.md) — workflow registration and execution
- [Admin API](admin-api.md) — state query endpoint
