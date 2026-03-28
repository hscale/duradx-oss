// Workflow step handler for declarative workflows.
//
// Invokes sub-workflows from within a declarative workflow.

use crate::declarative::definition::WorkflowStepConfig;
use crate::declarative::expression::ExpressionEvaluator;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use async_trait::async_trait;
use serde_json::Value;

/// Handler for workflow (sub-workflow) step type.
///
/// Invokes another registered workflow by name, passing evaluated input
/// and returning the sub-workflow's output.
///
/// The sub-workflow must be registered with the DuradxContext before
/// the parent workflow is executed.
///
/// Example configuration:
/// ```yaml
/// - name: process_order
///   type: workflow
///   config:
///     workflow: "order_processing"
///     input:
///       order_id: "${input.order_id}"
///       customer: "${steps.fetch_customer.output}"
///       items: "${input.line_items}"
/// ```
///
/// The sub-workflow's output is available at `${steps.process_order.output}`.
pub struct WorkflowStepHandler;

impl WorkflowStepHandler {
    /// Create a new workflow step handler.
    pub fn new() -> Self {
        Self
    }
}

impl Default for WorkflowStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for WorkflowStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: WorkflowStepConfig =
            serde_json::from_value(ctx.config.clone()).map_err(|e| {
                DuradxError::DeclarativeStepExecution {
                    step_name: ctx.step_name.to_string(),
                    message: format!("invalid workflow config: {e}"),
                }
            })?;

        // Evaluate the input expression
        let input = ExpressionEvaluator::evaluate_value(&config.input, ctx.expr_ctx)?;

        // The workflow handler returns metadata about the sub-workflow invocation.
        // Actual sub-workflow execution is handled by the declarative engine which
        // will:
        // 1. Look up the workflow by name in the registry
        // 2. Start the sub-workflow with the evaluated input
        // 3. Wait for the sub-workflow to complete
        // 4. Return the sub-workflow's output
        //
        // This approach allows the engine to properly manage the parent-child
        // relationship and checkpoint the invocation for durability.

        let mut result = serde_json::json!({
            "type": "workflow",
            "workflow": config.workflow,
            "input": input,
            "step": ctx.step_name
        });

        if let Some(timeout_ms) = config.timeout_ms {
            result["timeout_ms"] = serde_json::json!(timeout_ms);
        }
        if let Some(ref queue) = config.queue {
            result["queue"] = serde_json::json!(queue);
        }

        Ok(result)
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let parsed: WorkflowStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid workflow config: {e}"))
        })?;

        if parsed.workflow.is_empty() {
            return Err(DuradxError::DeclarativeValidation(
                "workflow name cannot be empty".to_string(),
            ));
        }

        // Validate workflow name format (alphanumeric, underscore, hyphen)
        if !parsed
            .workflow
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '-')
        {
            return Err(DuradxError::DeclarativeValidation(format!(
                "workflow name '{}' contains invalid characters (use alphanumeric, underscore, or hyphen)",
                parsed.workflow
            )));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_workflow_handler_default() {
        let _handler = WorkflowStepHandler::default();
    }

    #[test]
    fn test_validate_config_valid() {
        let handler = WorkflowStepHandler::new();
        let config = json!({
            "workflow": "process_order",
            "input": {
                "order_id": "${input.order_id}"
            }
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_with_complex_input() {
        let handler = WorkflowStepHandler::new();
        let config = json!({
            "workflow": "batch_processor",
            "input": {
                "items": "${input.items}",
                "config": {
                    "max_retries": 3,
                    "timeout_ms": 5000
                },
                "metadata": {
                    "source": "parent_workflow",
                    "timestamp": "${steps.get_time.output.timestamp}"
                }
            }
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_with_default_input() {
        let handler = WorkflowStepHandler::new();
        // input defaults to null when not specified
        let config = json!({
            "workflow": "simple_workflow"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_empty_workflow_name() {
        let handler = WorkflowStepHandler::new();
        let config = json!({
            "workflow": "",
            "input": {}
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_invalid_workflow_name() {
        let handler = WorkflowStepHandler::new();
        let config = json!({
            "workflow": "invalid name!",
            "input": {}
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_missing_workflow() {
        let handler = WorkflowStepHandler::new();
        let config = json!({
            "input": {"key": "value"}
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_invalid() {
        let handler = WorkflowStepHandler::new();
        let config = json!({
            "wrong_field": "value"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_workflow_name_with_hyphen() {
        let handler = WorkflowStepHandler::new();
        let config = json!({
            "workflow": "my-workflow-name",
            "input": {}
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_workflow_name_with_underscore() {
        let handler = WorkflowStepHandler::new();
        let config = json!({
            "workflow": "my_workflow_name",
            "input": {}
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_workflow_name_alphanumeric() {
        let handler = WorkflowStepHandler::new();
        let config = json!({
            "workflow": "workflow123",
            "input": {}
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_pass_entire_input() {
        let handler = WorkflowStepHandler::new();
        // Common pattern: pass the entire input to the sub-workflow
        let config = json!({
            "workflow": "sub_workflow",
            "input": "${input}"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_pass_step_output() {
        let handler = WorkflowStepHandler::new();
        // Common pattern: pass a step's output as sub-workflow input
        let config = json!({
            "workflow": "process_data",
            "input": "${steps.fetch.output.body}"
        });
        assert!(handler.validate_config(&config).is_ok());
    }
}