// Log step handler for declarative workflows.
//
// Emits log messages at various log levels using tracing.

use crate::declarative::definition::LogStepConfig;
use crate::declarative::expression::ExpressionEvaluator;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use async_trait::async_trait;
use serde_json::Value;

/// Handler for log step type.
///
/// Emits log messages with expression-evaluated content.
/// Supports log levels: debug, info, warn, error, trace.
///
/// Example configuration:
/// ```yaml
/// - name: log_status
///   type: log
///   config:
///     level: info
///     message: "Processing item ${loop.item.id} (${loop.index + 1} of ${input.total})"
/// ```
pub struct LogStepHandler;

impl LogStepHandler {
    /// Create a new log step handler.
    pub fn new() -> Self {
        Self
    }
}

impl Default for LogStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for LogStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: LogStepConfig = serde_json::from_value(ctx.config.clone()).map_err(|e| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: format!("invalid log config: {e}"),
            }
        })?;

        // Evaluate message expression
        let message = match ExpressionEvaluator::evaluate_string(&config.message, ctx.expr_ctx)? {
            Value::String(s) => s,
            other => other.to_string(),
        };

        // Emit log at appropriate level
        let level = config.level.to_lowercase();
        match level.as_str() {
            "trace" => tracing::trace!(step = ctx.step_name, "{}", message),
            "debug" => tracing::debug!(step = ctx.step_name, "{}", message),
            "info" => tracing::info!(step = ctx.step_name, "{}", message),
            "warn" => tracing::warn!(step = ctx.step_name, "{}", message),
            "error" => tracing::error!(step = ctx.step_name, "{}", message),
            _ => tracing::info!(step = ctx.step_name, "{}", message),
        }

        // Log is a pure side effect, but we checkpoint it for determinism
        let step_name = format!("log_{}", ctx.step_name);
        let step_config = StepConfig::default();
        let result = serde_json::json!({
            "level": level,
            "message": message,
            "step": ctx.step_name
        });

        let result_for_closure = result.clone();
        ctx.workflow_ctx
            .run_as_step(&step_name, &step_config, move || {
                let result = result_for_closure.clone();
                async move { Ok(result) }
            })
            .await?;

        Ok(result)
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let parsed: LogStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid log config: {e}"))
        })?;

        // Validate log level
        let valid_levels = ["debug", "info", "warn", "error", "trace"];
        let level = parsed.level.to_lowercase();
        if !valid_levels.contains(&level.as_str()) {
            return Err(DuradxError::DeclarativeValidation(format!(
                "invalid log level '{}' (use debug, info, warn, error, trace)",
                parsed.level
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
    fn test_log_handler_default() {
        let _handler = LogStepHandler::default();
    }

    #[test]
    fn test_validate_config_valid_info() {
        let handler = LogStepHandler::new();
        let config = json!({
            "level": "info",
            "message": "Hello world"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_valid_debug() {
        let handler = LogStepHandler::new();
        let config = json!({
            "level": "debug",
            "message": "Debug message: ${input.value}"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_valid_error() {
        let handler = LogStepHandler::new();
        let config = json!({
            "level": "error",
            "message": "Error occurred: ${steps.previous.output.error}"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_default_level() {
        let handler = LogStepHandler::new();
        // level defaults to "info" when not specified
        let config = json!({
            "message": "Message with default level"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_invalid_level() {
        let handler = LogStepHandler::new();
        let config = json!({
            "level": "invalid",
            "message": "Test message"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_missing_message() {
        let handler = LogStepHandler::new();
        let config = json!({
            "level": "info"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_case_insensitive_level() {
        let handler = LogStepHandler::new();
        let config = json!({
            "level": "WARN",
            "message": "Warning message"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_all_levels() {
        let handler = LogStepHandler::new();
        let levels = ["trace", "debug", "info", "warn", "error"];
        
        for level in levels {
            let config = json!({
                "level": level,
                "message": "Test"
            });
            assert!(handler.validate_config(&config).is_ok(), "Level {} should be valid", level);
        }
    }
}