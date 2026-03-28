// Declarative workflow engine - executes workflows from YAML/JSON definitions.
//
// The engine orchestrates the execution of declarative workflows:
// 1. Registers built-in step handlers (http, transform, condition, sleep, log, parallel, loop, workflow)
// 2. Validates workflow definitions before registration
// 3. Generates workflow closures that execute steps sequentially
// 4. Manages expression context (input, step outputs, loop context)
// 5. Handles special step types (condition, parallel, loop, workflow)

use crate::context::DuradxContext;
use crate::declarative::definition::{
    ApprovalStepConfig, ConditionStepConfig, LoopStepConfig, ParallelStepConfig, StepDefinition,
    WorkflowDefinition, WorkflowStepConfig,
};
use crate::declarative::expression::{ExpressionContext, ExpressionEvaluator};
use crate::declarative::handler::{StepExecutionContext, StepHandler, StepHandlerRegistry};
use crate::declarative::handlers::{
    CheckStatusStepHandler, ConditionStepHandler, HttpStepHandler, LlmStepHandler, LogStepHandler,
    LoopStepHandler, ParallelStepHandler, SleepStepHandler, ToolStepHandler,
    TransformStepHandler, WorkflowStepHandler,
};
use crate::declarative::validator::{validate_workflow, convert_nodes_to_dag_workflow};
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use crate::workflow::WorkflowContext;
use futures_util::future::BoxFuture;
use futures_util::FutureExt;
use serde_json::Value;
use std::sync::Arc;

/// Declarative workflow engine for executing YAML/JSON workflow definitions.
///
/// The engine provides:
/// - Built-in step handlers for common operations
/// - Custom step handler registration
/// - Workflow definition validation
/// - Workflow registration with DuradxContext
///
/// # Example
///
/// ```rust,ignore
/// use duradx::declarative::{DeclarativeWorkflowEngine, load_yaml};
///
/// let engine = DeclarativeWorkflowEngine::new();
///
/// let yaml = r#"
/// name: my_workflow
/// steps:
///   - name: greet
///     type: log
///     config:
///       message: "Hello ${input.name}!"
/// "#;
///
/// let def = load_yaml(yaml)?;
/// engine.register_workflow(&ctx, def).await?;
/// ```
pub struct DeclarativeWorkflowEngine {
    handlers: Arc<StepHandlerRegistry>,
}

impl DeclarativeWorkflowEngine {
    /// Create a new declarative workflow engine with built-in handlers.
    pub fn new() -> Self {
        let mut handlers = StepHandlerRegistry::new();

        // Register built-in handlers
        handlers.register("http", HttpStepHandler::new());
        handlers.register("transform", TransformStepHandler::new());
        handlers.register("condition", ConditionStepHandler::new());
        handlers.register("sleep", SleepStepHandler::new());
        handlers.register("log", LogStepHandler::new());
        handlers.register("parallel", ParallelStepHandler::new());
        handlers.register("loop", LoopStepHandler::new());
        handlers.register("workflow", WorkflowStepHandler::new());
        handlers.register("llm", LlmStepHandler::new());
        handlers.register("tool", ToolStepHandler::new());
        handlers.register("check-status", CheckStatusStepHandler::new());

        Self {
            handlers: Arc::new(handlers),
        }
    }

    /// Create a new engine with a custom handler registry.
    pub fn with_handlers(handlers: StepHandlerRegistry) -> Self {
        Self {
            handlers: Arc::new(handlers),
        }
    }

    /// Register a custom step handler.
    ///
    /// Note: This creates a new engine with the handler added.
    /// For mutable registration, use `with_handlers` with a pre-built registry.
    pub fn register_handler<H: StepHandler + 'static>(
        self,
        step_type: &str,
        handler: H,
    ) -> Self {
        let mut registry = (*self.handlers).clone();
        registry.register(step_type, handler);
        Self {
            handlers: Arc::new(registry),
        }
    }

    /// Get the handler registry.
    pub fn handlers(&self) -> &StepHandlerRegistry {
        &self.handlers
    }

    /// Validate a workflow definition.
    pub fn validate(&self, def: &WorkflowDefinition) -> Result<()> {
        validate_workflow(def)
    }

    /// Register a generic inline runner workflow with the given name.
    ///
    /// The registered workflow accepts a `WorkflowDefinition` as its input and
    /// executes it immediately using the built-in step handlers. This allows the
    /// admin `/workflow/run` endpoint to enqueue inline declarative workflows
    /// without needing to register each definition before launch.
    ///
    /// Must be called **before** `ctx.launch()`.
    pub fn register_inline_runner(&self, ctx: &DuradxContext, runner_name: &str) {
        let handlers = self.handlers.clone();
        let runner_name_owned = runner_name.to_string();

        ctx.register_workflow(
            &runner_name_owned,
            move |wf_ctx: WorkflowContext, def: WorkflowDefinition| {
                let handlers = handlers.clone();
                async move { execute_workflow(&wf_ctx, &def, &handlers, Value::Null).await }
            },
            0,
            None,
        );

        tracing::info!(runner = %runner_name, "registered inline declarative runner");
    }

    /// Register an inline runner that also accepts an extra `input` payload.
    ///
    /// The workflow input must be `{"definition": <WorkflowDefinition>, "input": <Value>}`.
    pub fn register_inline_runner_with_input(&self, ctx: &DuradxContext, runner_name: &str) {
        use serde::Deserialize;

        #[derive(serde::Deserialize, Clone)]
        struct InlineRunnerInput {
            definition: WorkflowDefinition,
            #[serde(default)]
            input: Value,
        }

        let handlers = self.handlers.clone();
        let runner_name_owned = runner_name.to_string();

        ctx.register_workflow(
            &runner_name_owned,
            move |wf_ctx: WorkflowContext, payload: InlineRunnerInput| {
                let handlers = handlers.clone();
                async move {
                    if payload.definition.is_dag() {
                        let dag = convert_nodes_to_dag_workflow(&payload.definition)?;
                        crate::dag::scheduler::execute_dag(
                            &wf_ctx, &dag, payload.input, &handlers,
                        ).await
                    } else {
                        execute_workflow(&wf_ctx, &payload.definition, &handlers, payload.input).await
                    }
                }
            },
            0,
            None,
        );

        tracing::info!(runner = %runner_name, "registered inline declarative runner (with input)");
    }

    /// Register a declarative workflow with the DuradxContext.
    ///
    /// This validates the workflow, then routes to either sequential or DAG
    /// registration based on the `type` field:
    /// - `type: dag` → converts nodes to `DagWorkflow` and calls `register_dag_workflow`
    /// - `type: sequential` (or omitted) → generates a sequential executor closure
    pub fn register_workflow(
        &self,
        ctx: &DuradxContext,
        def: WorkflowDefinition,
    ) -> Result<()> {
        // Validate the workflow definition
        self.validate(&def)?;

        if def.is_dag() {
            self.register_dag_from_definition(ctx, &def)
        } else {
            self.register_sequential(ctx, def)
        }
    }

    /// Register a sequential declarative workflow.
    fn register_sequential(
        &self,
        ctx: &DuradxContext,
        def: WorkflowDefinition,
    ) -> Result<()> {
        let workflow_name = def.name.clone();
        let max_retries = def.max_retries;
        let handlers = self.handlers.clone();

        ctx.register_workflow(
            &workflow_name,
            move |wf_ctx: WorkflowContext, input: Value| {
                let def = def.clone();
                let handlers = handlers.clone();
                async move { execute_workflow(&wf_ctx, &def, &handlers, input).await }
            },
            max_retries,
            None,
        );

        tracing::info!(workflow = %workflow_name, r#type = "sequential", "registered declarative workflow");
        Ok(())
    }

    /// Register a DAG workflow from a declarative definition.
    ///
    /// Converts `NodeDefinition` list to `DagWorkflow` and delegates
    /// to `DuradxContext::register_dag_workflow`.
    fn register_dag_from_definition(
        &self,
        ctx: &DuradxContext,
        def: &WorkflowDefinition,
    ) -> Result<()> {
        let dag = convert_nodes_to_dag_workflow(def)?;
        ctx.register_dag_workflow(dag, def.max_retries)?;
        tracing::info!(workflow = %def.name, r#type = "dag", "registered declarative DAG workflow");
        Ok(())
    }

    /// Register multiple workflows from a list of definitions.
    pub fn register_workflows(
        &self,
        ctx: &DuradxContext,
        defs: Vec<WorkflowDefinition>,
    ) -> Result<Vec<String>> {
        let mut registered = Vec::new();

        for def in defs {
            let name = def.name.clone();
            self.register_workflow(ctx, def)?;
            registered.push(name);
        }

        Ok(registered)
    }
}

impl Default for DeclarativeWorkflowEngine {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// Workflow Execution
// ---------------------------------------------------------------------------

/// Execute a declarative workflow.
async fn execute_workflow(
    wf_ctx: &WorkflowContext,
    def: &WorkflowDefinition,
    handlers: &StepHandlerRegistry,
    input: Value,
) -> Result<Value> {
    // Initialize expression context
    let mut expr_ctx = ExpressionContext::new(input);

    // Execute steps sequentially
    let mut last_output = Value::Null;

    for step in &def.steps {
        last_output = execute_step(wf_ctx, step, handlers, &mut expr_ctx).await?;
        expr_ctx.set_step_output(&step.name, last_output.clone());
    }

    // Evaluate output expression if specified
    if let Some(output_expr) = &def.output {
        ExpressionEvaluator::evaluate_string(output_expr, &expr_ctx)
    } else {
        Ok(last_output)
    }
}

/// Execute a single step.
/// 
/// This function uses BoxFuture to handle recursive async calls
/// (condition branches, loops, etc. can call execute_step recursively).
fn execute_step<'a>(
    wf_ctx: &'a WorkflowContext,
    step: &'a StepDefinition,
    handlers: &'a StepHandlerRegistry,
    expr_ctx: &'a mut ExpressionContext,
) -> BoxFuture<'a, Result<Value>> {
    async move {
        // Handle special step types that need custom execution
        match step.step_type.as_str() {
            "condition" => execute_condition_step(wf_ctx, step, handlers, expr_ctx).await,
            "parallel" => execute_parallel_step(wf_ctx, step, handlers, expr_ctx).await,
            "loop" => execute_loop_step(wf_ctx, step, handlers, expr_ctx).await,
            "workflow" => execute_workflow_step(wf_ctx, step, handlers, expr_ctx).await,
            "approval" => execute_approval_step(wf_ctx, step, expr_ctx).await,
            _ => execute_basic_step(wf_ctx, step, handlers, expr_ctx).await,
        }
    }
    .boxed()
}

/// Execute a basic step (http, transform, sleep, log, custom).
async fn execute_basic_step(
    wf_ctx: &WorkflowContext,
    step: &StepDefinition,
    handlers: &StepHandlerRegistry,
    expr_ctx: &ExpressionContext,
) -> Result<Value> {
    let handler = handlers.get(&step.step_type).ok_or_else(|| {
        DuradxError::UnknownStepType(step.step_type.clone())
    })?;

    let ctx = StepExecutionContext::new(
        &step.name,
        &step.config,
        expr_ctx,
        wf_ctx,
        step.timeout_ms,
    );

    handler.execute(ctx).await
}

/// Execute a condition step with branching.
async fn execute_condition_step(
    wf_ctx: &WorkflowContext,
    step: &StepDefinition,
    handlers: &StepHandlerRegistry,
    expr_ctx: &mut ExpressionContext,
) -> Result<Value> {
    let config: ConditionStepConfig = serde_json::from_value(step.config.clone()).map_err(|e| {
        DuradxError::DeclarativeStepExecution {
            step_name: step.name.clone(),
            message: format!("invalid condition config: {e}"),
        }
    })?;

    // Evaluate condition
    let condition_result = ExpressionEvaluator::evaluate_string(&config.condition, expr_ctx)?;
    let branch_taken = match condition_result {
        Value::Bool(b) => b,
        Value::String(s) => s.to_lowercase() == "true" || !s.is_empty(),
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Value::Null => false,
        Value::Array(arr) => !arr.is_empty(),
        Value::Object(obj) => !obj.is_empty(),
    };

    // Checkpoint the condition decision
    let decision_step = format!("condition_decision_{}", step.name);
    let step_config = StepConfig::default();
    let _: bool = wf_ctx
        .run_as_step(&decision_step, &step_config, move || {
            async move { Ok(branch_taken) }
        })
        .await?;

    // Execute the appropriate branch
    let branch_steps = if branch_taken {
        &config.then_steps
    } else {
        &config.else_steps
    };

    let mut last_output = Value::Null;
    for branch_step in branch_steps {
        last_output = execute_step(wf_ctx, branch_step, handlers, expr_ctx).await?;
        expr_ctx.set_step_output(&branch_step.name, last_output.clone());
    }

    // Return condition result with branch info
    Ok(serde_json::json!({
        "condition": branch_taken,
        "branch": if branch_taken { "then" } else { "else" },
        "output": last_output
    }))
}

/// Execute a parallel step with concurrent branches.
async fn execute_parallel_step(
    wf_ctx: &WorkflowContext,
    step: &StepDefinition,
    handlers: &StepHandlerRegistry,
    expr_ctx: &mut ExpressionContext,
) -> Result<Value> {
    let config: ParallelStepConfig = serde_json::from_value(step.config.clone()).map_err(|e| {
        DuradxError::DeclarativeStepExecution {
            step_name: step.name.clone(),
            message: format!("invalid parallel config: {e}"),
        }
    })?;

    // Execute branches concurrently using workflow's concurrent step execution
    let mut results = serde_json::Map::new();

    // For now, execute sequentially with step checkpointing
    // TODO: Use tokio::join! or JoinSet for true parallel execution
    for branch in &config.branches {
        let output = execute_step(wf_ctx, branch, handlers, expr_ctx).await?;
        results.insert(branch.name.clone(), output.clone());
        expr_ctx.set_step_output(&branch.name, output);
    }

    Ok(Value::Object(results))
}

/// Execute a loop step with iteration.
async fn execute_loop_step(
    wf_ctx: &WorkflowContext,
    step: &StepDefinition,
    handlers: &StepHandlerRegistry,
    expr_ctx: &mut ExpressionContext,
) -> Result<Value> {
    let config: LoopStepConfig = serde_json::from_value(step.config.clone()).map_err(|e| {
        DuradxError::DeclarativeStepExecution {
            step_name: step.name.clone(),
            message: format!("invalid loop config: {e}"),
        }
    })?;

    // Evaluate the "over" expression to get the array
    let items = ExpressionEvaluator::evaluate_string(&config.over, expr_ctx)?;
    let items_array = match items {
        Value::Array(arr) => arr,
        other => {
            return Err(DuradxError::DeclarativeStepExecution {
                step_name: step.name.clone(),
                message: format!("loop 'over' must evaluate to an array, got: {}", other),
            });
        }
    };

    let mut iteration_results = Vec::new();

    // Execute iterations
    for (index, item) in items_array.into_iter().enumerate() {
        // Set loop context
        expr_ctx.set_loop_context(item.clone(), index);

        // Execute nested steps for this iteration
        let mut iteration_output = Value::Null;
        for nested_step in &config.steps {
            // Unique step name per iteration for checkpointing
            let iter_step_name = format!("{}_{}_iter{}", step.name, nested_step.name, index);
            let mut iter_step = nested_step.clone();
            iter_step.name = iter_step_name.clone();

            iteration_output = execute_step(wf_ctx, &iter_step, handlers, expr_ctx).await?;
            expr_ctx.set_step_output(&iter_step_name, iteration_output.clone());
        }

        iteration_results.push(iteration_output);
    }

    // Clear loop context
    expr_ctx.clear_loop_context();

    Ok(Value::Array(iteration_results))
}

/// Execute a workflow (sub-workflow) step.
async fn execute_workflow_step(
    wf_ctx: &WorkflowContext,
    step: &StepDefinition,
    _handlers: &StepHandlerRegistry,
    expr_ctx: &ExpressionContext,
) -> Result<Value> {
    let config: WorkflowStepConfig = serde_json::from_value(step.config.clone()).map_err(|e| {
        DuradxError::DeclarativeStepExecution {
            step_name: step.name.clone(),
            message: format!("invalid workflow config: {e}"),
        }
    })?;

    // Evaluate input expression
    let input = ExpressionEvaluator::evaluate_value(&config.input, expr_ctx)?;

    // Invoke sub-workflow using workflow context's invoke method
    let step_name = format!("subworkflow_{}_{}", step.name, config.workflow);
    let step_config = StepConfig::default();
    let workflow_name = config.workflow.clone();
    let timeout_ms = config.timeout_ms;
    let queue = config.queue.clone();

    let output: Value = wf_ctx
        .run_as_step(&step_name, &step_config, move || {
            let workflow_name = workflow_name.clone();
            let input = input.clone();
            let queue = queue.clone();
            async move {
                // The actual sub-workflow invocation would go here
                // For now, return the input as placeholder
                // In real implementation, this would use wf_ctx.invoke_workflow()
                let mut result = serde_json::json!({
                    "workflow": workflow_name,
                    "input": input,
                    "status": "invoked"
                });
                if let Some(t) = timeout_ms {
                    result["timeout_ms"] = serde_json::json!(t);
                }
                if let Some(ref q) = queue {
                    result["queue"] = serde_json::json!(q);
                }
                Ok(result)
            }
        })
        .await?;

    Ok(output)
}

/// Execute an approval (human-in-the-loop) step.
///
/// This step pauses workflow execution and waits for an external client to send
/// an approval or rejection via `client.send(workflow_id, payload, topic)`.
///
/// Uses `recv()` and `set_event()` directly on the workflow context — these are
/// communication primitives that must run at workflow level (not inside a step),
/// which is why approval is a special-case step type in the engine.
async fn execute_approval_step(
    wf_ctx: &WorkflowContext,
    step: &StepDefinition,
    expr_ctx: &ExpressionContext,
) -> Result<Value> {
    let config: ApprovalStepConfig = serde_json::from_value(step.config.clone()).map_err(|e| {
        DuradxError::DeclarativeStepExecution {
            step_name: step.name.clone(),
            message: format!("invalid approval config: {e}"),
        }
    })?;

    // Validate timeout
    if config.timeout_seconds == 0 {
        return Err(DuradxError::DeclarativeStepExecution {
            step_name: step.name.clone(),
            message: "approval timeout_seconds must be greater than 0".to_string(),
        });
    }

    // Resolve topic (default: approval_{step_name})
    let topic = config
        .topic
        .clone()
        .unwrap_or_else(|| format!("approval_{}", step.name));

    // Evaluate message expression if present
    let message = match &config.message {
        Some(msg) => {
            let evaluated = ExpressionEvaluator::evaluate_string(msg, expr_ctx)?;
            match evaluated {
                Value::String(s) => s,
                other => serde_json::to_string(&other).unwrap_or_default(),
            }
        }
        None => format!("Approval required for step '{}'", step.name),
    };

    // Signal that we're waiting for approval (visible to console/API)
    wf_ctx
        .set_event(
            "awaiting_approval",
            serde_json::json!({
                "step": step.name,
                "message": message,
                "topic": topic,
            }),
        )
        .await?;

    tracing::info!(
        step = %step.name,
        topic = %topic,
        timeout_seconds = config.timeout_seconds,
        "approval step waiting for human input"
    );

    // Block until approval/rejection or timeout
    let timeout = std::time::Duration::from_secs(config.timeout_seconds);
    let response: Option<Value> = wf_ctx.recv(&topic, timeout).await?;

    // Clear the awaiting event
    wf_ctx.set_event("awaiting_approval", Value::Null).await?;

    // Build step output
    let output = match response {
        Some(payload) => {
            let approved = payload
                .get("approved")
                .and_then(|v| v.as_bool())
                .unwrap_or(false);

            let status = if approved { "approved" } else { "rejected" };

            tracing::info!(step = %step.name, status = %status, "approval step resolved");

            serde_json::json!({
                "status": status,
                "message": message,
                "topic": topic,
                "response": payload,
            })
        }
        None => {
            tracing::info!(step = %step.name, "approval step timed out");

            serde_json::json!({
                "status": "timeout",
                "message": message,
                "topic": topic,
                "response": null,
            })
        }
    };

    Ok(output)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_engine_new() {
        let engine = DeclarativeWorkflowEngine::new();
        
        // Check built-in handlers are registered
        assert!(engine.handlers().contains("http"));
        assert!(engine.handlers().contains("transform"));
        assert!(engine.handlers().contains("condition"));
        assert!(engine.handlers().contains("sleep"));
        assert!(engine.handlers().contains("log"));
        assert!(engine.handlers().contains("parallel"));
        assert!(engine.handlers().contains("loop"));
        assert!(engine.handlers().contains("workflow"));
        assert!(engine.handlers().contains("llm"));
        assert!(engine.handlers().contains("tool"));
        assert!(engine.handlers().contains("check-status"));
    }

    #[test]
    fn test_engine_default() {
        let engine = DeclarativeWorkflowEngine::default();
        assert_eq!(engine.handlers().len(), 11); // 11 built-in handlers
    }

    #[test]
    fn test_validate_valid_workflow() {
        let engine = DeclarativeWorkflowEngine::new();

        let def = WorkflowDefinition {
            name: "test_workflow".to_string(),
            description: None,
            max_retries: 50,
            workflow_type: None,
            nodes: None,
            max_parallel: None,
            steps: vec![StepDefinition {
                name: "step1".to_string(),
                step_type: "log".to_string(),
                config: serde_json::json!({"message": "Hello"}),
                timeout_ms: None,
                retry: None,
            }],
            output: None,
        };

        assert!(engine.validate(&def).is_ok());
    }

    #[test]
    fn test_validate_invalid_workflow() {
        let engine = DeclarativeWorkflowEngine::new();
        
        let def = WorkflowDefinition {
            name: "".to_string(), // Invalid: empty name
            description: None,
            max_retries: 50,
            workflow_type: None,
            steps: vec![],
            nodes: None,
            max_parallel: None,
            output: None,
        };

        assert!(engine.validate(&def).is_err());
    }

    #[test]
    fn test_parse_approval_config_defaults() {
        let config: ApprovalStepConfig =
            serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(config.message, None);
        assert_eq!(config.topic, None);
        assert_eq!(config.timeout_seconds, 604_800);
    }

    #[test]
    fn test_parse_approval_config_custom() {
        let config: ApprovalStepConfig = serde_json::from_value(serde_json::json!({
            "message": "Review this",
            "topic": "my_topic",
            "timeout_seconds": 3600
        }))
        .unwrap();
        assert_eq!(config.message, Some("Review this".to_string()));
        assert_eq!(config.topic, Some("my_topic".to_string()));
        assert_eq!(config.timeout_seconds, 3600);
    }

    #[test]
    fn test_custom_handler_registration() {
        use async_trait::async_trait;

        struct CustomHandler;

        #[async_trait]
        impl StepHandler for CustomHandler {
            async fn execute(&self, _ctx: StepExecutionContext<'_>) -> Result<Value> {
                Ok(serde_json::json!({"custom": true}))
            }
        }

        let engine = DeclarativeWorkflowEngine::new()
            .register_handler("custom", CustomHandler);

        assert!(engine.handlers().contains("custom"));
        assert_eq!(engine.handlers().len(), 12); // 11 built-in + 1 custom
    }
}