// Condition step handler for declarative workflows.
//
// Executes conditional branching based on expression evaluation.

use crate::declarative::definition::ConditionStepConfig;
use crate::declarative::expression::ExpressionEvaluator;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use async_trait::async_trait;
use serde_json::Value;

/// Handler for condition step type.
///
/// Evaluates a condition expression and executes either then_steps or else_steps
/// based on the result. The condition expression must evaluate to a boolean.
///
/// Example configuration:
/// ```yaml
/// - name: check_status
///   type: condition
///   config:
///     condition: "${steps.fetch.output.status} == 'active'"
///     then_steps:
///       - name: process_active
///         type: log
///         config:
///           message: "Processing active item"
///     else_steps:
///       - name: skip_inactive
///         type: log
///         config:
///           message: "Skipping inactive item"
/// ```
pub struct ConditionStepHandler;

impl ConditionStepHandler {
    /// Create a new condition step handler.
    pub fn new() -> Self {
        Self
    }

    /// Evaluate a condition expression to a boolean.
    fn evaluate_condition(condition: &str, ctx: &StepExecutionContext<'_>) -> Result<bool> {
        let result = ExpressionEvaluator::evaluate_string(condition, ctx.expr_ctx)?;

        match result {
            Value::Bool(b) => Ok(b),
            Value::String(s) => {
                // Handle string comparisons that weren't parsed as expressions
                let lower = s.to_lowercase();
                if lower == "true" {
                    Ok(true)
                } else if lower == "false" {
                    Ok(false)
                } else {
                    // Non-empty string is truthy
                    Ok(!s.is_empty())
                }
            }
            Value::Number(n) => {
                // Non-zero is truthy
                Ok(n.as_f64().map(|f| f != 0.0).unwrap_or(false))
            }
            Value::Null => Ok(false),
            Value::Array(arr) => Ok(!arr.is_empty()),
            Value::Object(obj) => Ok(!obj.is_empty()),
        }
    }
}

impl Default for ConditionStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for ConditionStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: ConditionStepConfig =
            serde_json::from_value(ctx.config.clone()).map_err(|e| {
                DuradxError::DeclarativeStepExecution {
                    step_name: ctx.step_name.to_string(),
                    message: format!("invalid condition config: {e}"),
                }
            })?;

        // Evaluate the condition - checkpoint this decision
        let step_name = format!("condition_{}", ctx.step_name);
        let condition_result = Self::evaluate_condition(&config.condition, &ctx)?;
        let step_config = StepConfig::default();

        let branch_taken = ctx
            .workflow_ctx
            .run_as_step(&step_name, &step_config, move || {
                async move { Ok(condition_result) }
            })
            .await?;

        // Return the branch information and which steps would be executed
        // Note: Actual step execution is handled by the engine, not this handler
        // The handler just evaluates the condition and returns the result
        Ok(serde_json::json!({
            "condition": config.condition,
            "result": branch_taken,
            "branch": if branch_taken { "then" } else { "else" },
            "then_steps": config.then_steps.iter().map(|s| &s.name).collect::<Vec<_>>(),
            "else_steps": config.else_steps.iter().map(|s| &s.name).collect::<Vec<_>>()
        }))
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let _: ConditionStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid condition config: {e}"))
        })?;
        Ok(())
    }
}

/// Get the steps to execute based on condition result.
pub fn get_branch_steps(config: &ConditionStepConfig, condition_result: bool) -> &[crate::declarative::definition::StepDefinition] {
    if condition_result {
        &config.then_steps
    } else {
        &config.else_steps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use serde_json::json;

    #[test]
    fn test_condition_handler_default() {
        let _handler = ConditionStepHandler::default();
    }

    #[test]
    fn test_validate_config_valid() {
        let handler = ConditionStepHandler::new();
        let config = json!({
            "condition": "${input.active} == true",
            "then_steps": [
                {
                    "name": "process",
                    "type": "log",
                    "config": {"message": "active"}
                }
            ],
            "else_steps": []
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_with_else() {
        let handler = ConditionStepHandler::new();
        let config = json!({
            "condition": "${steps.check.output.count} > 0",
            "then_steps": [
                {
                    "name": "has_items",
                    "type": "log",
                    "config": {"message": "Found items"}
                }
            ],
            "else_steps": [
                {
                    "name": "no_items",
                    "type": "log",
                    "config": {"message": "No items found"}
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_invalid() {
        let handler = ConditionStepHandler::new();
        let config = json!({
            "wrong_field": "value"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_missing_then() {
        let handler = ConditionStepHandler::new();
        let config = json!({
            "condition": "${input.active}",
            "else_steps": []
        });
        assert!(handler.validate_config(&config).is_err());
    }
}