// Sleep step handler for declarative workflows.
//
// Executes durable sleep operations using the workflow context.

use crate::declarative::definition::SleepStepConfig;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use async_trait::async_trait;
use serde_json::Value;
use std::time::Duration;

/// Handler for sleep step type.
///
/// Executes a durable sleep that survives process restarts.
/// The sleep duration is specified in milliseconds.
///
/// Example configuration:
/// ```yaml
/// - name: wait_before_retry
///   type: sleep
///   config:
///     duration_ms: 5000
/// ```
pub struct SleepStepHandler;

impl SleepStepHandler {
    /// Create a new sleep step handler.
    pub fn new() -> Self {
        Self
    }
}

impl Default for SleepStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for SleepStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: SleepStepConfig = serde_json::from_value(ctx.config.clone()).map_err(|e| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: format!("invalid sleep config: {e}"),
            }
        })?;

        let duration = Duration::from_millis(config.duration_ms);

        // Execute durable sleep
        ctx.workflow_ctx.sleep(duration).await?;

        // Return sleep information
        Ok(serde_json::json!({
            "slept_ms": config.duration_ms,
            "step": ctx.step_name
        }))
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let parsed: SleepStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid sleep config: {e}"))
        })?;

        if parsed.duration_ms == 0 {
            return Err(DuradxError::DeclarativeValidation(
                "sleep duration_ms must be greater than 0".to_string(),
            ));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_sleep_handler_default() {
        let _handler = SleepStepHandler::default();
    }

    #[test]
    fn test_validate_config_valid() {
        let handler = SleepStepHandler::new();
        let config = json!({
            "duration_ms": 5000
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_small_duration() {
        let handler = SleepStepHandler::new();
        let config = json!({
            "duration_ms": 1
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_zero_duration() {
        let handler = SleepStepHandler::new();
        let config = json!({
            "duration_ms": 0
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_invalid() {
        let handler = SleepStepHandler::new();
        let config = json!({
            "wrong_field": 5000
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_missing_duration() {
        let handler = SleepStepHandler::new();
        let config = json!({});
        assert!(handler.validate_config(&config).is_err());
    }
}