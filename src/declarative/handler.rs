// Step handler trait and registry for declarative workflows.
//
// Handlers execute individual step types. Built-in handlers are provided
// for http, transform, condition, sleep, log, parallel, loop, and workflow
// step types. Custom handlers can be registered for domain-specific operations.

use crate::declarative::expression::ExpressionContext;
use crate::error::Result;
use crate::workflow::WorkflowContext;
use async_trait::async_trait;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// StepHandler Trait
// ---------------------------------------------------------------------------

/// Trait for executing declarative workflow steps.
///
/// Implementations must be thread-safe (Send + Sync) because they may be
/// executed concurrently in parallel steps or from multiple workflow instances.
///
/// # Example
///
/// ```rust,ignore
/// use async_trait::async_trait;
/// use duradx::declarative::handler::{StepHandler, StepExecutionContext};
/// use duradx::error::Result;
/// use serde_json::Value;
///
/// struct MyCustomHandler;
///
/// #[async_trait]
/// impl StepHandler for MyCustomHandler {
///     async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value> {
///         let config = ctx.config;
///         // Do something with config...
///         Ok(serde_json::json!({"status": "done"}))
///     }
/// }
/// ```
#[async_trait]
pub trait StepHandler: Send + Sync {
    /// Execute the step and return the output value.
    ///
    /// The output value will be stored in the expression context as
    /// `${steps.stepName.output}` for use by subsequent steps.
    async fn execute(&self, ctx: StepExecutionContext<'_>) -> Result<Value>;

    /// Optional: validate step configuration before execution.
    ///
    /// Called during workflow validation. Default implementation accepts all configs.
    fn validate_config(&self, _config: &Value) -> Result<()> {
        Ok(())
    }
}

/// Context passed to step handlers during execution.
pub struct StepExecutionContext<'a> {
    /// Step name.
    pub step_name: &'a str,

    /// Step configuration from the workflow definition.
    pub config: &'a Value,

    /// Expression context for evaluating expressions.
    pub expr_ctx: &'a ExpressionContext,

    /// Workflow context for durable operations (steps, sleep, etc.).
    pub workflow_ctx: &'a WorkflowContext,

    /// Optional timeout in milliseconds for this step.
    pub timeout_ms: Option<u64>,
}

impl<'a> StepExecutionContext<'a> {
    /// Create a new step execution context.
    pub fn new(
        step_name: &'a str,
        config: &'a Value,
        expr_ctx: &'a ExpressionContext,
        workflow_ctx: &'a WorkflowContext,
        timeout_ms: Option<u64>,
    ) -> Self {
        Self {
            step_name,
            config,
            expr_ctx,
            workflow_ctx,
            timeout_ms,
        }
    }
}

// ---------------------------------------------------------------------------
// StepHandlerRegistry
// ---------------------------------------------------------------------------

/// Registry for step handlers, keyed by step type name.
#[derive(Default, Clone)]
pub struct StepHandlerRegistry {
    handlers: HashMap<String, Arc<dyn StepHandler>>,
}

impl StepHandlerRegistry {
    /// Create a new empty registry.
    pub fn new() -> Self {
        Self {
            handlers: HashMap::new(),
        }
    }

    /// Register a handler for a step type.
    ///
    /// If a handler was already registered for this type, it is replaced.
    pub fn register<H: StepHandler + 'static>(&mut self, step_type: &str, handler: H) {
        self.handlers
            .insert(step_type.to_string(), Arc::new(handler));
    }

    /// Register a handler wrapped in Arc.
    pub fn register_arc(&mut self, step_type: &str, handler: Arc<dyn StepHandler>) {
        self.handlers.insert(step_type.to_string(), handler);
    }

    /// Get a handler for a step type.
    pub fn get(&self, step_type: &str) -> Option<Arc<dyn StepHandler>> {
        self.handlers.get(step_type).cloned()
    }

    /// Check if a handler is registered for a step type.
    pub fn contains(&self, step_type: &str) -> bool {
        self.handlers.contains_key(step_type)
    }

    /// Get all registered step types.
    pub fn step_types(&self) -> impl Iterator<Item = &str> {
        self.handlers.keys().map(|s| s.as_str())
    }

    /// Get the number of registered handlers.
    pub fn len(&self) -> usize {
        self.handlers.len()
    }

    /// Check if the registry is empty.
    pub fn is_empty(&self) -> bool {
        self.handlers.is_empty()
    }
}

impl std::fmt::Debug for StepHandlerRegistry {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("StepHandlerRegistry")
            .field("handlers", &self.handlers.keys().collect::<Vec<_>>())
            .finish()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    struct TestHandler;

    #[async_trait]
    impl StepHandler for TestHandler {
        async fn execute(&self, _ctx: StepExecutionContext<'_>) -> Result<Value> {
            Ok(serde_json::json!({"test": true}))
        }
    }

    #[test]
    fn test_registry_register_and_get() {
        let mut registry = StepHandlerRegistry::new();
        registry.register("test", TestHandler);

        assert!(registry.contains("test"));
        assert!(registry.get("test").is_some());
        assert!(!registry.contains("unknown"));
        assert!(registry.get("unknown").is_none());
    }

    #[test]
    fn test_registry_len() {
        let mut registry = StepHandlerRegistry::new();
        assert_eq!(registry.len(), 0);
        assert!(registry.is_empty());

        registry.register("test1", TestHandler);
        assert_eq!(registry.len(), 1);
        assert!(!registry.is_empty());

        registry.register("test2", TestHandler);
        assert_eq!(registry.len(), 2);
    }

    #[test]
    fn test_registry_step_types() {
        let mut registry = StepHandlerRegistry::new();
        registry.register("http", TestHandler);
        registry.register("transform", TestHandler);

        let types: Vec<&str> = registry.step_types().collect();
        assert!(types.contains(&"http"));
        assert!(types.contains(&"transform"));
    }

    #[test]
    fn test_registry_replace_handler() {
        let mut registry = StepHandlerRegistry::new();
        registry.register("test", TestHandler);
        registry.register("test", TestHandler); // Replace

        assert_eq!(registry.len(), 1);
        assert!(registry.contains("test"));
    }
}