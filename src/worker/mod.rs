// Distributed worker module (Spec 08).
//
// Types, configuration, and sub-modules for the worker registry
// and step lease management system.

pub mod registry;
pub mod lease;

use std::time::Duration;

/// Configuration for a distributed worker instance.
pub struct WorkerConfig {
    pub worker_id: String,
    pub worker_type: String,
    pub capabilities: Vec<String>,
    pub max_concurrency: usize,
    pub heartbeat_interval: Duration,
    pub lease_duration: Duration,
}
