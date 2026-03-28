// Loop step handler for declarative workflows.
//
// Executes iteration over arrays with optional parallel execution.

use crate::declarative::definition::LoopStepConfig;
use crate::declarative::expression::ExpressionEvaluator;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use async_trait::async_trait;
use serde_json::Value;

/// Handler for loop step type.
///
/// Iterates over an array and executes nested steps for each item.
/// Supports both sequential and parallel execution modes.
///
/// The loop provides access to:
/// - `${loop.item}` - Current item being processed
/// - `${loop.index}` - Zero-based index of current item
///
/// Note: Actual loop execution is handled by the engine, which manages
/// the loop context and executes nested steps. This handler primarily
/// validates the configuration and evaluates the 'over' expression.
///
/// Example configuration:
/// ```yaml
/// - name: process_items
///   type: loop
///   config:
///     over: "${input.items}"
///     item_var: item
///     steps:
///       - name: log_item
///         type: log
///         config:
///           message: "Processing item ${loop.index}: ${loop.item.name}"
///       - name: process
///         type: http
///         config:
///           method: POST
///           url: "https://api.example.com/process"
///           body:
///             item_id: "${loop.item.id}"
///     parallel: false
/// ```
pub struct LoopStepHandler;

impl LoopStepHandler {
    /// Create a new loop step handler.
    pub fn new() -> Self {
        Self
    }
}

impl Default for LoopStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for LoopStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: LoopStepConfig = serde_json::from_value(ctx.config.clone()).map_err(|e| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: format!("invalid loop config: {e}"),
            }
        })?;

        // Evaluate the 'over' expression to get the array
        let items = ExpressionEvaluator::evaluate_string(&config.over, ctx.expr_ctx)?;

        // Verify it's an array
        let items_array = match &items {
            Value::Array(arr) => arr,
            other => {
                return Err(DuradxError::DeclarativeStepExecution {
                    step_name: ctx.step_name.to_string(),
                    message: format!(
                        "loop 'over' expression must evaluate to an array, got: {}",
                        match other {
                            Value::Null => "null",
                            Value::Bool(_) => "boolean",
                            Value::Number(_) => "number",
                            Value::String(_) => "string",
                            Value::Object(_) => "object",
                            Value::Array(_) => "array",
                        }
                    ),
                });
            }
        };

        // The loop handler returns metadata about the loop.
        // Actual iteration execution is handled by the declarative engine which
        // will set up the loop context and execute nested steps for each item.
        //
        // This approach allows the engine to properly checkpoint each iteration
        // step individually for durability.

        let nested_step_names: Vec<String> = config.steps.iter().map(|s| s.name.clone()).collect();

        // Return loop metadata
        Ok(serde_json::json!({
            "type": "loop",
            "item_count": items_array.len(),
            "item_var": config.item_var,
            "parallel": config.parallel,
            "max_concurrency": config.max_concurrency,
            "nested_steps": nested_step_names
        }))
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let parsed: LoopStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid loop config: {e}"))
        })?;

        // Validate 'over' expression is not empty
        if parsed.over.trim().is_empty() {
            return Err(DuradxError::DeclarativeValidation(
                "loop 'over' expression cannot be empty".to_string(),
            ));
        }

        // Validate steps are not empty
        if parsed.steps.is_empty() {
            return Err(DuradxError::DeclarativeValidation(
                "loop steps cannot be empty".to_string(),
            ));
        }

        // Validate item_var is valid identifier
        if !parsed
            .item_var
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_')
        {
            return Err(DuradxError::DeclarativeValidation(format!(
                "loop item_var '{}' must be a valid identifier (alphanumeric and underscore)",
                parsed.item_var
            )));
        }

        // Validate max_concurrency if parallel is enabled
        if parsed.parallel {
            if let Some(max) = parsed.max_concurrency {
                if max == 0 {
                    return Err(DuradxError::DeclarativeValidation(
                        "loop max_concurrency must be greater than 0".to_string(),
                    ));
                }
            }
        }

        Ok(())
    }
}

/// Get the nested steps from a loop configuration.
pub fn get_nested_steps(
    config: &LoopStepConfig,
) -> &[crate::declarative::definition::StepDefinition] {
    &config.steps
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_loop_handler_default() {
        let _handler = LoopStepHandler::default();
    }

    #[test]
    fn test_validate_config_valid_sequential() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "${input.items}",
            "steps": [
                {
                    "name": "process",
                    "type": "log",
                    "config": {"message": "Processing ${loop.item}"}
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_valid_parallel() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "${steps.fetch.output.data}",
            "item_var": "item",
            "parallel": true,
            "max_concurrency": 5,
            "steps": [
                {
                    "name": "process_item",
                    "type": "http",
                    "config": {
                        "method": "POST",
                        "url": "https://api.example.com/process",
                        "body": {"id": "${loop.item.id}"}
                    }
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_custom_item_var() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "${input.users}",
            "item_var": "user",
            "steps": [
                {
                    "name": "greet",
                    "type": "log",
                    "config": {"message": "Hello ${loop.user.name}"}
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_empty_over() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "",
            "steps": [
                {
                    "name": "process",
                    "type": "log",
                    "config": {"message": "test"}
                }
            ]
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_empty_steps() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "${input.items}",
            "steps": []
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_invalid_item_var() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "${input.items}",
            "item_var": "invalid-var",
            "steps": [
                {
                    "name": "process",
                    "type": "log",
                    "config": {"message": "test"}
                }
            ]
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_zero_concurrency() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "${input.items}",
            "parallel": true,
            "max_concurrency": 0,
            "steps": [
                {
                    "name": "process",
                    "type": "log",
                    "config": {"message": "test"}
                }
            ]
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_invalid() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "wrong_field": "value"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_multiple_nested_steps() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "${input.orders}",
            "item_var": "order",
            "steps": [
                {
                    "name": "validate",
                    "type": "transform",
                    "config": {
                        "output": {
                            "valid": true,
                            "order_id": "${loop.order.id}"
                        }
                    }
                },
                {
                    "name": "process",
                    "type": "http",
                    "config": {
                        "method": "POST",
                        "url": "https://api.example.com/orders",
                        "body": "${loop.order}"
                    }
                },
                {
                    "name": "log_result",
                    "type": "log",
                    "config": {
                        "message": "Processed order ${loop.order.id}"
                    }
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_nested_loop() {
        let handler = LoopStepHandler::new();
        // Loops can contain other loops (nested iteration)
        let config = json!({
            "over": "${input.batches}",
            "item_var": "batch",
            "steps": [
                {
                    "name": "inner_loop",
                    "type": "loop",
                    "config": {
                        "over": "${loop.batch.items}",
                        "item_var": "item",
                        "steps": [
                            {
                                "name": "process_item",
                                "type": "log",
                                "config": {"message": "Item: ${loop.item}"}
                            }
                        ]
                    }
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }
}