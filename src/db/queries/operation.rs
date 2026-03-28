// Operation output DB query operations.
//
// Ported from Go system_database.go operation_outputs section.
// All methods are on `impl SystemDatabase` using sqlx runtime queries
// with dynamic schema name interpolation.

use crate::db::{SystemDatabase, PG_ERROR_UNIQUE_VIOLATION};
use crate::error::{DuradxError, Result};
use crate::workflow::{StepInfo, WorkflowStatusType};
use sqlx::{Executor, Postgres, Row, Transaction};
use tracing::warn;

// ---------------------------------------------------------------------------
// Input / Output structs
// ---------------------------------------------------------------------------

pub struct RecordOperationResultInput {
    pub workflow_id: String,
    pub step_id: i32,
    pub step_name: String,
    pub output: Option<String>,
    pub error: Option<String>,
    pub started_at_epoch_ms: i64,
    pub completed_at_epoch_ms: i64,
    /// Path-based step ID for DAG/dynamic workflows. When set, used as the
    /// unique identifier instead of the integer `step_id`.
    pub step_id_text: Option<String>,
}

pub struct RecordChildWorkflowInput {
    pub parent_workflow_id: String,
    pub child_workflow_id: String,
    pub step_id: i32,
    pub step_name: String,
    pub step_id_text: Option<String>,
}

pub struct RecordChildGetResultInput {
    pub parent_workflow_id: String,
    pub child_workflow_id: String,
    pub step_id: i32,
    pub output: Option<String>,
    pub error: Option<String>,
    pub started_at_epoch_ms: i64,
    pub completed_at_epoch_ms: i64,
    pub step_id_text: Option<String>,
}

pub struct CheckOperationExecutionInput {
    pub workflow_id: String,
    pub step_id: i32,
    pub step_name: String,
    /// When set, lookup by text ID instead of integer function_id.
    pub step_id_text: Option<String>,
}

/// Result of a previously recorded operation execution.
pub struct RecordedResult {
    pub output: Option<String>,
    pub error: Option<String>,
}

pub struct GetWorkflowStepsInput {
    pub workflow_id: String,
    pub load_output: bool,
}

// ---------------------------------------------------------------------------
// impl SystemDatabase — operation output queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Record the result of a step execution.
    ///
    /// Inserts into operation_outputs. Returns `ConflictingWorkflowID` on unique violation.
    pub async fn record_operation_result(
        &self,
        input: &RecordOperationResultInput,
    ) -> Result<()> {
        self.record_operation_result_impl(input, self.pg()).await
    }

    /// Record the result of a step execution within a transaction.
    pub async fn record_operation_result_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &RecordOperationResultInput,
    ) -> Result<()> {
        self.record_operation_result_impl(input, &mut **tx).await
    }

    async fn record_operation_result_impl<'e, E>(
        &self,
        input: &RecordOperationResultInput,
        executor: E,
    ) -> Result<()>
    where
        E: Executor<'e, Database = Postgres>,
    {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"INSERT INTO {schema}.operation_outputs
                (workflow_uuid, function_id, output, error, function_name, started_at_epoch_ms, completed_at_epoch_ms, step_id_text)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8)"#
        );

        sqlx::query(&query)
            .bind(&input.workflow_id)
            .bind(input.step_id)
            .bind(&input.output)
            .bind(&input.error)
            .bind(&input.step_name)
            .bind(input.started_at_epoch_ms)
            .bind(input.completed_at_epoch_ms)
            .bind(&input.step_id_text)
            .execute(executor)
            .await
            .map_err(|e| {
                if let sqlx::Error::Database(ref db_err) = e {
                    if db_err.code().as_deref() == Some(PG_ERROR_UNIQUE_VIOLATION) {
                        return DuradxError::ConflictingWorkflowID {
                            workflow_id: input.workflow_id.clone(),
                        };
                    }
                }
                DuradxError::Database(e)
            })?;

        Ok(())
    }

    /// Record a child workflow invocation in the parent's operation outputs.
    ///
    /// Returns a descriptive error on unique violation (non-deterministic workflow).
    pub async fn record_child_workflow(
        &self,
        input: &RecordChildWorkflowInput,
    ) -> Result<()> {
        self.record_child_workflow_impl(input, self.pg()).await
    }

    /// Record a child workflow invocation within a transaction.
    pub async fn record_child_workflow_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &RecordChildWorkflowInput,
    ) -> Result<()> {
        self.record_child_workflow_impl(input, &mut **tx).await
    }

    async fn record_child_workflow_impl<'e, E>(
        &self,
        input: &RecordChildWorkflowInput,
        executor: E,
    ) -> Result<()>
    where
        E: Executor<'e, Database = Postgres>,
    {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"INSERT INTO {schema}.operation_outputs
                (workflow_uuid, function_id, function_name, child_workflow_id, step_id_text)
                VALUES ($1, $2, $3, $4, $5)"#
        );

        let result = sqlx::query(&query)
            .bind(&input.parent_workflow_id)
            .bind(input.step_id)
            .bind(&input.step_name)
            .bind(&input.child_workflow_id)
            .bind(&input.step_id_text)
            .execute(executor)
            .await
            .map_err(|e| {
                if let sqlx::Error::Database(ref db_err) = e {
                    if db_err.code().as_deref() == Some(PG_ERROR_UNIQUE_VIOLATION) {
                        return DuradxError::Internal(format!(
                            "child workflow {} already registered for parent workflow {} (operation ID: {}). Is your workflow deterministic?",
                            input.child_workflow_id, input.parent_workflow_id, input.step_id
                        ));
                    }
                }
                DuradxError::Database(e)
            })?;

        if result.rows_affected() == 0 {
            warn!(
                parent_workflow_id = %input.parent_workflow_id,
                child_workflow_id = %input.child_workflow_id,
                step_id = input.step_id,
                "record_child_workflow: no rows were affected by the insert"
            );
        }

        Ok(())
    }

    /// Check if a child workflow has been recorded for a given step.
    ///
    /// Returns `Some(child_workflow_id)` if found, `None` if no record exists.
    pub async fn check_child_workflow(
        &self,
        workflow_id: &str,
        function_id: i32,
    ) -> Result<Option<String>> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"SELECT child_workflow_id
               FROM {schema}.operation_outputs
               WHERE workflow_uuid = $1 AND function_id = $2"#
        );

        let row = sqlx::query(&query)
            .bind(workflow_id)
            .bind(function_id)
            .fetch_optional(self.pg())
            .await?;

        match row {
            Some(row) => {
                let child_id: Option<String> = row.get("child_workflow_id");
                Ok(child_id)
            }
            None => Ok(None),
        }
    }

    /// List all child workflow IDs for a given parent workflow.
    ///
    /// Queries `operation_outputs` for all rows where `child_workflow_id IS NOT NULL`
    /// for the specified parent workflow. Returns the list of child workflow IDs.
    pub async fn list_child_workflow_ids(
        &self,
        parent_workflow_id: &str,
    ) -> Result<Vec<String>> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"SELECT child_workflow_id
               FROM {schema}.operation_outputs
               WHERE workflow_uuid = $1 AND child_workflow_id IS NOT NULL"#
        );

        let rows = sqlx::query(&query)
            .bind(parent_workflow_id)
            .fetch_all(self.pg())
            .await?;

        let ids: Vec<String> = rows
            .iter()
            .filter_map(|row| {
                let id: Option<String> = row.get("child_workflow_id");
                id
            })
            .collect();

        Ok(ids)
    }

    /// Record the result of getting a child workflow's output.
    ///
    /// Uses ON CONFLICT DO NOTHING to be idempotent.
    pub async fn record_child_get_result(
        &self,
        input: &RecordChildGetResultInput,
    ) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"INSERT INTO {schema}.operation_outputs
                (workflow_uuid, function_id, function_name, output, error, child_workflow_id, started_at_epoch_ms, completed_at_epoch_ms, step_id_text)
                VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)
                ON CONFLICT DO NOTHING"#
        );

        sqlx::query(&query)
            .bind(&input.parent_workflow_id)
            .bind(input.step_id)
            .bind("DURADX.getResult")
            .bind(&input.output)
            .bind(&input.error)
            .bind(&input.child_workflow_id)
            .bind(input.started_at_epoch_ms)
            .bind(input.completed_at_epoch_ms)
            .bind(&input.step_id_text)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Check if a step has been previously executed for a workflow.
    ///
    /// Uses READ COMMITTED isolation across two queries:
    /// 1. Verify the workflow exists and is not cancelled
    /// 2. Check for existing operation output
    ///
    /// Returns `None` if the step has not been executed yet.
    /// Returns `Err(Cancelled)` if the workflow has been cancelled.
    /// Returns `Err(NonExistentWorkflow)` if the workflow does not exist.
    pub async fn check_operation_execution(
        &self,
        input: &CheckOperationExecutionInput,
    ) -> Result<Option<RecordedResult>> {
        let mut tx = self.pg().begin().await?;
        let result = self.check_operation_execution_impl(input, &mut tx).await?;
        // No commit needed — read-only transaction, rollback on drop is fine.
        Ok(result)
    }

    /// Check if a step has been previously executed, using a caller-provided transaction.
    pub async fn check_operation_execution_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &CheckOperationExecutionInput,
    ) -> Result<Option<RecordedResult>> {
        self.check_operation_execution_impl(input, tx).await
    }

    async fn check_operation_execution_impl(
        &self,
        input: &CheckOperationExecutionInput,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<Option<RecordedResult>> {
        let schema = self.sanitized_schema();

        // Query 1: Check workflow status
        let status_query = format!(
            "SELECT status FROM {schema}.workflow_status WHERE workflow_uuid = $1"
        );

        let status_row = sqlx::query(&status_query)
            .bind(&input.workflow_id)
            .fetch_optional(&mut **tx)
            .await?;

        let status_row = match status_row {
            Some(row) => row,
            None => {
                return Err(DuradxError::NonExistentWorkflow {
                    workflow_id: input.workflow_id.clone(),
                });
            }
        };

        let status: String = status_row.get("status");
        if status == WorkflowStatusType::CANCELLED {
            return Err(DuradxError::Cancelled {
                workflow_id: input.workflow_id.clone(),
            });
        }

        // Query 2: Check operation outputs — branch on text vs integer step ID
        let step_row = if let Some(ref text_id) = input.step_id_text {
            let step_query = format!(
                r#"SELECT output, error, function_name
                   FROM {schema}.operation_outputs
                   WHERE workflow_uuid = $1 AND step_id_text = $2"#
            );
            sqlx::query(&step_query)
                .bind(&input.workflow_id)
                .bind(text_id)
                .fetch_optional(&mut **tx)
                .await?
        } else {
            let step_query = format!(
                r#"SELECT output, error, function_name
                   FROM {schema}.operation_outputs
                   WHERE workflow_uuid = $1 AND function_id = $2"#
            );
            sqlx::query(&step_query)
                .bind(&input.workflow_id)
                .bind(input.step_id)
                .fetch_optional(&mut **tx)
                .await?
        };

        let step_row = match step_row {
            Some(row) => row,
            None => return Ok(None),
        };

        // Validate function name matches
        let recorded_name: String = step_row.get("function_name");
        if input.step_name != recorded_name {
            return Err(DuradxError::Internal(format!(
                "unexpected step in workflow {}: step {} expected function '{}' but found '{}'. Is your workflow deterministic?",
                input.workflow_id, input.step_id, input.step_name, recorded_name
            )));
        }

        let output: Option<String> = step_row.get("output");
        let error: Option<String> = step_row.get("error");

        Ok(Some(RecordedResult { output, error }))
    }

    /// Get all operation outputs (steps) for a workflow, ordered by function_id.
    pub async fn get_workflow_steps(
        &self,
        input: &GetWorkflowStepsInput,
    ) -> Result<Vec<StepInfo>> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"SELECT function_id, function_name, output, error, child_workflow_id, started_at_epoch_ms, completed_at_epoch_ms, step_id_text
               FROM {schema}.operation_outputs
               WHERE workflow_uuid = $1
               ORDER BY function_id ASC"#
        );

        let rows = sqlx::query(&query)
            .bind(&input.workflow_id)
            .fetch_all(self.pg())
            .await?;

        let mut steps = Vec::with_capacity(rows.len());
        for row in &rows {
            let output: Option<String> = if input.load_output {
                row.get("output")
            } else {
                None
            };
            let error: Option<String> = row.get("error");
            let child_workflow_id: Option<String> = row.get("child_workflow_id");

            let started_at_epoch_ms: Option<i64> = row.get("started_at_epoch_ms");
            let completed_at_epoch_ms: Option<i64> = row.get("completed_at_epoch_ms");

            let step_id_text: Option<String> = row.get("step_id_text");

            steps.push(StepInfo {
                workflow_uuid: input.workflow_id.clone(),
                function_id: row.get("function_id"),
                function_name: row.get("function_name"),
                output,
                error,
                child_workflow_id,
                started_at_epoch_ms,
                completed_at_epoch_ms,
                step_id_text,
            });
        }

        Ok(steps)
    }
}