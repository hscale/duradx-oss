// Transform step handler for declarative workflows.
//
// Executes data transformations using expression evaluation.

use crate::declarative::definition::TransformStepConfig;
use crate::declarative::expression::ExpressionEvaluator;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use async_trait::async_trait;
use serde_json::Value;

/// Handler for transform step type.
///
/// Transforms data using expression evaluation. The output field can be:
/// - A string expression: "${input.field}" - returns the evaluated value
/// - An object: {"key": "${input.value}"} - returns object with evaluated values
/// - An array: ["${input.a}", "${input.b}"] - returns array with evaluated values
pub struct TransformStepHandler;

impl TransformStepHandler {
    /// Create a new transform step handler.
    pub fn new() -> Self {
        Self
    }
}

impl Default for TransformStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for TransformStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: TransformStepConfig =
            serde_json::from_value(ctx.config.clone()).map_err(|e| {
                DuradxError::DeclarativeStepExecution {
                    step_name: ctx.step_name.to_string(),
                    message: format!("invalid transform config: {e}"),
                }
            })?;

        // Evaluate the output expression/template
        let result = ExpressionEvaluator::evaluate_value(&config.output, ctx.expr_ctx)?;

        // Transform is a pure computation, checkpoint it as a step
        let step_name = format!("transform_{}", ctx.step_name);
        let step_config = StepConfig::default();
        let output = ctx
            .workflow_ctx
            .run_as_step(&step_name, &step_config, move || {
                let result = result.clone();
                async move { Ok(result) }
            })
            .await?;

        Ok(output)
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let _: TransformStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid transform config: {e}"))
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_transform_handler_default() {
        let _handler = TransformStepHandler::default();
    }

    #[test]
    fn test_validate_config_string_output() {
        let handler = TransformStepHandler::new();
        let config = json!({
            "output": "${input.field}"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_object_output() {
        let handler = TransformStepHandler::new();
        let config = json!({
            "output": {
                "name": "${input.name}",
                "count": "${steps.fetch.output.count}",
                "items": "${input.items}"
            }
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_array_output() {
        let handler = TransformStepHandler::new();
        let config = json!({
            "output": [
                "${input.first}",
                "${input.second}",
                {"nested": "${input.third}"}
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_invalid() {
        let handler = TransformStepHandler::new();
        let config = json!({
            "wrong_field": "value"
        });
        assert!(handler.validate_config(&config).is_err());
    }
}