// Queue runner and workflow queue definitions.
//
// Port of Go queue.go to idiomatic Rust.
//
// Key design decisions:
// - WorkflowQueue is a pure config struct with builder methods (no runtime state).
// - QueueRunner owns the tokio task handles and coordinates per-queue polling loops.
// - Worker concurrency is enforced via a per-queue tokio::sync::Semaphore.
// - Global concurrency and rate limiting are enforced via the DB dequeue query itself.
// - Polling uses exponential backoff with jitter on serialization/lock errors.
// - listen_queues() restricts which queues this process polls (others are ignored).

use crate::db::queries::queue::{DequeueWorkflowsInput, QueueConfig, RateLimiter as DbRateLimiter};
use crate::db::SystemDatabase;

use crate::workflow::{WorkflowNameMap, WorkflowRegistry};
use dashmap::DashMap;
use rand::Rng as _;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{OwnedSemaphorePermit, Semaphore};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;
use tracing::{debug, error, warn};

// ---------------------------------------------------------------------------
// Constants (mirror Go defaults)
// ---------------------------------------------------------------------------

const DEFAULT_BASE_POLL_INTERVAL: Duration = Duration::from_millis(1000);
const DEFAULT_MAX_POLL_INTERVAL: Duration = Duration::from_secs(30);
const DEFAULT_MAX_TASKS_PER_ITER: i32 = 10;
const BACKOFF_FACTOR: f64 = 2.0;
const SCALEBACK_FACTOR: f64 = 0.9;
const JITTER_MIN: f64 = 0.95;
const JITTER_MAX: f64 = 1.05;

// Internal queue name used by duradx for scheduled/recovery workflows.
pub const DURADX_INTERNAL_QUEUE_NAME: &str = "_duradx_internal";

// ---------------------------------------------------------------------------
// RateLimiter config (public API)
// ---------------------------------------------------------------------------

/// Rate limiter configuration for a workflow queue.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimiter {
    /// Maximum number of workflows that may start within `period`.
    pub limit: i32,
    /// Time window for the rate limit.
    pub period: Duration,
}

// ---------------------------------------------------------------------------
// WorkflowQueue
// ---------------------------------------------------------------------------

/// Configuration for a workflow queue with flow control options.
///
/// All fields are pure config — no runtime state lives here.
/// The `QueueRunner` holds the live tokio tasks and semaphores.
///
/// # Example
/// ```rust,ignore
/// let q = WorkflowQueue::new("email-queue")
///     .with_worker_concurrency(5)
///     .with_global_concurrency(20)
///     .with_rate_limit(RateLimiter { limit: 100, period: Duration::from_secs(60) });
/// ```
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkflowQueue {
    /// Unique name identifying this queue.
    pub name: String,

    /// Maximum concurrent workflows this worker can run from this queue.
    pub worker_concurrency: Option<i32>,

    /// Maximum concurrent workflows globally across all workers.
    pub global_concurrency: Option<i32>,

    /// Whether priority-based ordering is enabled.
    pub priority_enabled: bool,

    /// Optional rate limiter configuration.
    pub rate_limit: Option<RateLimiter>,

    /// Maximum workflows to dequeue per polling iteration.
    pub max_tasks_per_iteration: i32,

    /// Whether this queue uses partition-based flow control.
    pub partition_queue: bool,

    /// Base polling interval (scales with backoff/scaleback).
    pub base_polling_interval: Duration,

    /// Maximum polling interval after backoff.
    pub max_polling_interval: Duration,

    /// Maximum queue depth for backpressure. If set, enqueue is rejected when depth is reached.
    pub max_depth: Option<usize>,

    /// If true, this process listens to this queue (used by `listen_queues()`).
    pub(crate) listen: bool,
}

impl WorkflowQueue {
    /// Create a new queue with the given name and sensible defaults.
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            worker_concurrency: None,
            global_concurrency: None,
            priority_enabled: false,
            rate_limit: None,
            max_tasks_per_iteration: DEFAULT_MAX_TASKS_PER_ITER,
            partition_queue: false,
            base_polling_interval: DEFAULT_BASE_POLL_INTERVAL,
            max_polling_interval: DEFAULT_MAX_POLL_INTERVAL,
            max_depth: None,
            listen: true,
        }
    }

    // -----------------------------------------------------------------------
    // Builder methods (Task 38)
    // -----------------------------------------------------------------------

    /// Limit the number of concurrent workflows this worker runs from this queue.
    pub fn with_worker_concurrency(mut self, concurrency: i32) -> Self {
        self.worker_concurrency = Some(concurrency);
        self
    }

    /// Limit the total concurrent workflows globally across all workers.
    pub fn with_global_concurrency(mut self, concurrency: i32) -> Self {
        self.global_concurrency = Some(concurrency);
        self
    }

    /// Configure rate limiting for this queue.
    pub fn with_rate_limit(mut self, limiter: RateLimiter) -> Self {
        self.rate_limit = Some(limiter);
        self
    }

    /// Enable priority-based dequeuing (ORDER BY priority ASC, created_at ASC).
    pub fn with_priority(mut self) -> Self {
        self.priority_enabled = true;
        self
    }

    /// Enable partitioned queue mode.
    ///
    /// When enabled, workflows must be enqueued with a `queue_partition_key`.
    /// Each partition is processed with independent flow control.
    pub fn with_partition_queue(mut self) -> Self {
        self.partition_queue = true;
        self
    }

    /// Override the base polling interval.
    pub fn with_base_polling_interval(mut self, interval: Duration) -> Self {
        self.base_polling_interval = interval;
        self
    }

    /// Override the maximum polling interval.
    pub fn with_max_polling_interval(mut self, interval: Duration) -> Self {
        self.max_polling_interval = interval;
        self
    }

    /// Override the maximum tasks dequeued per iteration.
    pub fn with_max_tasks_per_iteration(mut self, max: i32) -> Self {
        self.max_tasks_per_iteration = max;
        self
    }

    /// Set the maximum queue depth for backpressure.
    ///
    /// When set, enqueue operations will be rejected with `QueueFull` if the
    /// current queue depth meets or exceeds this limit.
    pub fn with_max_depth(mut self, n: usize) -> Self {
        self.max_depth = Some(n);
        self
    }

    // -----------------------------------------------------------------------
    // Internal helpers
    // -----------------------------------------------------------------------

    fn to_queue_config(&self) -> QueueConfig {
        QueueConfig {
            name: self.name.clone(),
            worker_concurrency: self.worker_concurrency,
            global_concurrency: self.global_concurrency,
            priority_enabled: self.priority_enabled,
            rate_limit: self.rate_limit.as_ref().map(|rl| DbRateLimiter {
                limit: rl.limit,
                period_ms: rl.period.as_millis() as i64,
            }),
            max_tasks_per_iteration: self.max_tasks_per_iteration,
            partition_queue: self.partition_queue,
        }
    }
}

// ---------------------------------------------------------------------------
// QueueRegistry — holds per-queue state used before & during QueueRunner
// ---------------------------------------------------------------------------

/// Thread-safe registry of all registered queues.
/// Stored on DuradxContext, populated before launch.
pub struct QueueRegistry {
    /// queue name -> queue config
    queues: DashMap<String, WorkflowQueue>,
}

impl QueueRegistry {
    pub fn new() -> Self {
        Self {
            queues: DashMap::new(),
        }
    }

    /// Register a queue. Warns if the queue is already registered.
    pub fn register(&self, queue: WorkflowQueue) {
        let name = queue.name.clone();
        if self.queues.contains_key(&name) {
            warn!(queue_name = %name, "queue already registered, overwriting");
        }
        self.queues.insert(name, queue);
    }

    /// Get a queue by name.
    pub fn get(&self, name: &str) -> Option<WorkflowQueue> {
        self.queues.get(name).map(|q| q.clone())
    }

    /// List all registered queues.
    pub fn list(&self) -> Vec<WorkflowQueue> {
        self.queues.iter().map(|e| e.value().clone()).collect()
    }

    /// Set `listen = true` for the given queues, `listen = false` for all others.
    /// After this call only the named queues will be polled.
    /// The internal queue is always kept listening.
    pub fn set_listen_filter(&self, queue_names: &[&str]) {
        let allowed: HashSet<&str> = queue_names.iter().cloned().collect();
        for mut entry in self.queues.iter_mut() {
            let is_internal = entry.key() == DURADX_INTERNAL_QUEUE_NAME;
            entry.value_mut().listen = is_internal || allowed.contains(entry.key().as_str());
        }
    }
}

impl Default for QueueRegistry {
    fn default() -> Self {
        Self::new()
    }
}

// ---------------------------------------------------------------------------
// QueueRunner (Tasks 40-46)
// ---------------------------------------------------------------------------

/// Drives per-queue polling loops.
///
/// Call `start()` after `DuradxContext::launch()` to begin dequeuing.
/// Call `stop()` (or drop the token) to shut down all polling loops.
pub struct QueueRunner {
    task_handles: Vec<JoinHandle<()>>,
}

impl QueueRunner {
    /// Start polling loops for all queues that have `listen = true`.
    ///
    /// Returns a `QueueRunner` that owns the join handles.
    /// The loops run until `cancel` is triggered.
    pub fn start(
        registry: Arc<QueueRegistry>,
        system_db: Arc<SystemDatabase>,
        workflow_registry: Arc<WorkflowRegistry>,
        name_map: Arc<WorkflowNameMap>,
        executor_id: String,
        application_version: String,
        cancel: CancellationToken,
    ) -> Self {
        let queue_registry = registry.clone();
        // Determine which queues to poll.
        let all_queues = registry.list();
        let queues_to_poll: Vec<WorkflowQueue> = {
            let has_any_listen = all_queues.iter().any(|q| q.listen);
            if has_any_listen {
                // Only poll queues where listen = true, always include internal queue.
                all_queues
                    .into_iter()
                    .filter(|q| q.listen || q.name == DURADX_INTERNAL_QUEUE_NAME)
                    .collect()
            } else {
                // Default: poll all registered queues.
                all_queues
            }
        };

        let mut task_handles = Vec::with_capacity(queues_to_poll.len());

        for queue in queues_to_poll {
            let db = system_db.clone();
            let wf_reg = workflow_registry.clone();
            let nm = name_map.clone();
            let qr = queue_registry.clone();
            let eid = executor_id.clone();
            let appv = application_version.clone();
            let tok = cancel.clone();

            // Per-queue worker concurrency semaphore (None = unlimited).
            let semaphore: Option<Arc<Semaphore>> = queue
                .worker_concurrency
                .map(|c| Arc::new(Semaphore::new(c.max(1) as usize)));

            let handle = tokio::spawn(run_queue_loop(
                queue, db, wf_reg, nm, qr, eid, appv, tok, semaphore,
            ));
            task_handles.push(handle);
        }

        Self { task_handles }
    }

    /// Consume the runner and return the underlying join handles.
    ///
    /// Useful for transferring ownership of the handles to an external task manager
    /// (e.g. `DuradxContext::launch()` pushes them into `background_tasks`).
    pub fn into_handles(self) -> Vec<JoinHandle<()>> {
        self.task_handles
    }

    /// Wait for all polling loops to finish (they stop when cancel is triggered).
    pub async fn join(self) {
        for handle in self.task_handles {
            let _ = handle.await;
        }
    }
}

// ---------------------------------------------------------------------------
// Per-queue polling loop (Tasks 40-46)
// ---------------------------------------------------------------------------

async fn run_queue_loop(
    queue: WorkflowQueue,
    system_db: Arc<SystemDatabase>,
    workflow_registry: Arc<WorkflowRegistry>,
    name_map: Arc<WorkflowNameMap>,
    queue_registry: Arc<QueueRegistry>,
    executor_id: String,
    application_version: String,
    cancel: CancellationToken,
    semaphore: Option<Arc<Semaphore>>,
) {
    let queue_name = queue.name.clone();
    let base = queue.base_polling_interval;
    let max_interval = queue.max_polling_interval;
    let mut current_interval = base;

    debug!(queue_name = %queue_name, "queue polling loop started");

    loop {
        let mut had_backoff_error = false;

        // --- Collect partition keys to dequeue from ---
        let partition_keys: Vec<Option<String>> = if queue.partition_queue {
            match system_db.get_queue_partitions(&queue_name).await {
                Ok(keys) => keys.into_iter().map(Some).collect(),
                Err(e) => {
                    if is_serialization_or_lock_error(&e) {
                        had_backoff_error = true;
                    } else {
                        error!(
                            queue_name = %queue_name,
                            error = %e,
                            "error fetching queue partitions"
                        );
                    }
                    // Skip dequeue this iteration
                    let sleep = jitter_duration(current_interval, JITTER_MIN, JITTER_MAX);
                    current_interval = adjust_interval(
                        current_interval,
                        base,
                        max_interval,
                        had_backoff_error,
                    );
                    tokio::select! {
                        _ = tokio::time::sleep(sleep) => {}
                        _ = cancel.cancelled() => {
                            debug!(queue_name = %queue_name, "queue loop stopping (cancel)");
                            return;
                        }
                    }
                    continue;
                }
            }
        } else {
            vec![None]
        };

        // --- Dequeue from each partition ---
        for partition_key in partition_keys {
            // Check if worker concurrency allows more work.
            // We try to acquire a permit; if none available we skip this partition.
            let mut permit: Option<OwnedSemaphorePermit> = if let Some(ref sem) = semaphore {
                #[allow(clippy::mut_mutex_lock)]
                match sem.clone().try_acquire_owned() {
                    Ok(p) => Some(p),
                    Err(_) => {
                        debug!(
                            queue_name = %queue_name,
                            "worker concurrency limit reached, skipping dequeue"
                        );
                        continue;
                    }
                }
            } else {
                None
            };

            let input = DequeueWorkflowsInput {
                queue: queue.to_queue_config(),
                executor_id: executor_id.clone(),
                application_version: application_version.clone(),
                queue_partition_key: partition_key.clone(),
            };

            match system_db.dequeue_workflows(&input).await {
                Err(e) => {
                    // Drop permit immediately — workflow didn't start.
                    drop(permit);
                    if is_serialization_or_lock_error(&e) {
                        had_backoff_error = true;
                    } else {
                        error!(
                            queue_name = %queue_name,
                            partition = ?partition_key,
                            error = %e,
                            "error dequeuing workflows"
                        );
                    }
                }
                Ok(dequeued) => {
                    if !dequeued.is_empty() {
                        debug!(
                            queue_name = %queue_name,
                            num = dequeued.len(),
                            "dequeued workflows"
                        );
                    }

                    for wf in dequeued {
                        // Resolve workflow name -> FQN
                        let fqn = match name_map.get(&wf.name) {
                            Some(f) => f.clone(),
                            None => {
                                error!(
                                    queue_name = %queue_name,
                                    workflow_name = %wf.name,
                                    "workflow name not found in name_map"
                                );
                                continue;
                            }
                        };

                        let entry = match workflow_registry.get(&fqn) {
                            Some(e) => e.clone(),
                            None => {
                                error!(
                                    queue_name = %queue_name,
                                    fqn = %fqn,
                                    "workflow function not found in registry"
                                );
                                continue;
                            }
                        };

                        let db2 = system_db.clone();
                        let wf_reg2 = workflow_registry.clone();
                        let nm2 = name_map.clone();
                        let qr2 = queue_registry.clone();
                        let eid2 = executor_id.clone();
                        let appv2 = application_version.clone();
                        let cancel2 = cancel.clone();
                        // Move permit into the spawned task so it is released
                        // when the workflow finishes.
                        let permit2 = permit.take();

                        tokio::spawn(async move {
                            let _permit = permit2; // held for workflow duration
                            let result = crate::workflow::run_workflow(
                                &db2,
                                &wf_reg2,
                                &nm2,
                                &qr2,
                                &cancel2,
                                &appv2,
                                &wf.name, // application_id is workflow name here — matches Go
                                &eid2,
                                false, // enable_patching — queue runner doesn't have config context
                                &wf.name,
                                wf.input,
                                &[crate::workflow::WorkflowOption::WithWorkflowID(wf.id.clone())],
                                None,
                            )
                            .await;

                            if let Err(e) = result {
                                error!(
                                    workflow_id = %wf.id,
                                    error = %e,
                                    "error running dequeued workflow"
                                );
                            }
                        });

                        // When using semaphore-based concurrency (worker_concurrency set), only
                        // one permit was acquired for this iteration — stop after spawning one.
                        // Without a semaphore there is no concurrency limit at this layer, so
                        // spawn all dequeued workflows (the DB query already bounded the count).
                        if semaphore.is_some() {
                            break;
                        }
                    }
                }
            }
        }

        // --- Adjust polling interval ---
        current_interval = adjust_interval(current_interval, base, max_interval, had_backoff_error);
        let sleep = jitter_duration(current_interval, JITTER_MIN, JITTER_MAX);

        tokio::select! {
            _ = tokio::time::sleep(sleep) => {}
            _ = cancel.cancelled() => {
                debug!(queue_name = %queue_name, "queue polling loop stopping (cancel)");
                return;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Adjust the polling interval using exponential backoff or scaleback.
fn adjust_interval(
    current: Duration,
    base: Duration,
    max_interval: Duration,
    had_error: bool,
) -> Duration {
    if had_error {
        let new_ms = (current.as_millis() as f64 * BACKOFF_FACTOR) as u64;
        Duration::from_millis(new_ms).min(max_interval)
    } else {
        let new_ms = (current.as_millis() as f64 * SCALEBACK_FACTOR) as u64;
        Duration::from_millis(new_ms).max(base)
    }
}

/// Apply random jitter to a duration.
fn jitter_duration(d: Duration, min_factor: f64, max_factor: f64) -> Duration {
    let factor = rand::rng().random_range(min_factor..=max_factor);
    Duration::from_millis((d.as_millis() as f64 * factor) as u64)
}

/// Check if the error is a PostgreSQL serialization failure or lock-not-available error.
/// These are expected under contention and should trigger backoff rather than logging as errors.
fn is_serialization_or_lock_error(err: &crate::error::DuradxError) -> bool {
    // Check the Display representation for PgError codes we care about.
    // sqlx wraps PgError in its own error type; we inspect the string.
    let s = err.to_string();
    // PgError code 40001 = serialization_failure, 55P03 = lock_not_available
    s.contains("40001") || s.contains("55P03") || s.contains("serialization") || s.contains("lock")
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_workflow_queue_builder() {
        let q = WorkflowQueue::new("test-queue")
            .with_worker_concurrency(5)
            .with_global_concurrency(20)
            .with_rate_limit(RateLimiter {
                limit: 100,
                period: Duration::from_secs(60),
            })
            .with_priority()
            .with_partition_queue()
            .with_max_tasks_per_iteration(50);

        assert_eq!(q.name, "test-queue");
        assert_eq!(q.worker_concurrency, Some(5));
        assert_eq!(q.global_concurrency, Some(20));
        assert_eq!(q.priority_enabled, true);
        assert_eq!(q.partition_queue, true);
        assert_eq!(q.max_tasks_per_iteration, 50);
        assert!(q.rate_limit.is_some());
        let rl = q.rate_limit.unwrap();
        assert_eq!(rl.limit, 100);
        assert_eq!(rl.period, Duration::from_secs(60));
    }

    #[test]
    fn test_workflow_queue_defaults() {
        let q = WorkflowQueue::new("default-queue");
        assert_eq!(q.worker_concurrency, None);
        assert_eq!(q.global_concurrency, None);
        assert_eq!(q.priority_enabled, false);
        assert_eq!(q.partition_queue, false);
        assert_eq!(q.max_tasks_per_iteration, DEFAULT_MAX_TASKS_PER_ITER);
        assert_eq!(q.base_polling_interval, DEFAULT_BASE_POLL_INTERVAL);
        assert_eq!(q.max_polling_interval, DEFAULT_MAX_POLL_INTERVAL);
        assert!(q.listen);
    }

    #[test]
    fn test_queue_registry_register_and_list() {
        let reg = QueueRegistry::new();
        reg.register(WorkflowQueue::new("q1"));
        reg.register(WorkflowQueue::new("q2"));
        let list = reg.list();
        assert_eq!(list.len(), 2);
    }

    #[test]
    fn test_queue_registry_listen_filter() {
        let reg = QueueRegistry::new();
        reg.register(WorkflowQueue::new("q1"));
        reg.register(WorkflowQueue::new("q2"));
        reg.register(WorkflowQueue::new(DURADX_INTERNAL_QUEUE_NAME));

        reg.set_listen_filter(&["q1"]);

        assert_eq!(reg.get("q1").unwrap().listen, true);
        assert_eq!(reg.get("q2").unwrap().listen, false);
        // Internal queue is always kept listening
        assert_eq!(reg.get(DURADX_INTERNAL_QUEUE_NAME).unwrap().listen, true);
    }

    #[test]
    fn test_adjust_interval_backoff() {
        let base = Duration::from_millis(1000);
        let max = Duration::from_secs(30);
        let result = adjust_interval(base, base, max, true);
        assert_eq!(result, Duration::from_millis(2000));
    }

    #[test]
    fn test_adjust_interval_scaleback() {
        let base = Duration::from_millis(1000);
        let current = Duration::from_millis(5000);
        let max = Duration::from_secs(30);
        let result = adjust_interval(current, base, max, false);
        assert_eq!(result, Duration::from_millis(4500));
    }

    #[test]
    fn test_adjust_interval_scaleback_floor() {
        let base = Duration::from_millis(1000);
        let current = Duration::from_millis(1000); // already at base
        let max = Duration::from_secs(30);
        let result = adjust_interval(current, base, max, false);
        // Should not go below base
        assert_eq!(result, base);
    }

    #[test]
    fn test_adjust_interval_backoff_ceiling() {
        let base = Duration::from_millis(1000);
        let current = Duration::from_secs(20);
        let max = Duration::from_secs(30);
        let result = adjust_interval(current, base, max, true);
        // 20s * 2.0 = 40s but capped at 30s
        assert_eq!(result, max);
    }
}