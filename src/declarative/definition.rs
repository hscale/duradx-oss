// Declarative workflow definition types.
//
// These structs are parsed from YAML or JSON workflow definitions and
// represent the structure of a declarative workflow.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

// ---------------------------------------------------------------------------
// Default functions for serde
// ---------------------------------------------------------------------------

fn default_max_retries() -> i32 {
    50
}

fn default_log_level() -> String {
    "info".to_string()
}

fn default_loop_item_var() -> String {
    "item".to_string()
}

fn default_wait() -> bool {
    true
}

fn default_approval_timeout() -> u64 {
    604_800 // 7 days in seconds
}

fn default_response_type() -> String {
    "json".to_string()
}

// ---------------------------------------------------------------------------
// Core Workflow Definition
// ---------------------------------------------------------------------------

/// Root workflow definition parsed from YAML/JSON.
///
/// Supports two execution modes:
/// - **Sequential** (default): `steps` are executed in order.
/// - **DAG**: `nodes` are executed in topological order with bounded parallelism.
///
/// Set `type: dag` and provide `nodes` for DAG execution.
/// Omit `type` (or set `type: sequential`) and provide `steps` for sequential execution.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowDefinition {
    /// Unique workflow name (used for registration).
    pub name: String,

    /// Optional description.
    #[serde(default)]
    pub description: Option<String>,

    /// Maximum recovery retries (default: 50).
    #[serde(default = "default_max_retries")]
    pub max_retries: i32,

    /// Workflow type: "sequential" (default) or "dag".
    #[serde(rename = "type", default)]
    pub workflow_type: Option<String>,

    /// Ordered list of steps (required for sequential workflows).
    #[serde(default)]
    pub steps: Vec<StepDefinition>,

    /// DAG node definitions (required for DAG workflows).
    #[serde(default)]
    pub nodes: Option<Vec<NodeDefinition>>,

    /// Maximum parallel node executions for DAG workflows (default: 64).
    #[serde(default)]
    pub max_parallel: Option<usize>,

    /// Output expression (default: last step output). Sequential only.
    #[serde(default)]
    pub output: Option<String>,
}

impl WorkflowDefinition {
    /// Returns true if this is a DAG workflow.
    pub fn is_dag(&self) -> bool {
        self.workflow_type.as_deref() == Some("dag")
    }
}

/// A node in a DAG workflow definition.
///
/// Each node has a unique ID, a step handler type, optional dependencies on other nodes,
/// and a failure policy. Nodes without dependencies start immediately; nodes with
/// dependencies wait until all predecessors complete.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NodeDefinition {
    /// Unique node ID within the workflow (used as step_id_text for checkpointing).
    pub id: String,

    /// Step handler type (e.g., "http", "transform", "llm", "tool").
    #[serde(rename = "type")]
    pub node_type: String,

    /// Handler-specific configuration (JSON value).
    #[serde(default)]
    pub config: serde_json::Value,

    /// Node IDs that must complete before this node runs.
    #[serde(default)]
    pub depends_on: Vec<String>,

    /// What to do if this node fails: "fail_fast" (default) or "continue".
    #[serde(default)]
    pub on_failure: Option<String>,

    /// Optional timeout in milliseconds.
    #[serde(default)]
    pub timeout_ms: Option<u64>,

    /// Optional per-node retry configuration.
    #[serde(default)]
    pub retry: Option<RetryDefinition>,
}

/// A single step in the workflow.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StepDefinition {
    /// Step name (must be unique within workflow).
    pub name: String,

    /// Step type: http, transform, condition, sleep, log, parallel, loop, workflow, or custom.
    #[serde(rename = "type")]
    pub step_type: String,

    /// Type-specific configuration.
    #[serde(default)]
    pub config: serde_json::Value,

    /// Optional timeout in milliseconds.
    #[serde(default)]
    pub timeout_ms: Option<u64>,

    /// Optional retry configuration.
    #[serde(default)]
    pub retry: Option<RetryDefinition>,
}

/// Retry configuration for a step.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RetryDefinition {
    /// Maximum number of retry attempts.
    #[serde(default)]
    pub max_retries: Option<i32>,

    /// Base interval between retries in milliseconds.
    #[serde(default)]
    pub base_interval_ms: Option<u64>,

    /// Maximum interval between retries in milliseconds.
    #[serde(default)]
    pub max_interval_ms: Option<u64>,

    /// Backoff multiplier.
    #[serde(default)]
    pub backoff_factor: Option<f64>,
}

// ---------------------------------------------------------------------------
// Step Type Configurations
// ---------------------------------------------------------------------------

/// HTTP step configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HttpStepConfig {
    /// HTTP method: GET, POST, PUT, DELETE, PATCH.
    pub method: String,

    /// URL (supports expressions like ${input.url}).
    pub url: String,

    /// Request headers (values support expressions).
    #[serde(default)]
    pub headers: HashMap<String, String>,

    /// Request body (JSON, supports expressions).
    #[serde(default)]
    pub body: Option<serde_json::Value>,

    /// Response type: json (default), text, binary.
    #[serde(default = "default_response_type")]
    pub response_type: String,
}

/// Transform step configuration - JSON/data transformation.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransformStepConfig {
    /// Output expression or object mapping.
    /// Can be a string expression like "${input.field}"
    /// or an object with field mappings.
    pub output: serde_json::Value,
}

/// Condition step configuration - branch based on conditions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConditionStepConfig {
    /// Condition expression (evaluates to boolean).
    /// Example: "${steps.check.output.status} == 'active'"
    pub condition: String,

    /// Steps to execute if condition is true.
    pub then_steps: Vec<StepDefinition>,

    /// Steps to execute if condition is false.
    #[serde(default)]
    pub else_steps: Vec<StepDefinition>,
}

/// Approval step configuration - human-in-the-loop gate.
///
/// Pauses workflow execution and waits for an external approval/rejection
/// via the `send()` API. Uses durable `recv()` internally, surviving restarts.
///
/// Example configuration:
/// ```yaml
/// - name: human_review
///   type: approval
///   config:
///     message: "Please review the generated content"
///     topic: "content_review"
///     timeout_seconds: 86400
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalStepConfig {
    /// Message/prompt shown to reviewers (supports expressions).
    #[serde(default)]
    pub message: Option<String>,

    /// Topic name for the approval channel.
    /// Defaults to `approval_{step_name}` if not specified.
    #[serde(default)]
    pub topic: Option<String>,

    /// Timeout in seconds before the step resolves as "timeout".
    /// Default: 604800 (7 days).
    #[serde(default = "default_approval_timeout")]
    pub timeout_seconds: u64,
}

/// Sleep step configuration - durable delay.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SleepStepConfig {
    /// Duration in milliseconds.
    pub duration_ms: u64,
}

/// Log step configuration - emit log messages.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LogStepConfig {
    /// Log level: debug, info, warn, error.
    #[serde(default = "default_log_level")]
    pub level: String,

    /// Message (supports expressions).
    pub message: String,
}

/// Parallel step configuration - execute multiple steps concurrently.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParallelStepConfig {
    /// Steps to execute in parallel.
    pub branches: Vec<StepDefinition>,
}

/// Loop step configuration - iterate over arrays or ranges.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LoopStepConfig {
    /// Expression that evaluates to an array.
    /// Example: "${input.items}" or "${steps.getList.output}"
    pub over: String,

    /// Variable name for current item (default: "item").
    #[serde(default = "default_loop_item_var")]
    pub item_var: String,

    /// Steps to execute for each item.
    pub steps: Vec<StepDefinition>,

    /// Whether to run iterations in parallel (default: false).
    #[serde(default)]
    pub parallel: bool,

    /// Maximum parallel iterations (only when parallel=true).
    #[serde(default)]
    pub max_concurrency: Option<usize>,
}

/// Workflow (sub-workflow) step configuration.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowStepConfig {
    /// Name of the workflow to invoke.
    pub workflow: String,

    /// Input expression to pass to sub-workflow.
    /// Defaults to null if not specified.
    #[serde(default)]
    pub input: serde_json::Value,

    /// Whether to wait for completion (default: true).
    #[serde(default = "default_wait")]
    pub wait: bool,

    /// Optional timeout in milliseconds for the sub-workflow.
    #[serde(default)]
    pub timeout_ms: Option<u64>,

    /// Optional queue to route the sub-workflow to.
    #[serde(default)]
    pub queue: Option<String>,
}

// ---------------------------------------------------------------------------
// Conversion helpers
// ---------------------------------------------------------------------------

impl StepDefinition {
    /// Parse the config field as a specific step type config.
    pub fn parse_config<T: for<'de> Deserialize<'de>>(&self) -> Result<T, serde_json::Error> {
        serde_json::from_value(self.config.clone())
    }
}

impl RetryDefinition {
    /// Convert to the DuraDX RetryConfig with defaults applied.
    pub fn to_retry_config(&self) -> crate::step::RetryConfig {
        crate::step::RetryConfig {
            max_retries: self.max_retries.unwrap_or(0),
            base_interval_ms: self.base_interval_ms.unwrap_or(100),
            max_interval_ms: self.max_interval_ms.unwrap_or(5_000),
            backoff_factor: self.backoff_factor.unwrap_or(2.0),
        }
    }
}

impl Default for RetryDefinition {
    fn default() -> Self {
        Self {
            max_retries: None,
            base_interval_ms: None,
            max_interval_ms: None,
            backoff_factor: None,
        }
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_workflow_definition() {
        let yaml = r#"
name: test_workflow
description: A test workflow
max_retries: 10
steps:
  - name: step1
    type: http
    config:
      method: GET
      url: "https://api.example.com/test"
    timeout_ms: 5000
    retry:
      max_retries: 3
      base_interval_ms: 100
  - name: step2
    type: transform
    config:
      output:
        result: "${steps.step1.output}"
output: "${steps.step2.output}"
"#;

        let def: WorkflowDefinition = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(def.name, "test_workflow");
        assert_eq!(def.description, Some("A test workflow".to_string()));
        assert_eq!(def.max_retries, 10);
        assert!(!def.is_dag());
        assert_eq!(def.steps.len(), 2);
        assert_eq!(def.steps[0].name, "step1");
        assert_eq!(def.steps[0].step_type, "http");
        assert_eq!(def.steps[0].timeout_ms, Some(5000));
        assert!(def.steps[0].retry.is_some());
        assert_eq!(def.steps[1].name, "step2");
        assert_eq!(def.steps[1].step_type, "transform");
    }

    #[test]
    fn test_parse_http_config() {
        let step = StepDefinition {
            name: "http_step".to_string(),
            step_type: "http".to_string(),
            config: serde_json::json!({
                "method": "POST",
                "url": "https://api.example.com/test",
                "headers": {
                    "Content-Type": "application/json"
                },
                "body": {"key": "value"}
            }),
            timeout_ms: None,
            retry: None,
        };

        let config: HttpStepConfig = step.parse_config().unwrap();
        assert_eq!(config.method, "POST");
        assert_eq!(config.url, "https://api.example.com/test");
        assert_eq!(config.headers.get("Content-Type"), Some(&"application/json".to_string()));
        assert!(config.body.is_some());
        assert_eq!(config.response_type, "json"); // default
    }

    #[test]
    fn test_parse_loop_config() {
        let step = StepDefinition {
            name: "loop_step".to_string(),
            step_type: "loop".to_string(),
            config: serde_json::json!({
                "over": "${input.items}",
                "steps": [
                    {
                        "name": "process_item",
                        "type": "log",
                        "config": {
                            "message": "Processing ${loop.item}"
                        }
                    }
                ],
                "parallel": true,
                "max_concurrency": 5
            }),
            timeout_ms: None,
            retry: None,
        };

        let config: LoopStepConfig = step.parse_config().unwrap();
        assert_eq!(config.over, "${input.items}");
        assert_eq!(config.item_var, "item"); // default
        assert_eq!(config.steps.len(), 1);
        assert!(config.parallel);
        assert_eq!(config.max_concurrency, Some(5));
    }

    #[test]
    fn test_parse_dag_workflow_definition() {
        let yaml = r#"
name: etl_pipeline
type: dag
max_parallel: 8
nodes:
  - id: extract_users
    type: http
    config:
      method: GET
      url: "https://api.example.com/users"
  - id: extract_products
    type: http
    config:
      method: GET
      url: "https://api.example.com/products"
  - id: load
    type: http
    depends_on:
      - extract_users
      - extract_products
    config:
      method: POST
      url: "https://api.example.com/load"
    on_failure: continue
    timeout_ms: 30000
"#;
        let def: WorkflowDefinition = serde_yaml::from_str(yaml).unwrap();
        assert_eq!(def.name, "etl_pipeline");
        assert!(def.is_dag());
        assert_eq!(def.max_parallel, Some(8));
        let nodes = def.nodes.as_ref().unwrap();
        assert_eq!(nodes.len(), 3);
        assert_eq!(nodes[0].id, "extract_users");
        assert_eq!(nodes[0].node_type, "http");
        assert!(nodes[0].depends_on.is_empty());
        assert_eq!(nodes[2].id, "load");
        assert_eq!(nodes[2].depends_on, vec!["extract_users", "extract_products"]);
        assert_eq!(nodes[2].on_failure, Some("continue".to_string()));
        assert_eq!(nodes[2].timeout_ms, Some(30000));
    }

    #[test]
    fn test_parse_approval_config_full() {
        let config: ApprovalStepConfig = serde_json::from_value(serde_json::json!({
            "message": "Please review this content",
            "topic": "content_review",
            "timeout_seconds": 86400
        })).unwrap();
        assert_eq!(config.message, Some("Please review this content".to_string()));
        assert_eq!(config.topic, Some("content_review".to_string()));
        assert_eq!(config.timeout_seconds, 86400);
    }

    #[test]
    fn test_parse_approval_config_defaults() {
        let config: ApprovalStepConfig = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(config.message, None);
        assert_eq!(config.topic, None);
        assert_eq!(config.timeout_seconds, 604_800); // 7 days default
    }

    #[test]
    fn test_parse_approval_config_partial() {
        let config: ApprovalStepConfig = serde_json::from_value(serde_json::json!({
            "message": "Approve?"
        })).unwrap();
        assert_eq!(config.message, Some("Approve?".to_string()));
        assert_eq!(config.topic, None);
        assert_eq!(config.timeout_seconds, 604_800);
    }

    #[test]
    fn test_retry_definition_to_config() {
        let retry_def = RetryDefinition {
            max_retries: Some(5),
            base_interval_ms: Some(200),
            max_interval_ms: None,
            backoff_factor: Some(1.5),
        };

        let config = retry_def.to_retry_config();
        assert_eq!(config.max_retries, 5);
        assert_eq!(config.base_interval_ms, 200);
        assert_eq!(config.max_interval_ms, 5_000); // default
        assert!((config.backoff_factor - 1.5).abs() < f64::EPSILON);
    }
}