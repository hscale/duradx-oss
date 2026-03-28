// Step execution engine — the atomic durable unit inside a workflow.
//
// Phase 4 Tasks 24-28 implementation:
// - Task 24: StepConfig, RetryConfig, StepOption, StepHandle, StepOutcome types
// - Task 25: WorkflowContext::run_as_step() — checkpoint/replay core
// - Task 26: execute_with_retry() — exponential backoff
// - Task 27: WorkflowContext::go_step() — deterministic concurrent step
// - Task 28: WorkflowContext::select_step() — first-wins select, durable

use crate::db::queries::operation::{
    CheckOperationExecutionInput, RecordOperationResultInput,
};
use crate::error::{DuradxError, Result};
use crate::serialization;
use crate::workflow::WorkflowContext;
use serde::{de::DeserializeOwned, Serialize};
use std::future::Future;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::oneshot;
use tracing::{error, warn};

// ---------------------------------------------------------------------------
// Defaults (ported from Go constants)
// ---------------------------------------------------------------------------

const DEFAULT_MAX_RETRIES: i32 = 0;
const DEFAULT_BASE_INTERVAL_MS: u64 = 100;
const DEFAULT_MAX_INTERVAL_MS: u64 = 5_000;
const DEFAULT_BACKOFF_FACTOR: f64 = 2.0;

// ---------------------------------------------------------------------------
// Task 24: Types
// ---------------------------------------------------------------------------

/// Retry configuration with exponential backoff.
#[derive(Debug, Clone)]
pub struct RetryConfig {
    /// Maximum number of retry attempts (default: 0 = no retries).
    pub max_retries: i32,
    /// Base interval between retries in milliseconds (default: 100ms).
    pub base_interval_ms: u64,
    /// Maximum interval between retries in milliseconds (default: 5000ms).
    pub max_interval_ms: u64,
    /// Backoff multiplier (default: 2.0).
    pub backoff_factor: f64,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: DEFAULT_MAX_RETRIES,
            base_interval_ms: DEFAULT_BASE_INTERVAL_MS,
            max_interval_ms: DEFAULT_MAX_INTERVAL_MS,
            backoff_factor: DEFAULT_BACKOFF_FACTOR,
        }
    }
}

/// Configuration for step execution.
#[derive(Debug, Clone)]
pub struct StepConfig {
    /// Optional name for the step (used in logging and DB records).
    pub name: Option<String>,
    /// Retry configuration for this step.
    pub retries: RetryConfig,
    /// Override the auto-incremented step ID (testing utility).
    pub(crate) next_step_id: Option<i32>,
    /// Path-based step ID for DAG/dynamic workflows. When set, this text ID
    /// is used for checkpoint lookup/recording instead of the integer counter.
    pub(crate) step_id_text: Option<String>,
}

impl Default for StepConfig {
    fn default() -> Self {
        Self {
            name: None,
            retries: RetryConfig::default(),
            next_step_id: None,
            step_id_text: None,
        }
    }
}

impl StepConfig {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_name(mut self, name: impl Into<String>) -> Self {
        self.name = Some(name.into());
        self
    }

    pub fn with_max_retries(mut self, max_retries: i32) -> Self {
        self.retries.max_retries = max_retries;
        self
    }

    pub fn with_base_interval_ms(mut self, ms: u64) -> Self {
        self.retries.base_interval_ms = ms;
        self
    }

    pub fn with_max_interval_ms(mut self, ms: u64) -> Self {
        self.retries.max_interval_ms = ms;
        self
    }

    pub fn with_backoff_factor(mut self, factor: f64) -> Self {
        self.retries.backoff_factor = factor;
        self
    }

    pub fn with_next_step_id(mut self, step_id: i32) -> Self {
        self.next_step_id = Some(step_id);
        self
    }

    pub fn with_step_id_text(mut self, text_id: impl Into<String>) -> Self {
        self.step_id_text = Some(text_id.into());
        self
    }
}

/// Outcome of a concurrent step (returned via StepHandle channel).
#[derive(Debug)]
pub struct StepOutcome<R> {
    pub result: Option<R>,
    pub error: Option<DuradxError>,
}

impl<R> StepOutcome<R> {
    pub fn ok(result: R) -> Self {
        Self {
            result: Some(result),
            error: None,
        }
    }

    pub fn err(e: DuradxError) -> Self {
        Self {
            result: None,
            error: Some(e),
        }
    }

    /// Consume the outcome into a Result<R>.
    pub fn into_result(self) -> Result<R> {
        match self.error {
            Some(e) => Err(e),
            None => match self.result {
                Some(r) => Ok(r),
                None => Err(DuradxError::StepExecution(
                    "step outcome has no result and no error".to_string(),
                )),
            },
        }
    }
}

/// Handle to a concurrently running step (returned by go_step).
///
/// The step ID is pre-generated deterministically so that replay produces
/// the same step order even when tasks run in different real-world orders.
pub struct StepHandle<R> {
    pub(crate) step_id: i32,
    pub(crate) step_id_text: Option<String>,
    pub(crate) receiver: oneshot::Receiver<StepOutcome<R>>,
}

impl<R> StepHandle<R> {
    /// Wait for the step to complete and return its result.
    pub async fn await_result(self) -> Result<R> {
        match self.receiver.await {
            Ok(outcome) => outcome.into_result(),
            Err(_) => Err(DuradxError::StepExecution(
                "step task was dropped before completing".to_string(),
            )),
        }
    }
}

// ---------------------------------------------------------------------------
// Helpers
// ---------------------------------------------------------------------------

/// Current epoch milliseconds.
fn now_epoch_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or(Duration::ZERO)
        .as_millis() as i64
}

/// Task 26: Execute a fallible async factory with exponential backoff retry.
///
/// `factory` is called once per attempt (must be FnMut so it can be called
/// multiple times on retry). For the no-retry case it is called exactly once.
/// Mirrors Go's `executeStepWithRetry`.
async fn execute_with_retry<F, Fut, R>(
    ctx: &WorkflowContext,
    step_name: &str,
    retry: &RetryConfig,
    mut factory: F,
) -> (Option<R>, Option<DuradxError>)
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<R>>,
{
    match factory().await {
        Ok(r) => return (Some(r), None),
        Err(e) if retry.max_retries <= 0 => return (None, Some(e)),
        Err(first_err) => {
            let mut last_err = first_err;
            for attempt in 1i32..=retry.max_retries {
                // Exponential backoff: base * factor^(attempt-1), capped at max
                let raw_ms = if attempt == 1 {
                    retry.base_interval_ms as f64
                } else {
                    retry.base_interval_ms as f64
                        * retry.backoff_factor.powi(attempt as i32 - 1)
                };
                let delay_ms = raw_ms.min(retry.max_interval_ms as f64) as u64;

                error!(
                    step_name = step_name,
                    attempt = attempt,
                    max_retries = retry.max_retries,
                    delay_ms = delay_ms,
                    error = %last_err,
                    "step failed, retrying"
                );

                // Respect workflow cancellation during sleep
                tokio::select! {
                    _ = ctx.cancellation_token().cancelled() => {
                        return (None, Some(DuradxError::StepExecution(format!(
                            "context cancelled during retry of step '{step_name}'"
                        ))));
                    }
                    _ = tokio::time::sleep(Duration::from_millis(delay_ms)) => {}
                }

                match factory().await {
                    Ok(r) => return (Some(r), None),
                    Err(e) => last_err = e,
                }
            }

            // All retries exhausted
            let exceeded = DuradxError::MaxStepRetriesExceeded {
                workflow_id: ctx.workflow_id().to_string(),
                step_name: step_name.to_string(),
                max_retries: retry.max_retries,
            };
            (None, Some(exceeded))
        }
    }
}

// ---------------------------------------------------------------------------
// Task 25: WorkflowContext::run_as_step
// ---------------------------------------------------------------------------

impl WorkflowContext {
    /// Execute a function as a durable step within this workflow.
    ///
    /// Behaviour:
    /// 1. If already inside a step (`is_within_step`), run `func` directly —
    ///    nested steps are not checkpointed.
    /// 2. Advance the step counter and check the DB for a prior recording.
    ///    If found, deserialize and return the cached result (replay path).
    /// 3. Otherwise, run `func` (with retries), serialize the output,
    ///    and record it in `operation_outputs` (live-execution path).
    ///
    /// `step_name` is stored in the DB and must match on replay; pass a
    /// stable identifier (e.g. the function's module path).
    ///
    /// `func` must be `FnMut` so it can be re-invoked on each retry attempt.
    /// For the common default case of zero retries it is called exactly once.
    pub async fn run_as_step<R, F, Fut>(
        &self,
        step_name: &str,
        config: &StepConfig,
        mut func: F,
    ) -> Result<R>
    where
        R: Serialize + DeserializeOwned + Send,
        F: FnMut() -> Fut,
        Fut: Future<Output = Result<R>> + Send,
    {
        // Nested step — execute directly without checkpointing.
        if self.is_within_step() {
            return func().await;
        }

        let step_id = config.next_step_id.unwrap_or_else(|| self.next_step_id());
        let step_id_text = config.step_id_text.clone();
        let workflow_id = self.workflow_id().to_string();
        let effective_name = config
            .name
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(step_name)
            .to_string();

        // --- Checkpoint lookup ---
        let check_input = CheckOperationExecutionInput {
            workflow_id: workflow_id.clone(),
            step_id,
            step_name: effective_name.clone(),
            step_id_text: step_id_text.clone(),
        };

        match self.system_db().check_operation_execution(&check_input).await {
            Ok(Some(recorded)) => {
                // Replay path: return cached result
                if let Some(err_str) = recorded.error {
                    return Err(DuradxError::StepExecution(format!(
                        "replayed error from step '{effective_name}' in workflow '{workflow_id}': {err_str}"
                    )));
                }
                let result: R = serialization::decode_option(&recorded.output)?;
                return Ok(result);
            }
            Err(DuradxError::Cancelled { .. }) => {
                return Err(DuradxError::Cancelled { workflow_id });
            }
            Err(e) => return Err(e),
            Ok(None) => {} // not yet executed — fall through
        }

        // --- Live execution path ---
        self.enter_step();
        let started_at = now_epoch_ms();

        let (step_output, step_error) =
            execute_with_retry(self, &effective_name, &config.retries, func).await;

        self.exit_step();
        let completed_at = now_epoch_ms();

        // Serialize output (None when step errored)
        let encoded_output: Option<String> = match &step_output {
            Some(v) => Some(serialization::encode(v)?),
            None => None,
        };

        // Serialize error (None when step succeeded)
        let encoded_error: Option<String> = step_error
            .as_ref()
            .map(|e| e.to_string());

        // Record result in DB
        let record_input = RecordOperationResultInput {
            workflow_id: workflow_id.clone(),
            step_id,
            step_name: effective_name.clone(),
            output: encoded_output,
            error: encoded_error,
            started_at_epoch_ms: started_at,
            completed_at_epoch_ms: completed_at,
            step_id_text,
        };

        self.system_db()
            .record_operation_result(&record_input)
            .await
            .map_err(|e| {
                DuradxError::StepExecution(format!(
                    "failed to record step '{effective_name}' in workflow '{workflow_id}': {e}"
                ))
            })?;

        // Return the result or error from the step
        match step_error {
            Some(e) => Err(e),
            None => step_output.ok_or_else(|| {
                DuradxError::StepExecution(format!(
                    "step '{effective_name}' produced no output and no error"
                ))
            }),
        }
    }

    // -----------------------------------------------------------------------
    // Task 27: go_step
    // -----------------------------------------------------------------------

    /// Spawn a step as a concurrent Tokio task, returning a `StepHandle`.
    ///
    /// The step ID is pre-generated before spawning so that replay always
    /// assigns the same ID regardless of task scheduling order. This mirrors
    /// Go's `Go()` function which calls `nextStepID()` synchronously before
    /// launching the goroutine.
    pub fn go_step<R, F, Fut>(
        &self,
        step_name: &str,
        config: StepConfig,
        func: F,
    ) -> Result<StepHandle<R>>
    where
        R: Serialize + DeserializeOwned + Send + 'static,
        F: FnMut() -> Fut + Send + 'static,
        Fut: Future<Output = Result<R>> + Send + 'static,
    {
        if self.is_within_step() {
            return Err(DuradxError::StepExecution(
                "cannot call go_step from within a step".to_string(),
            ));
        }

        // Pre-generate the step ID deterministically (must happen synchronously
        // before the task is spawned so replay order is preserved).
        let step_id = config.next_step_id.unwrap_or_else(|| self.next_step_id());
        let step_id_text = config.step_id_text.clone();
        let (tx, rx) = oneshot::channel();

        // Clone what the task needs; WorkflowContext is Clone + cheap.
        let ctx = self.clone();
        let name = step_name.to_string();

        tokio::spawn(async move {
            // Build a StepConfig that carries the pre-generated step ID.
            // We override the internal step counter by loading a fixed ID.
            let outcome = ctx
                .run_as_step_with_id(step_id, &name, &config, func)
                .await;

            let step_outcome = match outcome {
                Ok(r) => StepOutcome::ok(r),
                Err(e) => StepOutcome::err(e),
            };

            // Ignore send error — receiver may have been dropped if workflow
            // was cancelled before awaiting the handle.
            let _ = tx.send(step_outcome);
        });

        Ok(StepHandle {
            step_id,
            step_id_text,
            receiver: rx,
        })
    }

    // -----------------------------------------------------------------------
    // Task 28: select_step
    // -----------------------------------------------------------------------

    /// Wait for the first of several concurrent `StepHandle`s to complete.
    ///
    /// Checkpoints the index of the winning handle so that replay is
    /// deterministic. Mirrors Go's `Select()` function.
    ///
    /// Returns the result of the first step that finishes.
    pub async fn select_step<R>(
        &self,
        handles: Vec<StepHandle<R>>,
        step_name: &str,
    ) -> Result<R>
    where
        R: Serialize + DeserializeOwned + Send + 'static,
    {
        if handles.is_empty() {
            warn!("select_step called with empty handles slice, returning error");
            return Err(DuradxError::StepExecution(
                "select_step requires at least one StepHandle".to_string(),
            ));
        }

        // The select itself is a step so the chosen index is checkpointed.
        // We wrap the actual wait in run_as_step using a special name.
        let effective_name = if step_name.is_empty() {
            "DURADX.select"
        } else {
            step_name
        };

        // Convert each StepHandle's receiver into a future that yields (index, outcome).
        // Collect them into a Vec<Pin<Box<dyn Future>>> for select.
        let step_id = self.next_step_id();

        // --- Checkpoint lookup ---
        let check_input = CheckOperationExecutionInput {
            workflow_id: self.workflow_id().to_string(),
            step_id,
            step_name: effective_name.to_string(),
            step_id_text: None, // select_step always uses integer IDs
        };

        match self.system_db().check_operation_execution(&check_input).await {
            Ok(Some(recorded)) => {
                // Replay path: we checkpointed which handle won (its step_id).
                if let Some(err_str) = recorded.error {
                    return Err(DuradxError::StepExecution(format!(
                        "replayed error from select_step '{effective_name}': {err_str}"
                    )));
                }
                // The recorded output is the winning step_id (i32).
                let winning_step_id: i32 = serialization::decode_option(&recorded.output)?;

                // Find the matching handle and await it; drop the rest.
                for handle in handles {
                    if handle.step_id == winning_step_id {
                        return handle.await_result().await;
                    }
                }
                return Err(DuradxError::StepExecution(format!(
                    "replay: winning step_id {winning_step_id} not found in handles"
                )));
            }
            Err(DuradxError::Cancelled { workflow_id }) => {
                return Err(DuradxError::Cancelled { workflow_id });
            }
            Err(e) => return Err(e),
            Ok(None) => {}
        }

        // --- Live execution: race all handles ---
        let started_at = now_epoch_ms();
        let workflow_id = self.workflow_id().to_string();

        // Build a list of (step_id, future) pairs.
        // We convert each receiver into a future that resolves with (step_id, outcome).
        let mut futures: Vec<(i32, oneshot::Receiver<StepOutcome<R>>)> =
            handles.into_iter().map(|h| (h.step_id, h.receiver)).collect();

        // Poll until one completes (respecting cancellation).
        let (winning_id, outcome) = loop {
            let mut selected: Option<(i32, StepOutcome<R>)> = None;

            for (sid, recv) in &mut futures {
                // Non-blocking try_recv to find first ready
                if let Ok(outcome) = recv.try_recv() {
                    selected = Some((*sid, outcome));
                    break;
                }
            }

            if let Some(pair) = selected {
                break pair;
            }

            // Check cancellation
            if self.cancellation_token().is_cancelled() {
                return Err(DuradxError::Cancelled {
                    workflow_id: workflow_id.clone(),
                });
            }

            // Yield to allow spawned tasks to make progress
            tokio::task::yield_now().await;
        };

        let completed_at = now_epoch_ms();

        // Checkpoint the winning step_id so replay can reproduce this choice.
        let encoded_winner = serialization::encode(&winning_id)?;
        let record_input = RecordOperationResultInput {
            workflow_id: workflow_id.clone(),
            step_id,
            step_name: effective_name.to_string(),
            output: Some(encoded_winner),
            error: None,
            started_at_epoch_ms: started_at,
            completed_at_epoch_ms: completed_at,
            step_id_text: None, // select_step uses integer IDs
        };

        self.system_db()
            .record_operation_result(&record_input)
            .await
            .map_err(|e| {
                DuradxError::StepExecution(format!(
                    "failed to record select_step '{effective_name}' in workflow '{workflow_id}': {e}"
                ))
            })?;

        outcome.into_result()
    }

    // -----------------------------------------------------------------------
    // Internal: run_as_step with a pre-supplied step_id (used by go_step)
    // -----------------------------------------------------------------------

    pub(crate) async fn run_as_step_with_id<R, F, Fut>(
        &self,
        step_id: i32,
        step_name: &str,
        config: &StepConfig,
        func: F,
    ) -> Result<R>
    where
        R: Serialize + DeserializeOwned + Send,
        F: FnMut() -> Fut,
        Fut: Future<Output = Result<R>> + Send,
    {
        let workflow_id = self.workflow_id().to_string();
        let step_id_text = config.step_id_text.clone();
        let effective_name = config
            .name
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(step_name)
            .to_string();

        // --- Checkpoint lookup ---
        let check_input = CheckOperationExecutionInput {
            workflow_id: workflow_id.clone(),
            step_id,
            step_name: effective_name.clone(),
            step_id_text: step_id_text.clone(),
        };

        match self.system_db().check_operation_execution(&check_input).await {
            Ok(Some(recorded)) => {
                if let Some(err_str) = recorded.error {
                    return Err(DuradxError::StepExecution(format!(
                        "replayed error from step '{effective_name}' in workflow '{workflow_id}': {err_str}"
                    )));
                }
                let result: R = serialization::decode_option(&recorded.output)?;
                return Ok(result);
            }
            Err(DuradxError::Cancelled { .. }) => {
                return Err(DuradxError::Cancelled { workflow_id });
            }
            Err(e) => return Err(e),
            Ok(None) => {}
        }

        // --- Live execution ---
        self.enter_step();
        let started_at = now_epoch_ms();

        let (step_output, step_error) =
            execute_with_retry(self, &effective_name, &config.retries, func).await;

        self.exit_step();
        let completed_at = now_epoch_ms();

        let encoded_output: Option<String> = match &step_output {
            Some(v) => Some(serialization::encode(v)?),
            None => None,
        };
        let encoded_error: Option<String> = step_error.as_ref().map(|e| e.to_string());

        let record_input = RecordOperationResultInput {
            workflow_id: workflow_id.clone(),
            step_id,
            step_name: effective_name.clone(),
            output: encoded_output,
            error: encoded_error,
            started_at_epoch_ms: started_at,
            completed_at_epoch_ms: completed_at,
            step_id_text,
        };

        self.system_db()
            .record_operation_result(&record_input)
            .await
            .map_err(|e| {
                DuradxError::StepExecution(format!(
                    "failed to record step '{effective_name}' in workflow '{workflow_id}': {e}"
                ))
            })?;

        match step_error {
            Some(e) => Err(e),
            None => step_output.ok_or_else(|| {
                DuradxError::StepExecution(format!(
                    "step '{effective_name}' produced no output and no error"
                ))
            }),
        }
    }
}