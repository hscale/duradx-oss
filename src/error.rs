use std::fmt;

/// Unified error type for all duradx operations.
#[derive(Debug, thiserror::Error)]
pub enum DuradxError {
    #[error("initialization error: {0}")]
    Initialization(String),

    #[error("workflow execution error: workflow_id={workflow_id}, {message}")]
    WorkflowExecution {
        workflow_id: String,
        message: String,
    },

    #[error("step execution error: {0}")]
    StepExecution(String),

    #[error("step {step_name} in workflow {workflow_id} exceeded maximum of {max_retries} retries")]
    MaxStepRetriesExceeded {
        workflow_id: String,
        step_name: String,
        max_retries: i32,
    },

    #[error("unexpected step in workflow {workflow_id}: step {step_id} expected function '{expected}' but found '{recorded}'. Is your workflow deterministic?")]
    UnexpectedStep {
        workflow_id: String,
        step_id: i32,
        expected: String,
        recorded: String,
    },

    #[error("database error: {0}")]
    Database(#[from] sqlx::Error),

    #[error("serialization error: {0}")]
    Serialization(String),

    #[error("workflow cancelled: workflow_id={workflow_id}")]
    Cancelled { workflow_id: String },

    #[error("timeout: {0}")]
    Timeout(String),

    #[error("not found: {0}")]
    NotFound(String),

    #[error("workflow {workflow_id} does not exist")]
    NonExistentWorkflow { workflow_id: String },

    #[error("conflicting workflow invocation with the same ID ({workflow_id}): {message}")]
    ConflictingWorkflow {
        workflow_id: String,
        message: String,
    },

    #[error("workflow {workflow_id} was deduplicated in queue {queue_name} with deduplication ID {deduplication_id}")]
    QueueDeduplicated {
        workflow_id: String,
        queue_name: String,
        deduplication_id: String,
    },

    #[error("workflow {workflow_id} has been moved to the dead-letter queue after exceeding the maximum of {max_retries} retries")]
    DeadLetterQueue {
        workflow_id: String,
        max_retries: i32,
    },

    #[error("awaited workflow {workflow_id} was cancelled")]
    AwaitedWorkflowCancelled { workflow_id: String },

    #[error("workflow {workflow_id} returned unexpected type: expected {expected_type}, got {actual_type}")]
    WorkflowUnexpectedType {
        workflow_id: String,
        expected_type: String,
        actual_type: String,
    },

    #[error("workflow {workflow_name} received unexpected input type: expected {expected_type}, got {actual_type}")]
    WorkflowUnexpectedInputType {
        workflow_name: String,
        expected_type: String,
        actual_type: String,
    },

    #[error("patching system is not enabled. Set enable_patching to true in Config to use patch() and deprecate_patch()")]
    PatchingNotEnabled,

    #[error("awaited workflow {workflow_id} has exceeded the maximum number of step retries")]
    AwaitedWorkflowMaxStepRetriesExceeded { workflow_id: String },

    #[error("conflicting workflow ID {workflow_id}")]
    ConflictingWorkflowID { workflow_id: String },

    #[error("conflicting registration: {0}")]
    ConflictingRegistration(String),

    #[error("max recovery attempts exceeded: workflow_id={workflow_id}")]
    MaxRecoveryAttempts { workflow_id: String },

    #[error("workflow error: {message}")]
    WorkflowError { message: String },

    #[error("not launched: duradx context must be launched before this operation")]
    NotLaunched,

    #[error("already launched: duradx context has already been launched")]
    AlreadyLaunched,

    #[error("queue not found: {0}")]
    QueueNotFound(String),

    #[error("conductor error: {0}")]
    Conductor(String),

    #[error("{0}")]
    Internal(String),

    // Declarative workflow errors
    #[error("declarative workflow parse error: {0}")]
    DeclarativeParse(String),

    #[error("declarative workflow validation error: {0}")]
    DeclarativeValidation(String),

    #[error("unknown step type: {0}")]
    UnknownStepType(String),

    #[error("expression evaluation error: {0}")]
    ExpressionError(String),

    #[error("declarative step '{step_name}' execution failed: {message}")]
    DeclarativeStepExecution {
        step_name: String,
        message: String,
    },

    #[error("step '{step_name}' timed out after {timeout_ms}ms")]
    StepTimeout {
        step_name: String,
        timeout_ms: u64,
    },

    #[error("HTTP request error: {0}")]
    HttpRequest(String),

    #[error("queue full: queue '{queue_name}' has reached its maximum depth")]
    QueueFull { queue_name: String },
}

impl DuradxError {
    /// Returns true if this error is retryable (transient DB errors, serialization conflicts).
    pub fn is_retryable(&self) -> bool {
        match self {
            DuradxError::Database(e) => is_retryable_sqlx_error(e),
            _ => false,
        }
    }

    /// Returns true if this error represents a unique violation (PG 23505).
    pub fn is_unique_violation(&self) -> bool {
        match self {
            DuradxError::Database(sqlx::Error::Database(db_err)) => {
                db_err.code().as_deref() == Some("23505")
            }
            _ => false,
        }
    }
}

/// Check if a sqlx error is retryable (PG serialization failure 40001, deadlock 40P01).
fn is_retryable_sqlx_error(err: &sqlx::Error) -> bool {
    match err {
        sqlx::Error::Database(db_err) => {
            matches!(db_err.code().as_deref(), Some("40001") | Some("40P01"))
        }
        sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut => true,
        _ => false,
    }
}

impl From<serde_json::Error> for DuradxError {
    fn from(err: serde_json::Error) -> Self {
        DuradxError::Serialization(err.to_string())
    }
}

impl From<base64::DecodeError> for DuradxError {
    fn from(err: base64::DecodeError) -> Self {
        DuradxError::Serialization(fmt::format(format_args!("base64 decode error: {err}")))
    }
}

impl From<uuid::Error> for DuradxError {
    fn from(err: uuid::Error) -> Self {
        DuradxError::Internal(fmt::format(format_args!("uuid error: {err}")))
    }
}

/// Convenience Result type alias for duradx operations.
pub type Result<T> = std::result::Result<T, DuradxError>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workflow_unexpected_type_display() {
        let e = DuradxError::WorkflowUnexpectedType {
            workflow_id: "wf-123".to_string(),
            expected_type: "String".to_string(),
            actual_type: "i64".to_string(),
        };
        let msg = e.to_string();
        assert!(msg.contains("wf-123"));
        assert!(msg.contains("String"));
        assert!(msg.contains("i64"));
    }

    #[test]
    fn test_patching_not_enabled_display() {
        let e = DuradxError::PatchingNotEnabled;
        let msg = e.to_string();
        assert!(msg.contains("patching system is not enabled"));
        assert!(msg.contains("enable_patching"));
    }

    #[test]
    fn test_workflow_unexpected_input_type_display() {
        let e = DuradxError::WorkflowUnexpectedInputType {
            workflow_name: "my_workflow".to_string(),
            expected_type: "MyInput".to_string(),
            actual_type: "OtherInput".to_string(),
        };
        let msg = e.to_string();
        assert!(msg.contains("my_workflow"));
        assert!(msg.contains("unexpected input type"));
        assert!(msg.contains("MyInput"));
        assert!(msg.contains("OtherInput"));
    }

    #[test]
    fn test_awaited_workflow_max_step_retries_display() {
        let e = DuradxError::AwaitedWorkflowMaxStepRetriesExceeded {
            workflow_id: "wf-456".to_string(),
        };
        let msg = e.to_string();
        assert!(msg.contains("wf-456"));
        assert!(msg.contains("maximum number of step retries"));
    }
}