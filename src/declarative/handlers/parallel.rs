// Parallel step handler for declarative workflows.
//
// Executes multiple steps concurrently and collects their outputs.

use crate::declarative::definition::ParallelStepConfig;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use async_trait::async_trait;
use serde_json::Value;

/// Handler for parallel step type.
///
/// Executes multiple branch steps concurrently. Each branch is a step that
/// will be executed in parallel with the others. The output contains the
/// results from all branches keyed by their step names.
///
/// Note: Actual parallel execution is handled by the engine, which executes
/// the branch steps using tokio::join! or similar. This handler primarily
/// validates the configuration and provides metadata.
///
/// Example configuration:
/// ```yaml
/// - name: fetch_all_data
///   type: parallel
///   config:
///     branches:
///       - name: fetch_users
///         type: http
///         config:
///           method: GET
///           url: "https://api.example.com/users"
///       - name: fetch_products
///         type: http
///         config:
///           method: GET
///           url: "https://api.example.com/products"
///       - name: fetch_orders
///         type: http
///         config:
///           method: GET
///           url: "https://api.example.com/orders"
/// ```
pub struct ParallelStepHandler;

impl ParallelStepHandler {
    /// Create a new parallel step handler.
    pub fn new() -> Self {
        Self
    }
}

impl Default for ParallelStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for ParallelStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: ParallelStepConfig =
            serde_json::from_value(ctx.config.clone()).map_err(|e| {
                DuradxError::DeclarativeStepExecution {
                    step_name: ctx.step_name.to_string(),
                    message: format!("invalid parallel config: {e}"),
                }
            })?;

        // The parallel handler returns metadata about the parallel execution.
        // Actual branch execution is handled by the declarative engine which
        // will execute each branch step and collect results.
        //
        // This approach allows the engine to properly checkpoint each branch
        // step individually for durability.

        let branch_names: Vec<String> = config.branches.iter().map(|b| b.name.clone()).collect();

        // Return parallel step metadata
        // The engine will populate "results" with actual branch outputs
        Ok(serde_json::json!({
            "type": "parallel",
            "branches": branch_names,
            "branch_count": config.branches.len()
        }))
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let parsed: ParallelStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid parallel config: {e}"))
        })?;

        if parsed.branches.is_empty() {
            return Err(DuradxError::DeclarativeValidation(
                "parallel branches cannot be empty".to_string(),
            ));
        }

        Ok(())
    }
}

/// Get the branch steps from a parallel configuration.
pub fn get_branches(config: &ParallelStepConfig) -> &[crate::declarative::definition::StepDefinition] {
    &config.branches
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_parallel_handler_default() {
        let _handler = ParallelStepHandler::default();
    }

    #[test]
    fn test_validate_config_valid() {
        let handler = ParallelStepHandler::new();
        let config = json!({
            "branches": [
                {
                    "name": "branch1",
                    "type": "log",
                    "config": {"message": "Branch 1"}
                },
                {
                    "name": "branch2",
                    "type": "log",
                    "config": {"message": "Branch 2"}
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_single_branch() {
        let handler = ParallelStepHandler::new();
        let config = json!({
            "branches": [
                {
                    "name": "only_branch",
                    "type": "http",
                    "config": {
                        "method": "GET",
                        "url": "https://api.example.com/data"
                    }
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_empty_branches() {
        let handler = ParallelStepHandler::new();
        let config = json!({
            "branches": []
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_invalid() {
        let handler = ParallelStepHandler::new();
        let config = json!({
            "wrong_field": []
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_multiple_types() {
        let handler = ParallelStepHandler::new();
        let config = json!({
            "branches": [
                {
                    "name": "fetch_data",
                    "type": "http",
                    "config": {
                        "method": "GET",
                        "url": "https://api.example.com/data"
                    }
                },
                {
                    "name": "log_start",
                    "type": "log",
                    "config": {"message": "Starting parallel operation"}
                },
                {
                    "name": "transform_input",
                    "type": "transform",
                    "config": {
                        "output": "${input.data}"
                    }
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_nested_parallel() {
        let handler = ParallelStepHandler::new();
        // Parallel steps can contain other parallel steps (nested parallelism)
        let config = json!({
            "branches": [
                {
                    "name": "outer_branch1",
                    "type": "parallel",
                    "config": {
                        "branches": [
                            {
                                "name": "inner_branch1",
                                "type": "log",
                                "config": {"message": "Inner 1"}
                            }
                        ]
                    }
                },
                {
                    "name": "outer_branch2",
                    "type": "log",
                    "config": {"message": "Outer 2"}
                }
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }
}