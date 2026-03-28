// Loop step handler for declarative workflows.
//
// Executes iteration over arrays with support for sequential and parallel execution.

use crate::declarative::definition::LoopStepConfig;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use async_trait::async_trait;
use serde_json::Value;

/// Handler for loop step type.
///
/// Iterates over an array expression and executes nested steps for each item.
/// Supports both sequential and parallel iteration modes.
///
/// Loop context variables available in nested steps:
/// - `${loop.item}` - Current iteration item
/// - `${loop.index}` - Current iteration index (0-based)
///
/// Example configuration (sequential):
/// ```yaml
/// - name: process_items
///   type: loop
///   config:
///     over: "${input.items}"
///     item_var: "item"
///     steps:
///       - name: process_item
///         type: http
///         config:
///           method: POST
///           url: "https://api.example.com/process"
///           body:
///             id: "${loop.item.id}"
///             index: "${loop.index}"
/// ```
///
/// Example configuration (parallel):
/// ```yaml
/// - name: process_items_parallel
///   type: loop
///   config:
///     over: "${input.items}"
///     parallel: true
///     max_concurrency: 5
///     steps:
///       - name: process_item
///         type: http
///         config:
///           method: POST
///           url: "https://api.example.com/process/${loop.item.id}"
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

        // The loop handler returns metadata about the loop configuration.
        // Actual iteration execution is handled by the declarative engine which
        // will:
        // 1. Evaluate the "over" expression to get the array
        // 2. For each item, set loop context and execute nested steps
        // 3. Collect results from all iterations
        //
        // This approach allows the engine to properly checkpoint each iteration
        // and nested step individually for durability.

        let step_names: Vec<String> = config.steps.iter().map(|s| s.name.clone()).collect();

        Ok(serde_json::json!({
            "type": "loop",
            "over": config.over,
            "item_var": config.item_var,
            "parallel": config.parallel,
            "max_concurrency": config.max_concurrency,
            "steps": step_names,
            "step_count": config.steps.len()
        }))
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let parsed: LoopStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid loop config: {e}"))
        })?;

        if parsed.over.is_empty() {
            return Err(DuradxError::DeclarativeValidation(
                "loop 'over' expression cannot be empty".to_string(),
            ));
        }

        if parsed.steps.is_empty() {
            return Err(DuradxError::DeclarativeValidation(
                "loop steps cannot be empty".to_string(),
            ));
        }

        // Validate max_concurrency if parallel mode
        if parsed.parallel {
            if let Some(max) = parsed.max_concurrency {
                if max == 0 {
                    return Err(DuradxError::DeclarativeValidation(
                        "max_concurrency must be greater than 0".to_string(),
                    ));
                }
            }
        }

        Ok(())
    }
}

/// Get the nested steps from a loop configuration.
pub fn get_loop_steps(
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
            "over": "${input.items}",
            "parallel": true,
            "max_concurrency": 5,
            "steps": [
                {
                    "name": "process",
                    "type": "http",
                    "config": {
                        "method": "POST",
                        "url": "https://api.example.com/process/${loop.item.id}"
                    }
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_with_item_var() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "${steps.fetch.output.users}",
            "item_var": "user",
            "steps": [
                {
                    "name": "greet_user",
                    "type": "log",
                    "config": {"message": "Hello ${loop.item.name}"}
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
    fn test_validate_config_multiple_steps() {
        let handler = LoopStepHandler::new();
        let config = json!({
            "over": "${input.orders}",
            "steps": [
                {
                    "name": "validate",
                    "type": "transform",
                    "config": {
                        "output": {
                            "valid": true,
                            "order_id": "${loop.item.id}"
                        }
                    }
                },
                {
                    "name": "process",
                    "type": "http",
                    "config": {
                        "method": "POST",
                        "url": "https://api.example.com/orders/${loop.item.id}/process"
                    }
                },
                {
                    "name": "log_complete",
                    "type": "log",
                    "config": {"message": "Processed order ${loop.item.id}"}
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
            "over": "${input.categories}",
            "steps": [
                {
                    "name": "process_items",
                    "type": "loop",
                    "config": {
                        "over": "${loop.item.products}",
                        "steps": [
                            {
                                "name": "process_product",
                                "type": "log",
                                "config": {"message": "Product: ${loop.item.name}"}
                            }
                        ]
                    }
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }
}