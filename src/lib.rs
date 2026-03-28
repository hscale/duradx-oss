// DuraDX - Durable workflow library for Rust
//
// Supports PostgreSQL, CockroachDB, SQLite, RocksDB, and FoundationDB backends.
// Select the backend via Cargo features and the database_url scheme.

pub mod config;
pub mod context;
pub mod error;
pub mod serialization;
pub mod workflow;
pub mod step;
pub mod communication;
pub mod stream;
pub mod queue;
pub mod debouncer;
pub mod recovery;
pub mod client;
pub mod admin;
pub mod conductor;
pub mod scheduler;
pub mod db;
pub mod declarative;
pub mod dag;
pub mod observability;
pub mod security;
pub mod worker;

/// Prelude module for convenient imports.
///
/// ```rust
/// use duradx::prelude::*;
/// ```
pub mod prelude {
    pub use crate::config::Config;
    pub use crate::error::{DuradxError, Result};
    pub use crate::workflow::{
        WorkflowOption, WorkflowStatus, WorkflowStatusType, StepInfo,
        WorkflowRegistryEntry,
        GetResultOptions, GetResultOption,
        with_handle_timeout, with_handle_polling_interval,
    };
    pub use crate::step::{StepConfig, RetryConfig, StepHandle, StepOutcome};
    pub use crate::queue::{WorkflowQueue, QueueRegistry, RateLimiter as QueueRateLimiter};
    pub use crate::recovery::ForkWorkflowParams;
    pub use crate::serialization::{encode, decode};
    pub use crate::stream::StreamValue;
    pub use crate::client::{
        Client, ClientConfig, EnqueueOption, ListWorkflowsOption,
        with_enqueue_application_version, with_enqueue_deduplication_id,
        with_enqueue_priority, with_enqueue_queue_partition_key,
        with_list_workflow_name, with_list_status, with_list_limit, with_list_offset,
        with_list_sort_desc, with_list_load_input, with_list_load_output,
        with_list_workflow_ids,
        with_list_start_time, with_list_end_time, with_list_app_version,
        with_list_user, with_list_queue_name, with_list_queues_only,
        with_list_executor_ids, with_list_forked_from, with_list_parent_workflow_id,
        with_list_deduplication_id, with_list_workflow_id_prefix,
    };
}