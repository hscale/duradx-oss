// Validator for declarative workflow definitions.
//
// Validates workflow structure, step types, configurations, and expressions
// before execution to catch errors early.

use crate::dag::{DagNode, DagWorkflow, FailurePolicy, NodeRetryConfig};
use crate::declarative::definition::{
    ConditionStepConfig, HttpStepConfig, LogStepConfig, LoopStepConfig, NodeDefinition,
    ParallelStepConfig, SleepStepConfig, StepDefinition, TransformStepConfig,
    WorkflowDefinition, WorkflowStepConfig,
};
use crate::declarative::handlers::check_status::CheckStatusConfig;
use crate::error::{DuradxError, Result};
use std::collections::HashSet;

/// Built-in step types that are always available.
pub const BUILTIN_STEP_TYPES: &[&str] = &[
    "http",
    "transform",
    "condition",
    "sleep",
    "log",
    "parallel",
    "loop",
    "workflow",
    "check-status",
];

/// Validation context for tracking registered custom handlers.
#[derive(Default)]
pub struct ValidationContext {
    /// Custom step types registered with the engine.
    pub custom_step_types: HashSet<String>,
}

impl ValidationContext {
    pub fn new() -> Self {
        Self::default()
    }

    /// Register a custom step type.
    pub fn register_custom_type(&mut self, step_type: &str) {
        self.custom_step_types.insert(step_type.to_string());
    }

    /// Check if a step type is valid (built-in or custom).
    pub fn is_valid_step_type(&self, step_type: &str) -> bool {
        BUILTIN_STEP_TYPES.contains(&step_type) || self.custom_step_types.contains(step_type)
    }
}

/// Validate a workflow definition.
///
/// Returns Ok(()) if the workflow is valid, or an error describing
/// what's wrong with the definition.
///
/// # Validation Rules
///
/// - Workflow name must not be empty
/// - Steps list must not be empty
/// - Step names must be unique within the workflow
/// - Step types must be known (built-in or custom)
/// - Step configurations must be valid for their type
/// - Expression syntax must be valid
pub fn validate_workflow(def: &WorkflowDefinition) -> Result<()> {
    validate_workflow_with_context(def, &ValidationContext::default())
}

/// Validate a workflow definition with custom step type context.
pub fn validate_workflow_with_context(
    def: &WorkflowDefinition,
    ctx: &ValidationContext,
) -> Result<()> {
    // Validate workflow name
    if def.name.is_empty() {
        return Err(DuradxError::DeclarativeValidation(
            "workflow name cannot be empty".to_string(),
        ));
    }

    // Validate name format (alphanumeric, underscore, hyphen)
    if !def
        .name
        .chars()
        .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
    {
        return Err(DuradxError::DeclarativeValidation(format!(
            "workflow name '{}' contains invalid characters (use alphanumeric, underscore, or hyphen)",
            def.name
        )));
    }

    // Validate workflow type
    if let Some(ref wf_type) = def.workflow_type {
        if wf_type != "sequential" && wf_type != "dag" {
            return Err(DuradxError::DeclarativeValidation(format!(
                "unknown workflow type '{}' (use 'sequential' or 'dag')",
                wf_type
            )));
        }
    }

    // Route validation based on workflow type
    if def.is_dag() {
        validate_dag_definition(def)?;
    } else {
        validate_sequential_definition(def, ctx)?;
    }

    Ok(())
}

/// Validate a sequential workflow definition.
fn validate_sequential_definition(
    def: &WorkflowDefinition,
    ctx: &ValidationContext,
) -> Result<()> {
    if def.steps.is_empty() {
        return Err(DuradxError::DeclarativeValidation(
            "workflow must have at least one step".to_string(),
        ));
    }

    let mut step_names = HashSet::new();
    for step in &def.steps {
        validate_step(step, &mut step_names, ctx)?;
    }

    if let Some(output) = &def.output {
        validate_expression_syntax(output)?;
    }

    Ok(())
}

/// Validate a DAG workflow definition.
///
/// Converts node definitions to a `DagWorkflow` and delegates graph validation
/// (cycle detection, missing deps, duplicate IDs) to `DagWorkflow::validate()`.
fn validate_dag_definition(def: &WorkflowDefinition) -> Result<()> {
    let nodes = def.nodes.as_ref().ok_or_else(|| {
        DuradxError::DeclarativeValidation(
            "DAG workflow requires 'nodes' field".to_string(),
        )
    })?;

    if nodes.is_empty() {
        return Err(DuradxError::DeclarativeValidation(
            "DAG workflow must have at least one node".to_string(),
        ));
    }

    // Convert to DagWorkflow for graph validation (reuse existing logic)
    let dag = convert_nodes_to_dag_workflow(def)?;
    dag.validate().map_err(|e| {
        DuradxError::DeclarativeValidation(format!("DAG validation failed: {e}"))
    })?;

    Ok(())
}

/// Convert `WorkflowDefinition` node definitions to a `DagWorkflow`.
///
/// This is the shared conversion used by both validation and registration.
pub fn convert_nodes_to_dag_workflow(def: &WorkflowDefinition) -> Result<DagWorkflow> {
    let nodes = def.nodes.as_ref().ok_or_else(|| {
        DuradxError::DeclarativeValidation(
            "DAG workflow requires 'nodes' field".to_string(),
        )
    })?;

    let dag_nodes: Vec<DagNode> = nodes
        .iter()
        .map(|n| convert_node_definition(n))
        .collect();

    Ok(DagWorkflow {
        name: def.name.clone(),
        nodes: dag_nodes,
        max_parallel: def.max_parallel.unwrap_or(64),
    })
}

/// Convert a single `NodeDefinition` to a `DagNode`.
fn convert_node_definition(node: &NodeDefinition) -> DagNode {
    let on_failure = match node.on_failure.as_deref() {
        Some("continue") => FailurePolicy::Continue,
        _ => FailurePolicy::FailFast,
    };

    let retry = node.retry.as_ref().map(|r| NodeRetryConfig {
        max_retries: r.max_retries,
        base_interval_ms: r.base_interval_ms,
        max_interval_ms: r.max_interval_ms,
        backoff_factor: r.backoff_factor,
    });

    DagNode {
        id: node.id.clone(),
        deps: node.depends_on.clone(),
        handler_name: node.node_type.clone(),
        config: node.config.clone(),
        on_failure,
        max_concurrency: None,
        retry,
        timeout_ms: node.timeout_ms,
    }
}

/// Validate a single step definition.
fn validate_step(
    step: &StepDefinition,
    step_names: &mut HashSet<String>,
    ctx: &ValidationContext,
) -> Result<()> {
    // Validate step name
    if step.name.is_empty() {
        return Err(DuradxError::DeclarativeValidation(
            "step name cannot be empty".to_string(),
        ));
    }

    // Check for duplicate step names
    if !step_names.insert(step.name.clone()) {
        return Err(DuradxError::DeclarativeValidation(format!(
            "duplicate step name: '{}'",
            step.name
        )));
    }

    // Validate step type is known
    if !ctx.is_valid_step_type(&step.step_type) {
        return Err(DuradxError::UnknownStepType(step.step_type.clone()));
    }

    // Validate step configuration based on type
    validate_step_config(step, step_names, ctx)?;

    // Validate retry configuration if present
    if let Some(retry) = &step.retry {
        if let Some(max_retries) = retry.max_retries {
            if max_retries < 0 {
                return Err(DuradxError::DeclarativeValidation(format!(
                    "step '{}': max_retries cannot be negative",
                    step.name
                )));
            }
        }
        if let Some(backoff) = retry.backoff_factor {
            if backoff < 1.0 {
                return Err(DuradxError::DeclarativeValidation(format!(
                    "step '{}': backoff_factor must be >= 1.0",
                    step.name
                )));
            }
        }
    }

    Ok(())
}

/// Validate step configuration based on step type.
fn validate_step_config(
    step: &StepDefinition,
    step_names: &mut HashSet<String>,
    ctx: &ValidationContext,
) -> Result<()> {
    match step.step_type.as_str() {
        "http" => validate_http_config(step),
        "transform" => validate_transform_config(step),
        "condition" => validate_condition_config(step, step_names, ctx),
        "sleep" => validate_sleep_config(step),
        "log" => validate_log_config(step),
        "parallel" => validate_parallel_config(step, step_names, ctx),
        "loop" => validate_loop_config(step, step_names, ctx),
        "workflow" => validate_workflow_step_config(step),
        "check-status" => validate_check_status_config(step),
        _ => {
            // Custom step types - config is validated by the handler itself
            Ok(())
        }
    }
}

/// Validate HTTP step configuration.
fn validate_http_config(step: &StepDefinition) -> Result<()> {
    let config: HttpStepConfig = step.parse_config().map_err(|e| {
        DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid http config: {e}",
            step.name
        ))
    })?;

    // Validate method
    let valid_methods = ["GET", "POST", "PUT", "DELETE", "PATCH", "HEAD", "OPTIONS"];
    let method = config.method.to_uppercase();
    if !valid_methods.contains(&method.as_str()) {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid HTTP method '{}' (use GET, POST, PUT, DELETE, PATCH, HEAD, OPTIONS)",
            step.name, config.method
        )));
    }

    // Validate URL is not empty
    if config.url.is_empty() {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': url cannot be empty",
            step.name
        )));
    }

    // Validate URL expression syntax
    validate_expression_syntax(&config.url)?;

    // Validate header expressions
    for (_, value) in &config.headers {
        validate_expression_syntax(value)?;
    }

    // Validate response_type
    let valid_response_types = ["json", "text", "binary"];
    if !valid_response_types.contains(&config.response_type.as_str()) {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid response_type '{}' (use json, text, binary)",
            step.name, config.response_type
        )));
    }

    Ok(())
}

/// Validate transform step configuration.
fn validate_transform_config(step: &StepDefinition) -> Result<()> {
    let config: TransformStepConfig = step.parse_config().map_err(|e| {
        DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid transform config: {e}",
            step.name
        ))
    })?;

    // Validate expressions in output
    validate_value_expressions(&config.output)?;

    Ok(())
}

/// Validate condition step configuration.
fn validate_condition_config(
    step: &StepDefinition,
    step_names: &mut HashSet<String>,
    ctx: &ValidationContext,
) -> Result<()> {
    let config: ConditionStepConfig = step.parse_config().map_err(|e| {
        DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid condition config: {e}",
            step.name
        ))
    })?;

    // Validate condition expression
    if config.condition.is_empty() {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': condition cannot be empty",
            step.name
        )));
    }
    validate_expression_syntax(&config.condition)?;

    // Validate then_steps
    if config.then_steps.is_empty() {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': then_steps cannot be empty",
            step.name
        )));
    }

    for nested_step in &config.then_steps {
        validate_step(nested_step, step_names, ctx)?;
    }

    // Validate else_steps (can be empty)
    for nested_step in &config.else_steps {
        validate_step(nested_step, step_names, ctx)?;
    }

    Ok(())
}

/// Validate sleep step configuration.
fn validate_sleep_config(step: &StepDefinition) -> Result<()> {
    let config: SleepStepConfig = step.parse_config().map_err(|e| {
        DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid sleep config: {e}",
            step.name
        ))
    })?;

    if config.duration_ms == 0 {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': duration_ms must be greater than 0",
            step.name
        )));
    }

    Ok(())
}

/// Validate log step configuration.
fn validate_log_config(step: &StepDefinition) -> Result<()> {
    let config: LogStepConfig = step.parse_config().map_err(|e| {
        DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid log config: {e}",
            step.name
        ))
    })?;

    // Validate log level
    let valid_levels = ["debug", "info", "warn", "error", "trace"];
    let level = config.level.to_lowercase();
    if !valid_levels.contains(&level.as_str()) {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid log level '{}' (use debug, info, warn, error, trace)",
            step.name, config.level
        )));
    }

    // Validate message expression
    validate_expression_syntax(&config.message)?;

    Ok(())
}

/// Validate parallel step configuration.
fn validate_parallel_config(
    step: &StepDefinition,
    step_names: &mut HashSet<String>,
    ctx: &ValidationContext,
) -> Result<()> {
    let config: ParallelStepConfig = step.parse_config().map_err(|e| {
        DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid parallel config: {e}",
            step.name
        ))
    })?;

    // Validate branches
    if config.branches.is_empty() {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': parallel branches cannot be empty",
            step.name
        )));
    }

    for branch in &config.branches {
        validate_step(branch, step_names, ctx)?;
    }

    Ok(())
}

/// Validate loop step configuration.
fn validate_loop_config(
    step: &StepDefinition,
    step_names: &mut HashSet<String>,
    ctx: &ValidationContext,
) -> Result<()> {
    let config: LoopStepConfig = step.parse_config().map_err(|e| {
        DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid loop config: {e}",
            step.name
        ))
    })?;

    // Validate over expression
    if config.over.is_empty() {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': loop 'over' expression cannot be empty",
            step.name
        )));
    }
    validate_expression_syntax(&config.over)?;

    // Validate steps
    if config.steps.is_empty() {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': loop steps cannot be empty",
            step.name
        )));
    }

    for nested_step in &config.steps {
        validate_step(nested_step, step_names, ctx)?;
    }

    Ok(())
}

/// Validate workflow (sub-workflow) step configuration.
fn validate_workflow_step_config(step: &StepDefinition) -> Result<()> {
    let config: WorkflowStepConfig = step.parse_config().map_err(|e| {
        DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid workflow config: {e}",
            step.name
        ))
    })?;

    // Validate workflow name
    if config.workflow.is_empty() {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': workflow name cannot be empty",
            step.name
        )));
    }

    // Validate input expressions
    validate_value_expressions(&config.input)?;

    Ok(())
}

/// Validate check-status step configuration.
fn validate_check_status_config(step: &StepDefinition) -> Result<()> {
    let config: CheckStatusConfig = serde_json::from_value(step.config.clone()).map_err(|e| {
        DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid check-status config: {e}",
            step.name
        ))
    })?;

    // Validate tool type
    let valid_tools = ["imagegen", "videogen", "faceswap", "faceswap_video"];
    if !valid_tools.contains(&config.tool.as_str()) {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': invalid check-status tool '{}' (use: {})",
            step.name,
            config.tool,
            valid_tools.join(", ")
        )));
    }

    // Validate task_id_ref is non-empty
    if config.task_id_ref.is_empty() {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': check-status task_id_ref cannot be empty",
            step.name
        )));
    }

    // Validate task_id_ref expression syntax
    validate_expression_syntax(&config.task_id_ref)?;

    // Validate poll_interval_ms
    if config.poll_interval_ms == 0 {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': check-status poll_interval_ms must be > 0",
            step.name
        )));
    }

    // Validate max_attempts
    if config.max_attempts == 0 {
        return Err(DuradxError::DeclarativeValidation(format!(
            "step '{}': check-status max_attempts must be > 0",
            step.name
        )));
    }

    Ok(())
}

/// Validate expression syntax (basic check for balanced ${...}).
fn validate_expression_syntax(text: &str) -> Result<()> {
    let mut depth = 0;
    let mut chars = text.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '$' && chars.peek() == Some(&'{') {
            chars.next(); // consume '{'
            depth += 1;
        } else if c == '}' && depth > 0 {
            depth -= 1;
        }
    }

    if depth != 0 {
        return Err(DuradxError::ExpressionError(format!(
            "unbalanced expression in: {text}"
        )));
    }

    Ok(())
}

/// Validate expressions in a JSON value recursively.
fn validate_value_expressions(value: &serde_json::Value) -> Result<()> {
    match value {
        serde_json::Value::String(s) => validate_expression_syntax(s),
        serde_json::Value::Array(arr) => {
            for v in arr {
                validate_value_expressions(v)?;
            }
            Ok(())
        }
        serde_json::Value::Object(obj) => {
            for (k, v) in obj {
                validate_expression_syntax(k)?;
                validate_value_expressions(v)?;
            }
            Ok(())
        }
        _ => Ok(()),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn make_minimal_workflow() -> WorkflowDefinition {
        WorkflowDefinition {
            name: "test_workflow".to_string(),
            description: None,
            max_retries: 50,
            workflow_type: None,
            steps: vec![StepDefinition {
                name: "step1".to_string(),
                step_type: "log".to_string(),
                config: json!({"message": "hello"}),
                timeout_ms: None,
                retry: None,
            }],
            nodes: None,
            max_parallel: None,
            output: None,
        }
    }

    #[test]
    fn test_validate_minimal_workflow() {
        let def = make_minimal_workflow();
        assert!(validate_workflow(&def).is_ok());
    }

    #[test]
    fn test_validate_empty_name() {
        let mut def = make_minimal_workflow();
        def.name = "".to_string();
        let result = validate_workflow(&def);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("name cannot be empty"));
    }

    #[test]
    fn test_validate_invalid_name_chars() {
        let mut def = make_minimal_workflow();
        def.name = "my workflow!".to_string();
        let result = validate_workflow(&def);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("invalid characters"));
    }

    #[test]
    fn test_validate_empty_steps() {
        let mut def = make_minimal_workflow();
        def.steps = vec![];
        let result = validate_workflow(&def);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("at least one step"));
    }

    #[test]
    fn test_validate_duplicate_step_names() {
        let mut def = make_minimal_workflow();
        def.steps.push(StepDefinition {
            name: "step1".to_string(), // duplicate
            step_type: "log".to_string(),
            config: json!({"message": "world"}),
            timeout_ms: None,
            retry: None,
        });
        let result = validate_workflow(&def);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("duplicate step name"));
    }

    #[test]
    fn test_validate_unknown_step_type() {
        let mut def = make_minimal_workflow();
        def.steps[0].step_type = "unknown_type".to_string();
        let result = validate_workflow(&def);
        assert!(result.is_err());
    }

    #[test]
    fn test_validate_custom_step_type() {
        let mut def = make_minimal_workflow();
        def.steps[0].step_type = "my_custom".to_string();

        // Without registering custom type
        assert!(validate_workflow(&def).is_err());

        // With custom type registered
        let mut ctx = ValidationContext::new();
        ctx.register_custom_type("my_custom");
        assert!(validate_workflow_with_context(&def, &ctx).is_ok());
    }

    #[test]
    fn test_validate_http_config() {
        let mut def = make_minimal_workflow();
        def.steps[0] = StepDefinition {
            name: "http_step".to_string(),
            step_type: "http".to_string(),
            config: json!({
                "method": "GET",
                "url": "https://api.example.com/${input.path}"
            }),
            timeout_ms: None,
            retry: None,
        };
        assert!(validate_workflow(&def).is_ok());
    }

    #[test]
    fn test_validate_http_invalid_method() {
        let mut def = make_minimal_workflow();
        def.steps[0] = StepDefinition {
            name: "http_step".to_string(),
            step_type: "http".to_string(),
            config: json!({
                "method": "INVALID",
                "url": "https://api.example.com"
            }),
            timeout_ms: None,
            retry: None,
        };
        let result = validate_workflow(&def);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("invalid HTTP method"));
    }

    #[test]
    fn test_validate_http_empty_url() {
        let mut def = make_minimal_workflow();
        def.steps[0] = StepDefinition {
            name: "http_step".to_string(),
            step_type: "http".to_string(),
            config: json!({
                "method": "GET",
                "url": ""
            }),
            timeout_ms: None,
            retry: None,
        };
        let result = validate_workflow(&def);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("url cannot be empty"));
    }

    #[test]
    fn test_validate_condition_config() {
        let mut def = make_minimal_workflow();
        def.steps[0] = StepDefinition {
            name: "cond_step".to_string(),
            step_type: "condition".to_string(),
            config: json!({
                "condition": "${input.active} == true",
                "then_steps": [
                    {
                        "name": "then_log",
                        "type": "log",
                        "config": {"message": "active"}
                    }
                ],
                "else_steps": []
            }),
            timeout_ms: None,
            retry: None,
        };
        assert!(validate_workflow(&def).is_ok());
    }

    #[test]
    fn test_validate_loop_config() {
        let mut def = make_minimal_workflow();
        def.steps[0] = StepDefinition {
            name: "loop_step".to_string(),
            step_type: "loop".to_string(),
            config: json!({
                "over": "${input.items}",
                "steps": [
                    {
                        "name": "process",
                        "type": "log",
                        "config": {"message": "${loop.item}"}
                    }
                ]
            }),
            timeout_ms: None,
            retry: None,
        };
        assert!(validate_workflow(&def).is_ok());
    }

    #[test]
    fn test_validate_unbalanced_expression() {
        let result = validate_expression_syntax("${input.field");
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("unbalanced"));
    }

    #[test]
    fn test_validate_nested_expressions() {
        // Valid nested
        assert!(validate_expression_syntax("${steps.${input.step}.output}").is_ok());
    }

    #[test]
    fn test_validate_negative_retries() {
        let mut def = make_minimal_workflow();
        def.steps[0].retry = Some(crate::declarative::definition::RetryDefinition {
            max_retries: Some(-1),
            base_interval_ms: None,
            max_interval_ms: None,
            backoff_factor: None,
        });
        let result = validate_workflow(&def);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("cannot be negative"));
    }

    #[test]
    fn test_validate_dag_workflow() {
        use crate::declarative::definition::NodeDefinition;
        let def = WorkflowDefinition {
            name: "dag_test".to_string(),
            description: None,
            max_retries: 50,
            workflow_type: Some("dag".to_string()),
            steps: vec![],
            nodes: Some(vec![
                NodeDefinition {
                    id: "a".to_string(),
                    node_type: "http".to_string(),
                    config: json!({}),
                    depends_on: vec![],
                    on_failure: None,
                    timeout_ms: None,
                    retry: None,
                },
                NodeDefinition {
                    id: "b".to_string(),
                    node_type: "http".to_string(),
                    config: json!({}),
                    depends_on: vec!["a".to_string()],
                    on_failure: Some("continue".to_string()),
                    timeout_ms: None,
                    retry: None,
                },
            ]),
            max_parallel: Some(4),
            output: None,
        };
        assert!(validate_workflow(&def).is_ok());
    }

    #[test]
    fn test_validate_dag_no_nodes() {
        let def = WorkflowDefinition {
            name: "dag_test".to_string(),
            description: None,
            max_retries: 50,
            workflow_type: Some("dag".to_string()),
            steps: vec![],
            nodes: None,
            max_parallel: None,
            output: None,
        };
        let err = validate_workflow(&def).unwrap_err();
        assert!(err.to_string().contains("requires 'nodes'"));
    }

    #[test]
    fn test_validate_dag_cycle() {
        use crate::declarative::definition::NodeDefinition;
        let def = WorkflowDefinition {
            name: "dag_test".to_string(),
            description: None,
            max_retries: 50,
            workflow_type: Some("dag".to_string()),
            steps: vec![],
            nodes: Some(vec![
                NodeDefinition {
                    id: "a".to_string(),
                    node_type: "http".to_string(),
                    config: json!({}),
                    depends_on: vec!["b".to_string()],
                    on_failure: None,
                    timeout_ms: None,
                    retry: None,
                },
                NodeDefinition {
                    id: "b".to_string(),
                    node_type: "http".to_string(),
                    config: json!({}),
                    depends_on: vec!["a".to_string()],
                    on_failure: None,
                    timeout_ms: None,
                    retry: None,
                },
            ]),
            max_parallel: None,
            output: None,
        };
        let err = validate_workflow(&def).unwrap_err();
        assert!(err.to_string().contains("cycle"));
    }

    #[test]
    fn test_validate_unknown_workflow_type() {
        let mut def = make_minimal_workflow();
        def.workflow_type = Some("unknown".to_string());
        let err = validate_workflow(&def).unwrap_err();
        assert!(err.to_string().contains("unknown workflow type"));
    }

    #[test]
    fn test_validate_invalid_backoff() {
        let mut def = make_minimal_workflow();
        def.steps[0].retry = Some(crate::declarative::definition::RetryDefinition {
            max_retries: Some(3),
            base_interval_ms: None,
            max_interval_ms: None,
            backoff_factor: Some(0.5),
        });
        let result = validate_workflow(&def);
        assert!(result.is_err());
        assert!(result.unwrap_err().to_string().contains("backoff_factor"));
    }
}