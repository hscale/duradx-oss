// LLM step handler for declarative workflows.
//
// Calls LLM provider APIs (OpenAI-compatible) with expression-evaluated
// config fields (model, messages, temperature, etc.).

use crate::declarative::expression::ExpressionEvaluator;
use crate::declarative::handler::{StepExecutionContext, StepHandler};
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use async_trait::async_trait;
use reqwest::Client;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

// ---------------------------------------------------------------------------
// Config types
// ---------------------------------------------------------------------------

/// LLM step configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmStepConfig {
    /// Provider name: openai, anthropic, ollama, or custom.
    /// Currently only OpenAI-compatible APIs are implemented.
    #[serde(default = "default_provider")]
    pub provider: String,

    /// Model name (e.g. "gpt-4o", "llama3").
    pub model: String,

    /// API endpoint URL. Defaults per provider if omitted.
    #[serde(default)]
    pub endpoint: Option<String>,

    /// API key (supports expressions like "${input.api_key}").
    #[serde(default)]
    pub api_key: Option<String>,

    /// Chat messages array [{role, content}].
    pub messages: Vec<LlmMessage>,

    /// Sampling temperature (0.0 – 2.0).
    #[serde(default)]
    pub temperature: Option<f64>,

    /// Maximum tokens to generate.
    #[serde(default)]
    pub max_tokens: Option<u64>,

    /// Response format (e.g. {"type": "json_object"}).
    #[serde(default)]
    pub response_format: Option<Value>,
}

/// A single chat message.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LlmMessage {
    pub role: String,
    pub content: String,
}

fn default_provider() -> String {
    "openai".to_string()
}

// ---------------------------------------------------------------------------
// Handler
// ---------------------------------------------------------------------------

/// Handler for the "llm" step type.
///
/// Calls an OpenAI-compatible chat completions API and returns the assistant
/// message content as the step output.
pub struct LlmStepHandler {
    client: Client,
}

impl LlmStepHandler {
    /// Create a new LLM step handler with default client settings.
    pub fn new() -> Self {
        Self {
            client: Client::builder()
                .timeout(Duration::from_secs(120))
                .build()
                .expect("failed to create HTTP client"),
        }
    }

    /// Resolve the endpoint URL for the given provider.
    fn resolve_endpoint(provider: &str, explicit: Option<&str>) -> String {
        if let Some(url) = explicit {
            return url.to_string();
        }
        match provider {
            "openai" => "https://api.openai.com/v1/chat/completions".to_string(),
            "ollama" => "http://localhost:11434/v1/chat/completions".to_string(),
            // anthropic and custom require an explicit endpoint
            _ => "https://api.openai.com/v1/chat/completions".to_string(),
        }
    }
}

impl Default for LlmStepHandler {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl StepHandler for LlmStepHandler {
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
        // Parse step configuration
        let config: LlmStepConfig = serde_json::from_value(ctx.config.clone()).map_err(|e| {
            DuradxError::DeclarativeStepExecution {
                step_name: ctx.step_name.to_string(),
                message: format!("invalid llm config: {e}"),
            }
        })?;

        // Evaluate expression fields
        let model = match ExpressionEvaluator::evaluate_string(&config.model, ctx.expr_ctx)? {
            Value::String(s) => s,
            other => other.to_string(),
        };

        let api_key: Option<String> = if let Some(ref key_tmpl) = config.api_key {
            match ExpressionEvaluator::evaluate_string(key_tmpl, ctx.expr_ctx)? {
                Value::String(s) => Some(s),
                Value::Null => None,
                other => Some(other.to_string()),
            }
        } else {
            None
        };

        let endpoint_raw = config.endpoint.as_deref();
        let endpoint = if let Some(ep) = endpoint_raw {
            match ExpressionEvaluator::evaluate_string(ep, ctx.expr_ctx)? {
                Value::String(s) => Self::resolve_endpoint(&config.provider, Some(&s)),
                _ => Self::resolve_endpoint(&config.provider, Some(ep)),
            }
        } else {
            Self::resolve_endpoint(&config.provider, None)
        };

        // Evaluate message content expressions
        let mut messages = Vec::new();
        for msg in &config.messages {
            let content =
                match ExpressionEvaluator::evaluate_string(&msg.content, ctx.expr_ctx)? {
                    Value::String(s) => s,
                    other => other.to_string(),
                };
            messages.push(serde_json::json!({
                "role": msg.role,
                "content": content,
            }));
        }

        // Build the OpenAI-compatible request body
        let mut body = serde_json::json!({
            "model": model,
            "messages": messages,
        });

        if let Some(temp) = config.temperature {
            body["temperature"] = serde_json::json!(temp);
        }
        if let Some(max_tok) = config.max_tokens {
            body["max_tokens"] = serde_json::json!(max_tok);
        }
        if let Some(ref fmt) = config.response_format {
            body["response_format"] = fmt.clone();
        }

        // Capture values for the durable step closure
        let step_name = format!("llm_{}", ctx.step_name);
        let step_config = StepConfig::default();
        let timeout_ms = ctx.timeout_ms;
        let client = self.client.clone();

        let result = ctx
            .workflow_ctx
            .run_as_step(&step_name, &step_config, move || {
                let endpoint = endpoint.clone();
                let api_key = api_key.clone();
                let body = body.clone();
                let client = client.clone();

                async move {
                    let mut request = client.post(&endpoint).json(&body);

                    // Apply timeout if specified
                    if let Some(timeout) = timeout_ms {
                        request = request.timeout(Duration::from_millis(timeout));
                    }

                    // Set authorization header if api_key provided
                    if let Some(ref key) = api_key {
                        request = request.header("Authorization", format!("Bearer {key}"));
                    }

                    request = request.header("Content-Type", "application/json");

                    // Send request
                    let response = request.send().await.map_err(|e| {
                        DuradxError::HttpRequest(format!("LLM request failed: {e}"))
                    })?;

                    let status = response.status().as_u16();
                    let resp_body: Value = response.json().await.unwrap_or(Value::Null);

                    if status >= 400 {
                        return Err(DuradxError::HttpRequest(format!(
                            "LLM API returned status {status}: {resp_body}"
                        )));
                    }

                    // Extract assistant message content from OpenAI-compatible response
                    let content = resp_body
                        .get("choices")
                        .and_then(|c| c.get(0))
                        .and_then(|c| c.get("message"))
                        .and_then(|m| m.get("content"))
                        .cloned()
                        .unwrap_or(Value::Null);

                    Ok(serde_json::json!({
                        "content": content,
                        "model": resp_body.get("model").cloned().unwrap_or(Value::Null),
                        "usage": resp_body.get("usage").cloned().unwrap_or(Value::Null),
                        "raw": resp_body,
                    }))
                }
            })
            .await?;

        Ok(result)
    }

    fn validate_config(&self, config: &Value) -> Result<()> {
        let parsed: LlmStepConfig = serde_json::from_value(config.clone()).map_err(|e| {
            DuradxError::DeclarativeValidation(format!("invalid llm config: {e}"))
        })?;

        // Validate provider is known
        match parsed.provider.as_str() {
            "openai" | "anthropic" | "ollama" | "custom" => {}
            other => {
                return Err(DuradxError::DeclarativeValidation(format!(
                    "unknown llm provider: {other}"
                )));
            }
        }

        // Messages must not be empty
        if parsed.messages.is_empty() {
            return Err(DuradxError::DeclarativeValidation(
                "llm messages must not be empty".to_string(),
            ));
        }

        // Temperature range
        if let Some(t) = parsed.temperature {
            if !(0.0..=2.0).contains(&t) {
                return Err(DuradxError::DeclarativeValidation(format!(
                    "llm temperature must be between 0.0 and 2.0, got {t}"
                )));
            }
        }

        Ok(())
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
    fn test_llm_handler_default() {
        let _handler = LlmStepHandler::default();
    }

    #[test]
    fn test_validate_config_valid() {
        let handler = LlmStepHandler::new();
        let config = json!({
            "model": "gpt-4o",
            "messages": [
                {"role": "system", "content": "You are a helpful assistant."},
                {"role": "user", "content": "Hello!"}
            ]
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_with_all_fields() {
        let handler = LlmStepHandler::new();
        let config = json!({
            "provider": "openai",
            "model": "gpt-4o",
            "endpoint": "https://api.openai.com/v1/chat/completions",
            "api_key": "${input.api_key}",
            "messages": [
                {"role": "user", "content": "Tell me about ${input.topic}"}
            ],
            "temperature": 0.7,
            "max_tokens": 1024,
            "response_format": {"type": "json_object"}
        });
        assert!(handler.validate_config(&config).is_ok());
    }

    #[test]
    fn test_validate_config_empty_messages() {
        let handler = LlmStepHandler::new();
        let config = json!({
            "model": "gpt-4o",
            "messages": []
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_bad_temperature() {
        let handler = LlmStepHandler::new();
        let config = json!({
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "Hi"}],
            "temperature": 3.0
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_unknown_provider() {
        let handler = LlmStepHandler::new();
        let config = json!({
            "provider": "unknown_provider",
            "model": "gpt-4o",
            "messages": [{"role": "user", "content": "Hi"}]
        });
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_validate_config_invalid() {
        let handler = LlmStepHandler::new();
        let config = json!({"invalid": "config"});
        assert!(handler.validate_config(&config).is_err());
    }

    #[test]
    fn test_resolve_endpoint_openai_default() {
        let url = LlmStepHandler::resolve_endpoint("openai", None);
        assert_eq!(url, "https://api.openai.com/v1/chat/completions");
    }

    #[test]
    fn test_resolve_endpoint_ollama_default() {
        let url = LlmStepHandler::resolve_endpoint("ollama", None);
        assert_eq!(url, "http://localhost:11434/v1/chat/completions");
    }

    #[test]
    fn test_resolve_endpoint_explicit() {
        let url = LlmStepHandler::resolve_endpoint("openai", Some("https://custom.api/v1/chat"));
        assert_eq!(url, "https://custom.api/v1/chat");
    }
}
