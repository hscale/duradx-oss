// Declarative workflow module - YAML/JSON workflow definition support.
//
// This module enables loading and executing workflows defined in YAML or JSON files,
// allowing UI/UX workflow builders to export workflow definitions that can be
// executed by the DuraDX runtime without writing Rust code.
//
// Architecture:
//   1. Load Phase: YAML/JSON file → Parser → WorkflowDefinition
//   2. Validate Phase: WorkflowDefinition → Validator → Validated definition
//   3. Register Phase: WorkflowDefinition → Closure generator → WorkflowFn → Registry
//   4. Execute Phase: Input → Expression evaluation → Step execution → Output

pub mod definition;
pub mod loader;
pub mod validator;
pub mod expression;
pub mod handler;
pub mod engine;
pub mod handlers;

// Re-export main types for convenience
pub use definition::{
    WorkflowDefinition, StepDefinition, RetryDefinition, NodeDefinition,
    HttpStepConfig, TransformStepConfig, ConditionStepConfig,
    SleepStepConfig, LogStepConfig, ParallelStepConfig,
    LoopStepConfig, WorkflowStepConfig,
};
pub use loader::{load_yaml, load_json, load_file};
pub use validator::{validate_workflow, convert_nodes_to_dag_workflow};
pub use expression::{ExpressionContext, LoopContext, ExpressionEvaluator};
pub use handler::{StepHandler, StepHandlerRegistry};
pub use engine::DeclarativeWorkflowEngine;