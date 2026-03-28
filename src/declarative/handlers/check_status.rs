// Check-status step handler for declarative workflows.
//
// Polls an async generation endpoint until completion.
// Used for checking status of ai-image, ai-video, and faceswap tasks.

use crate::declarative::expression::ExpressionEvaluator;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

/// Configuration for the check-status step.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CheckStatusConfig {
    /// Tool type: "imagegen", "videogen", or "faceswap"
    pub tool: String,

    /// Expression referencing the task ID from a previous step.
    /// Example: "${steps.gen_image.body.data.task_id}"
    pub task_id_ref: String,

    /// Milliseconds between polls (default: 3000 for image, 5000 for video)
    #[serde(default = "default_poll_interval")]
    pub poll_interval_ms: u64,

    /// Maximum number of poll attempts before timeout
    #[serde(default = "default_max_attempts")]
    pub max_attempts: u64,

    /// ClipAI backend URL for MCP calls
    #[serde(default)]
    pub be_url: String,
}

fn default_poll_interval() -> u64 {
    3000
}

fn default_max_attempts() -> u64 {
    100
}

/// Handler for check-status step type.
///
/// Durably polls an async generation endpoint (imagegen/videogen/faceswap)
/// until the task completes, fails, or times out. Each poll is checkpointed
/// as a durable sub-step, surviving process restarts.
///
/// Example configuration:
/// ```yaml
/// - name: check_image
///   type: check-status
///   config:
///     tool: imagegen
///     task_id_ref: "${steps.gen_image.body.data.task_id}"
///     poll_interval_ms: 3000
///     max_attempts: 100
///     be_url: "http://127.0.0.1:3456"
/// ```
pub struct CheckStatusStepHandler {
    client: Client,
}

impl CheckStatusStepHandler {
    pub fn new() -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("failed to create HTTP client"),
        }
    }
}

impl Default for CheckStatusStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

/// Extract the final result from a completed check-status response.
fn extract_result(resp: &Value, tool: &str) -> Value {
    let data = &resp["data"];
    match tool {
        "imagegen" => {
            // Image results: extract URL(s) from data
            json!({
                "status": "Completed",
                "tool": tool,
                "output": data.get("output").cloned().unwrap_or(data.clone()),
                "task_id": data.get("task_id").cloned().unwrap_or(Value::Null)
            })
        }
        "videogen" => {
            json!({
                "status": "Completed",
                "tool": tool,
                "output": data.get("output").cloned().unwrap_or(data.clone()),
                "task_id": data.get("task_id").cloned().unwrap_or(Value::Null)
            })
        }
        _ => {
            // Generic: return entire data
            json!({
                "status": "Completed",
                "tool": tool,
                "output": data.clone(),
                "task_id": data.get("task_id").cloned().unwrap_or(Value::Null)
            })
        }
    }
}

#[async_trait]
impl StepHandler for CheckStatusStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: CheckStatusConfig = serde_json::from_value(ctx.config.clone()).map_err(|e| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: format!("invalid check-status config: {e}"),
            }
        })?;

        // Evaluate the task_id expression
        let task_id = match ExpressionEvaluator::evaluate_string(&config.task_id_ref, ctx.expr_ctx)? {
            Value::String(s) => s,
            other => other.to_string().trim_matches('"').to_string(),
        };

        if task_id.is_empty() || task_id == "null" {
            return Err(DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: "task_id resolved to empty or null".to_string(),
            });
        }

        let client = self.client.clone();
        let be_url = config.be_url.clone();
        let tool = config.tool.clone();

        for attempt in 0..config.max_attempts {
            let step_name = format!("poll_{}_{}", ctx.step_name, attempt);
            let step_config = StepConfig::default();
            let poll_body = json!({
                "tool": tool,
                "arguments": {
                    "action": "check_status",
                    "task_id": task_id
                }
            });
            let poll_url = format!("{}/mcp/call", be_url);
            let poll_client = client.clone();

            let resp = ctx
                .workflow_ctx
                .run_as_step(&step_name, &step_config, move || {
                    let poll_url = poll_url.clone();
                    let poll_body = poll_body.clone();
                    let poll_client = poll_client.clone();

                    async move {
                        let r = poll_client
                            .post(&poll_url)
                            .json(&poll_body)
                            .send()
                            .await
                            .map_err(|e| DuradxError::HttpRequest(format!("poll request failed: {e}")))?;

                        let body: Value = r
                            .json()
                            .await
                            .map_err(|e| DuradxError::HttpRequest(format!("poll response parse failed: {e}")))?;

                        Ok(body)
                    }
                })
                .await?;

            // Check status from response
            let status = resp["data"]["status"]
                .as_str()
                .or_else(|| resp["status"].as_str())
                .unwrap_or("InProgress");

            match status {
                "Completed" | "completed" => {
                    return Ok(extract_result(&resp, &config.tool));
                }
                "Failed" | "failed" | "Error" | "error" => {
                    let error_msg = resp["data"]["error"]
                        .as_str()
                        .or_else(|| resp["error"].as_str())
                        .unwrap_or("Task failed without error message");
                    return Err(DuradxError::DeclarativeStepExecution {
                        step_name: ctx.step_name.to_string(),
                        message: format!("{} task failed: {}", config.tool, error_msg),
                    });
                }
                _ => {
                    // Still processing — sleep before next poll
                }
            }

            ctx.workflow_ctx
                .sleep(Duration::from_millis(config.poll_interval_ms))
                .await?;
        }

        Err(DuradxError::DeclarativeStepExecution {
            step_name: ctx.step_name.to_string(),
            message: format!(
                "{} check-status exceeded {} poll attempts (task_id: {})",
                config.tool, config.max_attempts, task_id
            ),
        })
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let parsed: CheckStatusConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid check-status config: {e}"))
        })?;

        // Validate tool type
        let valid_tools = ["imagegen", "videogen", "faceswap", "faceswap_video"];
        if !valid_tools.contains(&parsed.tool.as_str()) {
            return Err(DuradxError::DeclarativeValidation(format!(
                "invalid check-status tool '{}' (use: {})",
                parsed.tool,
                valid_tools.join(", ")
            )));
        }

        // Validate task_id_ref is non-empty
        if parsed.task_id_ref.is_empty() {
            return Err(DuradxError::DeclarativeValidation(
                "check-status task_id_ref cannot be empty".to_string(),
            ));
        }

        // Validate poll_interval_ms
        if parsed.poll_interval_ms == 0 {
            return Err(DuradxError::DeclarativeValidation(
                "check-status poll_interval_ms must be > 0".to_string(),
            ));
        }

        // Validate max_attempts
        if parsed.max_attempts == 0 {
            return Err(DuradxError::DeclarativeValidation(
                "check-status max_attempts must be > 0".to_string(),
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
    fn test_check_status_handler_default() {
        let _handler = CheckStatusStepHandler::default();
    }

    #[test]
    fn test_validate_config_valid_imagegen() {
        let handler = CheckStatusStepHandler::new();
        let config = json!({
            "tool": "imagegen",
            "task_id_ref": "${steps.gen_image.body.data.task_id}",
            "poll_interval_ms": 3000,
            "max_attempts": 100,
            "be_url": "http://127.0.0.1:3456"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_valid_videogen() {
        let handler = CheckStatusStepHandler::new();
        let config = json!({
            "tool": "videogen",
            "task_id_ref": "${steps.gen_video.body.data.task_id}",
            "poll_interval_ms": 5000,
            "max_attempts": 120,
            "be_url": "http://127.0.0.1:3456"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_valid_faceswap() {
        let handler = CheckStatusStepHandler::new();
        let config = json!({
            "tool": "faceswap",
            "task_id_ref": "${steps.swap.body.data.task_id}",
            "be_url": "http://127.0.0.1:3456"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_defaults() {
        let handler = CheckStatusStepHandler::new();
        let config = json!({
            "tool": "imagegen",
            "task_id_ref": "${steps.gen.body.data.task_id}"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_invalid_tool() {
        let handler = CheckStatusStepHandler::new();
        let config = json!({
            "tool": "unknown_tool",
            "task_id_ref": "${steps.gen.body.data.task_id}"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_empty_task_id_ref() {
        let handler = CheckStatusStepHandler::new();
        let config = json!({
            "tool": "imagegen",
            "task_id_ref": ""
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_zero_poll_interval() {
        let handler = CheckStatusStepHandler::new();
        let config = json!({
            "tool": "imagegen",
            "task_id_ref": "${steps.gen.body.data.task_id}",
            "poll_interval_ms": 0
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_zero_max_attempts() {
        let handler = CheckStatusStepHandler::new();
        let config = json!({
            "tool": "imagegen",
            "task_id_ref": "${steps.gen.body.data.task_id}",
            "max_attempts": 0
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_missing_required() {
        let handler = CheckStatusStepHandler::new();
        let config = json!({
            "tool": "imagegen"
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_parse_check_status_config() {
        let config: CheckStatusConfig = serde_json::from_value(json!({
            "tool": "imagegen",
            "task_id_ref": "${steps.gen.body.data.task_id}",
            "poll_interval_ms": 5000,
            "max_attempts": 50,
            "be_url": "http://127.0.0.1:3456"
        })).unwrap();

        assert_eq!(config.tool, "imagegen");
        assert_eq!(config.task_id_ref, "${steps.gen.body.data.task_id}");
        assert_eq!(config.poll_interval_ms, 5000);
        assert_eq!(config.max_attempts, 50);
        assert_eq!(config.be_url, "http://127.0.0.1:3456");
    }

    #[test]
    fn test_parse_check_status_config_defaults() {
        let config: CheckStatusConfig = serde_json::from_value(json!({
            "tool": "videogen",
            "task_id_ref": "${steps.gen.body.data.task_id}"
        })).unwrap();

        assert_eq!(config.poll_interval_ms, 3000); // default
        assert_eq!(config.max_attempts, 100); // default
        assert_eq!(config.be_url, ""); // default
    }

    #[test]
    fn test_extract_result_imagegen() {
        let resp = json!({
            "data": {
                "status": "Completed",
                "task_id": "abc123",
                "output": {"url": "https://example.com/image.png"}
            }
        });
        let result = extract_result(&resp, "imagegen");
        assert_eq!(result["status"], "Completed");
        assert_eq!(result["tool"], "imagegen");
        assert_eq!(result["task_id"], "abc123");
    }

    #[test]
    fn test_extract_result_videogen() {
        let resp = json!({
            "data": {
                "status": "Completed",
                "task_id": "vid456",
                "output": {"url": "https://example.com/video.mp4"}
            }
        });
        let result = extract_result(&resp, "videogen");
        assert_eq!(result["status"], "Completed");
        assert_eq!(result["tool"], "videogen");
    }
}
