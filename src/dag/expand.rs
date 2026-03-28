// Dynamic step expansion — spawn N steps at runtime from a template.
//
// Expansion is replay-safe: the list of expanded suffixes is checkpointed,
// so on replay the same set of dynamic steps is created regardless of
// whether the expansion logic produces different results.

use crate::dag::FailurePolicy;
use crate::error::{DuradxError, Result};
use crate::step::StepConfig;
use crate::workflow::WorkflowContext;

use serde::{de::DeserializeOwned, Serialize};
use std::future::Future;
use std::sync::Arc;
use tokio::sync::Semaphore;
use tracing::{debug, error};

/// A single dynamically-expanded step.
pub struct DynamicStep<I> {
    /// Unique suffix for this step (combined with base to form step_id_text).
    pub suffix: String,
    /// Input for this step.
    pub input: I,
}

/// Configuration for a step expansion group.
pub struct ExpansionConfig {
    /// Maximum concurrent dynamic steps.
    pub max_concurrency: usize,
    /// What to do when a dynamic step fails.
    pub on_failure: FailurePolicy,
}

impl Default for ExpansionConfig {
    fn default() -> Self {
        Self {
            max_concurrency: 64,
            on_failure: FailurePolicy::FailFast,
        }
    }
}

/// Result of expanding and executing dynamic steps.
#[derive(Debug, Clone, Serialize)]
pub struct ExpansionResult {
    /// Number of steps that completed successfully.
    pub completed: usize,
    /// Number of steps that failed.
    pub failed: usize,
    /// Total steps expanded.
    pub total: usize,
    /// Outputs keyed by suffix.
    pub outputs: serde_json::Map<String, serde_json::Value>,
}

impl WorkflowContext {
    /// Expand a template into N dynamic steps and execute them with bounded concurrency.
    ///
    /// The expansion (list of suffixes) is itself checkpointed as a durable step,
    /// so on replay the same set of dynamic steps is produced. Each dynamic step
    /// uses `step_id_text = "{base}:{suffix}"` for replay-safe checkpointing.
    ///
    /// # Arguments
    /// - `base` — base name for the expansion group
    /// - `steps` — list of dynamic steps to create
    /// - `config` — concurrency and failure configuration
    /// - `handler` — async function that executes each step
    pub async fn expand_steps<I, R, F, Fut>(
        &self,
        base: &str,
        steps: Vec<DynamicStep<I>>,
        config: ExpansionConfig,
        handler: F,
    ) -> Result<ExpansionResult>
    where
        I: Serialize + DeserializeOwned + Send + Sync + Clone + 'static,
        R: Serialize + DeserializeOwned + Send + 'static,
        F: Fn(WorkflowContext, I) -> Fut + Send + Sync + Clone + 'static,
        Fut: Future<Output = Result<R>> + Send + 'static,
    {
        // Step 1: Checkpoint the expansion (list of suffixes)
        let suffixes: Vec<String> = steps.iter().map(|s| s.suffix.clone()).collect();
        let checkpoint_id = format!("{base}:__expansion__");

        let checkpointed_suffixes: Vec<String> = self
            .run_as_step(
                &checkpoint_id,
                &StepConfig::new()
                    .with_name(&checkpoint_id)
                    .with_step_id_text(&checkpoint_id),
                || {
                    let s = suffixes.clone();
                    async move { Ok(s) }
                },
            )
            .await?;

        // Step 2: Execute each dynamic step
        let semaphore = Arc::new(Semaphore::new(config.max_concurrency));
        let mut handles = Vec::new();

        // Build input map from steps
        let input_map: std::collections::HashMap<String, I> = steps
            .into_iter()
            .map(|s| (s.suffix, s.input))
            .collect();

        for suffix in &checkpointed_suffixes {
            let step_id_text = format!("{base}:{suffix}");
            let input = match input_map.get(suffix) {
                Some(i) => i.clone(),
                None => {
                    // On replay, the input may not be available — skip
                    // (the step was already checkpointed)
                    continue;
                }
            };

            let sem = semaphore.clone();
            let wf = self.clone();
            let handler_clone = handler.clone();
            let suffix_owned = suffix.clone();
            let step_text = step_id_text.clone();

            let handle = tokio::spawn(async move {
                let _permit = sem.acquire().await.map_err(|_| {
                    DuradxError::Internal("expansion semaphore closed".to_string())
                })?;

                let step_cfg = StepConfig::new()
                    .with_name(&step_text)
                    .with_step_id_text(&step_text);

                let result: R = wf
                    .run_as_step(
                        &step_text,
                        &step_cfg,
                        || {
                            let h = handler_clone.clone();
                            let wf2 = wf.clone();
                            let inp = input.clone();
                            async move { h(wf2, inp).await }
                        },
                    )
                    .await?;

                let value = serde_json::to_value(&result).map_err(|e| {
                    DuradxError::Internal(format!("failed to serialize expansion result: {e}"))
                })?;

                Ok::<(String, serde_json::Value), DuradxError>((suffix_owned, value))
            });

            handles.push(handle);
        }

        // Step 3: Collect results
        let mut outputs = serde_json::Map::new();
        let mut completed = 0usize;
        let mut failed = 0usize;

        for handle in handles {
            match handle.await {
                Ok(Ok((suffix, value))) => {
                    outputs.insert(suffix, value);
                    completed += 1;
                }
                Ok(Err(e)) => {
                    error!(error = %e, "dynamic step failed");
                    failed += 1;
                    match config.on_failure {
                        FailurePolicy::FailFast => return Err(e),
                        FailurePolicy::Continue => {}
                    }
                }
                Err(join_err) => {
                    error!(error = %join_err, "dynamic step task panicked");
                    failed += 1;
                    match config.on_failure {
                        FailurePolicy::FailFast => {
                            return Err(DuradxError::Internal(format!(
                                "dynamic step panicked: {join_err}"
                            )));
                        }
                        FailurePolicy::Continue => {}
                    }
                }
            }
        }

        debug!(
            base = %base,
            completed = completed,
            failed = failed,
            total = checkpointed_suffixes.len(),
            "expansion complete"
        );

        Ok(ExpansionResult {
            completed,
            failed,
            total: checkpointed_suffixes.len(),
            outputs,
        })
    }
}
