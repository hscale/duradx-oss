# Declarative Workflows

DuraDX supports defining workflows in YAML or JSON format, enabling visual workflow builders and no-code automation tools to create durable workflows without writing Rust code.

## Overview

Declarative workflows provide:

- **YAML/JSON Definition**: Define workflows in human-readable format
- **Full Durability**: Same checkpoint guarantees as programmatic workflows
- **Expression Evaluation**: Dynamic values via `${...}` expressions
- **Built-in Step Types**: http, transform, condition, sleep, log, parallel, loop, workflow (sub-workflow), llm, tool, approval
- **Custom Handlers**: Extend with your own step types
- **Validation**: Comprehensive validation before registration

## Quick Start

### 1. Define a Workflow

Create a file `workflows/order_processor.yaml`:

```yaml
name: order_processor
version: "1.0"
description: Process incoming orders

steps:
  - name: validate_order
    type: http
    config:
      method: POST
      url: "https://api.example.com/validate"
      body:
        order_id: "${input.order_id}"
        items: "${input.items}"

  - name: check_inventory
    type: http
    config:
      method: GET
      url: "https://api.example.com/inventory/${input.product_id}"

  - name: process_result
    type: condition
    config:
      condition: "${steps.check_inventory.output.body.available > 0}"
      then:
        - name: create_shipment
          type: http
          config:
            method: POST
            url: "https://api.example.com/shipments"
            body:
              order_id: "${input.order_id}"
      else:
        - name: notify_backorder
          type: log
          config:
            level: warn
            message: "Order ${input.order_id} is backordered"
```

### 2. Register and Execute

```rust
use duradx::context::DuradxContext;
use duradx::declarative::engine::DeclarativeWorkflowEngine;
use duradx::declarative::loader::WorkflowLoader;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    // Load workflow definition
    let definition = WorkflowLoader::load_file("workflows/order_processor.yaml")?;

    // Create context and engine
    let ctx = DuradxContext::create(config).await?;
    let engine = DeclarativeWorkflowEngine::new();

    // Register workflow
    engine.register_workflow(&ctx, definition).await?;

    // Launch and invoke
    ctx.launch().await?;
    let handle = ctx.invoke_workflow("order_processor", serde_json::json!({
        "order_id": "ORD-123",
        "product_id": "PROD-456",
        "items": [{"sku": "ABC", "qty": 2}]
    })).await?;

    let result = handle.get_result::<serde_json::Value>().await?;
    println!("Result: {:?}", result);

    Ok(())
}
```

## Workflow Definition

### Root Structure

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `name` | string | Yes | Unique workflow identifier |
| `type` | string | No | `"sequential"` (default) or `"dag"` |
| `description` | string | No | Human-readable description |
| `steps` | array | Yes* | Ordered list of steps (*required for sequential workflows) |
| `nodes` | array | Yes* | DAG node definitions (*required for `type: dag` workflows) |
| `max_retries` | integer | No | Maximum recovery retries (default: 50) |
| `max_parallel` | integer | No | Max concurrent DAG nodes (default: 64, DAG only) |
| `output` | string | No | Output expression (default: last step output, sequential only) |
| `retry` | object | No | Default retry configuration |

### Step Definition

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `name` | string | Yes | Unique step identifier |
| `type` | string | Yes | Step type (http, transform, etc.) |
| `config` | object | Yes | Step-specific configuration |
| `retry` | object | No | Override retry configuration |
| `timeout_ms` | integer | No | Step timeout in milliseconds |
| `queue` | string | No | Queue name to run this step's sub-workflow on |

### Retry Configuration

```yaml
retry:
  max_retries: 3
  base_interval_ms: 100
  max_interval_ms: 5000
  backoff_factor: 2.0
```

## Expressions

Expressions use `${...}` syntax to reference dynamic values.

### Available Contexts

| Root | Description | Example |
|------|-------------|---------|
| `input` | Workflow input | `${input.order_id}` |
| `steps` | Previous step outputs | `${steps.validate.output.body.valid}` |
| `loop` | Current loop context | `${loop.item}`, `${loop.index}` |

### Path Navigation

```yaml
# Object field access
"${input.user.name}"

# Array indexing
"${input.items[0].sku}"

# Nested access
"${steps.fetch_order.output.body.customer.address.city}"
```

### String Interpolation

```yaml
message: "Processing order ${input.order_id} for ${input.customer_name}"
url: "https://api.example.com/orders/${input.order_id}/items"
```

### Comparison Expressions

For conditions:

```yaml
condition: "${input.amount > 100}"
condition: "${steps.check.output.body.status == 'approved'}"
condition: "${input.items.length >= 1}"
```

Supported operators: `==`, `!=`, `>`, `<`, `>=`, `<=`

## Step Types

### HTTP Step

Make HTTP requests with full control over method, headers, and body.

```yaml
- name: create_user
  type: http
  config:
    method: POST
    url: "https://api.example.com/users"
    headers:
      Authorization: "Bearer ${input.token}"
      Content-Type: "application/json"
    body:
      name: "${input.name}"
      email: "${input.email}"
    response_type: json  # json (default), text, or binary
  timeout_ms: 30000
```

**Output Structure**:
```json
{
  "status": 201,
  "success": true,
  "body": { "id": "user-123", "name": "John" }
}
```

### Transform Step

Transform data using expressions.

```yaml
- name: prepare_payload
  type: transform
  config:
    output:
      user_id: "${input.id}"
      full_name: "${input.first_name} ${input.last_name}"
      items_count: "${input.items.length}"
      metadata:
        source: "api"
        timestamp: "${input.created_at}"
```

### Condition Step

Branch execution based on conditions.

```yaml
- name: check_eligibility
  type: condition
  config:
    condition: "${input.age >= 18}"
    then:
      - name: approve
        type: transform
        config:
          output:
            status: "approved"
    else:
      - name: reject
        type: transform
        config:
          output:
            status: "rejected"
            reason: "Must be 18 or older"
```

### Sleep Step

Pause execution for a specified duration.

```yaml
- name: wait_for_processing
  type: sleep
  config:
    duration_ms: 5000
```

### Log Step

Log messages at various levels.

```yaml
- name: log_progress
  type: log
  config:
    level: info  # debug, info, warn, error
    message: "Processing item ${loop.index + 1} of ${input.items.length}"
```

### Parallel Step

Execute multiple branches concurrently.

```yaml
- name: fetch_all_data
  type: parallel
  config:
    branches:
      - name: fetch_users
        type: http
        config:
          method: GET
          url: "https://api.example.com/users"
      - name: fetch_products
        type: http
        config:
          method: GET
          url: "https://api.example.com/products"
      - name: fetch_inventory
        type: http
        config:
          method: GET
          url: "https://api.example.com/inventory"
```

**Output**: Array of branch results in order.

### Loop Step

Iterate over arrays with sequential or parallel execution.

**Sequential Loop**:
```yaml
- name: process_items
  type: loop
  config:
    over: "${input.items}"
    item_var: "item"
    parallel: false
    steps:
      - name: process_item
        type: http
        config:
          method: POST
          url: "https://api.example.com/process"
          body:
            item_id: "${loop.item.id}"
            index: "${loop.index}"
```

**Parallel Loop** (with concurrency limit):
```yaml
- name: process_items_parallel
  type: loop
  config:
    over: "${input.items}"
    parallel: true
    max_concurrency: 5
    steps:
      - name: process_item
        type: http
        config:
          method: POST
          url: "https://api.example.com/process"
          body:
            item_id: "${loop.item.id}"
```

**Output**: Array of results from each iteration.

### Workflow Step (Sub-workflow)

Invoke another registered workflow.

```yaml
- name: process_payment
  type: workflow
  config:
    workflow: "payment_processor"
    input:
      amount: "${input.total}"
      currency: "${input.currency}"
      customer_id: "${steps.fetch_customer.output.body.id}"
    wait: true  # Wait for completion (default: true)
```

### LLM Step

Invoke a large language model as a durable step.

```yaml
- name: summarize_text
  type: llm
  config:
    model: "gpt-4o"
    system_prompt: "You are a helpful summarizer."
    prompt: "Summarize the following text: ${input.text}"
    max_tokens: 500
    temperature: 0.3
```

**Output Structure**:
```json
{
  "response": "The text discusses...",
  "model": "gpt-4o",
  "usage": { "prompt_tokens": 42, "completion_tokens": 128 }
}
```

### Tool Step

Execute a registered tool (function) by name with structured input/output.

```yaml
- name: search_database
  type: tool
  config:
    tool: "vector_search"
    input:
      query: "${steps.summarize_text.output.response}"
      top_k: 10
      collection: "documents"
```

**Output Structure**:
```json
{
  "result": { ... },
  "tool": "vector_search",
  "duration_ms": 45
}
```

### Approval Step

Pause workflow execution and wait for external human approval or rejection. Uses durable `recv()` internally — the wait survives process restarts.

```yaml
- name: content_review
  type: approval
  config:
    message: "Please review the generated blog post for ${input.topic}"
    topic: "content_review"
    timeout_seconds: 86400  # 24 hours
```

**Config Fields**:

| Field | Type | Required | Default | Description |
|-------|------|----------|---------|-------------|
| `message` | string | No | `"Approval required for step '{name}'"` | Prompt shown to reviewers (supports expressions) |
| `topic` | string | No | `approval_{step_name}` | Channel name for the approval message |
| `timeout_seconds` | integer | No | `604800` (7 days) | How long to wait before timing out |

**Sending an approval/rejection** (from external client):

```bash
# Via HTTP API (use /notify, not /send — /notify delivers to recv(), /send sets events)
curl -X POST https://duradx.example.com/api/workflows/{workflow_id}/notify \
  -H "Content-Type: application/json" \
  -d '{
    "topic": "content_review",
    "message": {
      "approved": true,
      "approved_by": "editor@example.com",
      "comment": "Looks great, publish it"
    }
  }'
```

```rust
// Via Rust client
client.send(workflow_id, json!({
    "approved": true,
    "approved_by": "editor@example.com",
}), "content_review").await?;
```

**Output Structure**:

```json
// Approved
{
  "status": "approved",
  "message": "Please review the generated blog post for AI",
  "topic": "content_review",
  "response": {
    "approved": true,
    "approved_by": "editor@example.com",
    "comment": "Looks great, publish it"
  }
}

// Rejected
{
  "status": "rejected",
  "message": "...",
  "topic": "content_review",
  "response": { "approved": false, "reason": "Needs revision" }
}

// Timeout (no response within timeout_seconds)
{
  "status": "timeout",
  "message": "...",
  "topic": "content_review",
  "response": null
}
```

**Workflow visibility**: While waiting, the workflow sets an `awaiting_approval` event containing the step name, message, and topic. This event is visible via the console events tab and the `GET /workflows/{id}/events` API. The event is cleared when the step resolves.

**Full example** — content generation with human review:

```yaml
name: content_pipeline
description: Generate content, get human approval, then publish

steps:
  - name: generate
    type: llm
    config:
      model: "gpt-4o"
      prompt: "Write a blog post about ${input.topic}"

  - name: review
    type: approval
    config:
      message: "Review generated blog post for '${input.topic}'"
      topic: "blog_review"
      timeout_seconds: 172800  # 48 hours

  - name: handle_decision
    type: condition
    config:
      condition: "${steps.review.output.status == 'approved'}"
      then:
        - name: publish
          type: http
          config:
            method: POST
            url: "https://api.example.com/posts"
            body:
              content: "${steps.generate.output.response}"
              approved_by: "${steps.review.output.response.approved_by}"
      else:
        - name: log_not_approved
          type: log
          config:
            level: warn
            message: "Content not approved: ${steps.review.output.status}"
```

## DAG Workflows

Set `type: dag` and define `nodes` instead of `steps` to create workflows with explicit dependency graphs. Nodes without `depends_on` start immediately. Nodes with dependencies wait until all listed predecessors complete. The engine validates that the graph is acyclic before execution.

```yaml
name: etl_pipeline
type: dag
max_parallel: 8

nodes:
  - id: extract_users
    type: http
    config:
      method: GET
      url: "https://api.example.com/users"

  - id: extract_products
    type: http
    config:
      method: GET
      url: "https://api.example.com/products"

  - id: transform
    type: transform
    depends_on:
      - extract_users
      - extract_products
    config:
      output:
        users: "${steps.extract_users.output.body}"
        products: "${steps.extract_products.output.body}"

  - id: load
    type: http
    depends_on:
      - transform
    config:
      method: POST
      url: "https://api.example.com/warehouse/load"
      body: "${steps.transform.output}"
    on_failure: continue
    timeout_ms: 30000
```

### Node Definition

| Field | Type | Required | Description |
|-------|------|----------|-------------|
| `id` | string | Yes | Unique node ID (used as `step_id_text` for checkpointing) |
| `type` | string | Yes | Step handler type (http, transform, llm, tool, etc.) |
| `config` | object | No | Handler-specific configuration |
| `depends_on` | string[] | No | Node IDs that must complete before this node runs |
| `on_failure` | string | No | `"fail_fast"` (default) or `"continue"` |
| `timeout_ms` | integer | No | Node execution timeout in milliseconds |
| `retry` | object | No | Per-node retry configuration |

DAG workflows use the same built-in step handlers as sequential workflows. See [DAG Workflows](dag-workflows.md) for the full reference including the Rust API, failure policies, and dynamic expansion.

## Error Handling

### Retry Configuration

Configure retries at workflow or step level:

```yaml
name: resilient_workflow
retry:
  max_retries: 3
  base_interval_ms: 100
  max_interval_ms: 10000
  backoff_factor: 2.0

steps:
  - name: critical_call
    type: http
    config:
      method: POST
      url: "https://api.example.com/critical"
    retry:
      max_retries: 5  # Override workflow default
      base_interval_ms: 500
```

### Timeout Configuration

```yaml
steps:
  - name: slow_operation
    type: http
    timeout_ms: 60000
    config:
      method: GET
      url: "https://api.example.com/slow"
```

## Custom Step Handlers

Extend the engine with custom step types:

```rust
use duradx::declarative::handler::{StepHandler, StepExecutionContext};
use duradx::error::Result;
use async_trait::async_trait;
use serde_json::Value;

pub struct MyCustomHandler;

#[async_trait]
impl StepHandler for MyCustomHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Access config
        let my_value = ctx.config.get("my_field")
            .and_then(|v| v.as_str())
            .unwrap_or("default");

        // Access expression context
        let input_data = ctx.expr_ctx.input.clone();

        // Execute as durable step
        let result = ctx.workflow_ctx
            .step("custom_operation", || async {
                // Your logic here
                Ok(serde_json::json!({ "result": "success" }))
            })
            .await?;

        Ok(result)
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        // Validate configuration
        if config.get("my_field").is_none() {
            return Err(duradx::error::DuradxError::DeclarativeValidation(
                "my_field is required".to_string()
            ));
        }
        Ok(())
    }
}

// Register custom handler
let mut engine = DeclarativeWorkflowEngine::new();
engine.register_handler("my_custom", Box::new(MyCustomHandler));
```

## Validation

Workflows are validated before registration:

- Workflow name format (alphanumeric, underscore, hyphen)
- Unique step names
- Valid step types
- Step configuration correctness
- Expression syntax
- Retry configuration values

```rust
// Validate without registering
let result = engine.validate(&definition);
if let Err(e) = result {
    eprintln!("Validation failed: {}", e);
}
```

## Loading Workflows

### From YAML String

```rust
let yaml = r#"
name: my_workflow
steps:
  - name: step1
    type: transform
    config:
      output: { "hello": "world" }
"#;

let definition = WorkflowLoader::load_yaml(yaml)?;
```

### From JSON String

```rust
let json = r#"{
  "name": "my_workflow",
  "steps": [{
    "name": "step1",
    "type": "transform",
    "config": { "output": { "hello": "world" } }
  }]
}"#;

let definition = WorkflowLoader::load_json(json)?;
```

### From File (Auto-detect)

```rust
// Detects format from extension (.yaml, .yml, .json)
let definition = WorkflowLoader::load_file("workflows/my_workflow.yaml")?;
```

## Best Practices

### 1. Use Meaningful Step Names

```yaml
# Good
- name: fetch_customer_details
- name: validate_payment_method
- name: create_order_shipment

# Avoid
- name: step1
- name: http_call
- name: transform
```

### 2. Structure Complex Workflows

Break complex workflows into sub-workflows:

```yaml
name: order_fulfillment
steps:
  - name: validate
    type: workflow
    config:
      workflow: order_validation
      input: "${input}"

  - name: process_payment
    type: workflow
    config:
      workflow: payment_processing
      input:
        order_id: "${input.order_id}"
        amount: "${steps.validate.output.total}"

  - name: ship
    type: workflow
    config:
      workflow: shipping
      input:
        order_id: "${input.order_id}"
        address: "${input.shipping_address}"
```

### 3. Handle Errors Gracefully

```yaml
- name: risky_operation
  type: http
  retry:
    max_retries: 3
  config:
    method: POST
    url: "https://api.example.com/risky"

- name: check_result
  type: condition
  config:
    condition: "${steps.risky_operation.output.success}"
    then:
      - name: continue_processing
        type: transform
        config:
          output: { "status": "success" }
    else:
      - name: handle_failure
        type: log
        config:
          level: error
          message: "Operation failed: ${steps.risky_operation.output}"
```

### 4. Use Parallel Execution for Independent Operations

```yaml
- name: gather_data
  type: parallel
  config:
    branches:
      - name: user_data
        type: http
        config:
          method: GET
          url: "https://api.example.com/users/${input.user_id}"
      - name: order_history
        type: http
        config:
          method: GET
          url: "https://api.example.com/orders?user=${input.user_id}"
      - name: preferences
        type: http
        config:
          method: GET
          url: "https://api.example.com/preferences/${input.user_id}"
```

### 5. Limit Loop Concurrency

```yaml
- name: process_large_batch
  type: loop
  config:
    over: "${input.items}"
    parallel: true
    max_concurrency: 10  # Prevent overwhelming external services
    steps:
      - name: process_item
        type: http
        config:
          method: POST
          url: "https://api.example.com/process"
```

## Troubleshooting

### Common Errors

**Expression not found**:
```
ExpressionError: unknown root variable: unknown
```
Check that your expression starts with `input`, `steps`, or `loop`.

**Step output not available**:
```
ExpressionError: step 'my_step' output not found
```
Ensure the referenced step executes before the current step.

**Invalid workflow name**:
```
DeclarativeValidation: workflow name contains invalid characters
```
Use only alphanumeric characters, underscores, and hyphens.

**Duplicate step names**:
```
DeclarativeValidation: duplicate step name: 'fetch_data'
```
Each step must have a unique name within the workflow.

## API Reference

See the Rust documentation for detailed API information:

- `duradx::declarative::engine::DeclarativeWorkflowEngine`
- `duradx::declarative::loader::WorkflowLoader`
- `duradx::declarative::definition::WorkflowDefinition`
- `duradx::declarative::handler::StepHandler`
- `duradx::declarative::expression::ExpressionEvaluator`
