// Tool step handler for declarative workflows.
//
// Executes shell commands or delegates to the HTTP handler for http tool types.

use crate::declarative::expression::ExpressionEvaluator;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;
use tokio::process::Command;

// ---------------------------------------------------------------------------
// Config types
// ---------------------------------------------------------------------------

/// Tool step configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ToolStepConfig {
    /// Tool type: "shell" or "http".
    pub tool_type: String,

    /// Shell command to execute (required when tool_type == "shell").
    #[serde(default)]
    pub command: Option<String>,

    /// Timeout in milliseconds for the tool execution.
    #[serde(default)]
    pub timeout_ms: Option<u64>,

    /// HTTP config (passed through when tool_type == "http").
    /// Contains the same fields as an http step config.
    #[serde(default)]
    pub http: Option<Value>,
}

// ---------------------------------------------------------------------------
// Handler
// ---------------------------------------------------------------------------

/// Handler for the "tool" step type.
///
/// Supports two tool types:
/// - **shell**: Runs a shell command via `tokio::process::Command` with an
///   optional timeout. Returns `{stdout, stderr, exit_code}`.
/// - **http**: Delegates to the existing `HttpStepHandler`.
pub struct ToolStepHandler;

impl ToolStepHandler {
    /// Create a new tool step handler.
    pub fn new() -> Self {
        Self
    }
}

impl Default for ToolStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for ToolStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: ToolStepConfig = serde_json::from_value(ctx.config.clone()).map_err(|e| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: format!("invalid tool config: {e}"),
            }
        })?;

        match config.tool_type.as_str() {
            "shell" => self.execute_shell(&ctx, &config).await,
            "http" => self.execute_http(&ctx, &config).await,
            other => Err(DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: format!("unknown tool_type: {other} (expected 'shell' or 'http')"),
            }),
        }
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let parsed: ToolStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid tool config: {e}"))
        })?;

        match parsed.tool_type.as_str() {
            "shell" => {
                if parsed.command.is_none() {
                    return Err(DuradxError::DeclarativeValidation(
                        "tool_type 'shell' requires a 'command' field".to_string(),
                    ));
                }
            }
            "http" => {
                if parsed.http.is_none() {
                    return Err(DuradxError::DeclarativeValidation(
                        "tool_type 'http' requires an 'http' config field".to_string(),
                    ));
                }
            }
            other => {
                return Err(DuradxError::DeclarativeValidation(format!(
                    "unknown tool_type: {other} (expected 'shell' or 'http')"
                )));
            }
        }

        Ok(())
    }
}

impl ToolStepHandler {
    /// Execute a shell command with optional timeout.
    async fn execute_shell(
        &self,
        ctx: &StepExecutionContext<'_>,
        config: &ToolStepConfig,
    ) -> Result<Value> {
        tracing::warn!(
            step = %ctx.step_name,
            "executing shell tool step — shell execution is enabled for this workflow"
        );

        let command_tmpl = config.command.as_deref().ok_or_else(|| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: "shell tool requires a 'command' field".to_string(),
            }
        })?;

        // Evaluate expressions in the command string
        let command_str =
            match ExpressionEvaluator::evaluate_string(command_tmpl, ctx.expr_ctx)? {
                Value::String(s) => s,
                other => other.to_string(),
            };

        let timeout = config
            .timeout_ms
            .or(ctx.timeout_ms)
            .map(Duration::from_millis);

        // Capture for the durable step closure
        let step_name = format!("tool_shell_{}", ctx.step_name);
        let step_config = StepConfig::default();

        let result = ctx
            .workflow_ctx
            .run_as_step(&step_name, &step_config, move || {
                let command_str = command_str.clone();
                let timeout = timeout;

                async move {
                    let child = Command::new("sh")
                        .arg("-c")
                        .arg(&command_str)
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::piped())
                        .spawn()
                        .map_err(|e| {
                            DuradxError::DeclarativeStepExecution {
                                step_name: "shell".to_string(),
                                message: format!("failed to spawn command: {e}"),
                            }
                        })?;

                    let output = if let Some(dur) = timeout {
                        match tokio::time::timeout(dur, child.wait_with_output()).await {
                            Ok(result) => result.map_err(|e| {
                                DuradxError::DeclarativeStepExecution {
                                    step_name: "shell".to_string(),
                                    message: format!("command execution error: {e}"),
                                }
                            })?,
                            Err(_) => {
                                return Err(DuradxError::DeclarativeStepExecution {
                                    step_name: "shell".to_string(),
                                    message: format!(
                                        "command timed out after {}ms",
                                        dur.as_millis()
                                    ),
                                });
                            }
                        }
                    } else {
                        child.wait_with_output().await.map_err(|e| {
                            DuradxError::DeclarativeStepExecution {
                                step_name: "shell".to_string(),
                                message: format!("command execution error: {e}"),
                            }
                        })?
                    };

                    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
                    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
                    let exit_code = output.status.code().unwrap_or(-1);

                    Ok(serde_json::json!({
                        "stdout": stdout,
                        "stderr": stderr,
                        "exit_code": exit_code,
                    }))
                }
            })
            .await?;

        Ok(result)
    }

    /// Delegate to the HTTP step handler for http tool type.
    async fn execute_http(
        &self,
        ctx: &StepExecutionContext<'_>,
        config: &ToolStepConfig,
    ) -> Result<Value> {
        let http_config = config.http.as_ref().ok_or_else(|| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: "http tool requires an 'http' config field".to_string(),
            }
        })?;

        // Create an HttpStepHandler and delegate
        let handler = crate::declarative::handlers::http::HttpStepHandler::new();
        let http_ctx = StepExecutionContext::new(
            ctx.step_name,
            http_config,
            ctx.expr_ctx,
            ctx.workflow_ctx,
            config.timeout_ms.or(ctx.timeout_ms),
        );

        handler.execute(http_ctx).await
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_tool_handler_default() {
        let _handler = ToolStepHandler::default();
    }

    #[test]
    fn test_validate_config_shell_valid() {
        let handler = ToolStepHandler::new();
        let config = json!({
            "tool_type": "shell",
            "command": "echo hello",
            "timeout_ms": 5000
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_shell_missing_command() {
        let handler = ToolStepHandler::new();
        let config = json!({
            "tool_type": "shell"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_http_valid() {
        let handler = ToolStepHandler::new();
        let config = json!({
            "tool_type": "http",
            "http": {
                "method": "GET",
                "url": "https://api.example.com/health"
            }
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_http_missing_http() {
        let handler = ToolStepHandler::new();
        let config = json!({
            "tool_type": "http"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_unknown_tool_type() {
        let handler = ToolStepHandler::new();
        let config = json!({
            "tool_type": "unknown"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_invalid() {
        let handler = ToolStepHandler::new();
        let config = json!({"invalid": "config"});
        assert!(handler.validate_config(&config).is_err());
    }
}
