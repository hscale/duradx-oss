// HTTP step handler for declarative workflows.
//
// Executes HTTP requests with expression-evaluated URLs, headers, and body.

use crate::declarative::definition::HttpStepConfig;
use crate::declarative::expression::ExpressionEvaluator;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use async_trait::async_trait;
use reqwest::{Client, Method};
use serde_json::Value;
use std::collections::HashMap;
use std::str::FromStr;
use std::time::Duration;

/// Handler for HTTP step type.
///
/// Makes HTTP requests with support for:
/// - All common HTTP methods (GET, POST, PUT, DELETE, PATCH, HEAD, OPTIONS)
/// - Expression evaluation in URL, headers, and body
/// - JSON, text, and binary response handling
pub struct HttpStepHandler {
    client: Client,
}

impl HttpStepHandler {
    /// Create a new HTTP step handler with default client settings.
    pub fn new() -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(30))
                .build()
                .expect("failed to create HTTP client"),
        }
    }

    /// Create a new HTTP step handler with a custom client.
    pub fn with_client(client: Client) -> Self {
        Self { client }
    }
}

impl Default for HttpStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for HttpStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: HttpStepConfig = serde_json::from_value(ctx.config.clone()).map_err(|e| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: format!("invalid http config: {e}"),
            }
        })?;

        // Evaluate URL expression
        let url = match ExpressionEvaluator::evaluate_string(&config.url, ctx.expr_ctx)? {
            Value::String(s) => s,
            other => other.to_string(),
        };

        // Parse HTTP method
        let method_str = config.method.to_uppercase();
        let method = Method::from_str(&method_str).map_err(|_| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: format!("invalid HTTP method: {}", config.method),
            }
        })?;

        // Evaluate headers
        let mut headers: HashMap<String, String> = HashMap::new();
        for (name, value_template) in &config.headers {
            let value = match ExpressionEvaluator::evaluate_string(value_template, ctx.expr_ctx)? {
                Value::String(s) => s,
                other => other.to_string(),
            };
            headers.insert(name.clone(), value);
        }

        // Evaluate body if present
        let body: Option<Value> = if let Some(body_template) = &config.body {
            Some(ExpressionEvaluator::evaluate_value(body_template, ctx.expr_ctx)?)
        } else {
            None
        };

        // Capture values for the closure
        let step_name = format!("http_{}", ctx.step_name);
        let response_type = config.response_type.clone();
        let step_config = StepConfig::default();
        let timeout_ms = ctx.timeout_ms;
        let client = self.client.clone();

        // Execute the request as a durable step
        // Build request inside closure so it can be retried
        let result = ctx
            .workflow_ctx
            .run_as_step(&step_name, &step_config, move || {
                let url = url.clone();
                let method = method.clone();
                let headers = headers.clone();
                let body = body.clone();
                let response_type = response_type.clone();
                let client = client.clone();

                async move {
                    // Build request fresh for each attempt
                    let mut request = client.request(method, &url);

                    // Apply timeout if specified
                    if let Some(timeout) = timeout_ms {
                        request = request.timeout(Duration::from_millis(timeout));
                    }

                    // Add headers
                    for (name, value) in &headers {
                        request = request.header(name.as_str(), value.as_str());
                    }

                    // Add body if present
                    if let Some(ref body_value) = body {
                        request = request.json(body_value);
                    }

                    // Send request
                    let response = request
                        .send()
                        .await
                        .map_err(|e| DuradxError::HttpRequest(format!("request failed: {e}")))?;

                    // Get status code
                    let status = response.status().as_u16();
                    let success = response.status().is_success();

                    // Parse response based on response_type
                    // Always read raw bytes first to avoid reqwest's ISO-8859-1
                    // fallback when Content-Type lacks charset (mangles Vietnamese/CJK)
                    let raw_bytes = response.bytes().await.unwrap_or_default();
                    let body: Value = match response_type.as_str() {
                        "json" => {
                            serde_json::from_slice(&raw_bytes).unwrap_or(Value::Null)
                        }
                        "text" => {
                            let text = String::from_utf8_lossy(&raw_bytes).into_owned();
                            Value::String(text)
                        }
                        "binary" => {
                            let encoded = base64::Engine::encode(
                                &base64::engine::general_purpose::STANDARD,
                                &raw_bytes,
                            );
                            Value::String(encoded)
                        }
                        _ => {
                            serde_json::from_slice(&raw_bytes).unwrap_or(Value::Null)
                        }
                    };

                    // Return structured response
                    Ok(serde_json::json!({
                        "status": status,
                        "success": success,
                        "body": body
                    }))
                }
            })
            .await?;

        Ok(result)
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let _: HttpStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid http config: {e}"))
        })?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn test_http_handler_default() {
        let _handler = HttpStepHandler::default();
        // Client is created with default timeout of 30 seconds
    }

    #[test]
    fn test_validate_config_valid() {
        let handler = HttpStepHandler::new();
        let config = json!({
            "method": "GET",
            "url": "https://api.example.com/test"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_with_all_fields() {
        let handler = HttpStepHandler::new();
        let config = json!({
            "method": "POST",
            "url": "https://api.example.com/test",
            "headers": {
                "Authorization": "Bearer ${input.token}",
                "Content-Type": "application/json"
            },
            "body": {
                "data": "${input.data}"
            },
            "response_type": "json"
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_invalid() {
        let handler = HttpStepHandler::new();
        let config = json!({
            "invalid": "config"
        });
        assert!(handler.validate_config(&config).is_err());
    }
}