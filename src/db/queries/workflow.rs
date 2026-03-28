// Workflow status DB query operations.
//
// Ported from Go system_database.go workflow section.
// All methods are on `impl SystemDatabase` using sqlx runtime queries
// with dynamic schema name interpolation.

use crate::db::queries::{bind_query_args, QueryBuilder};
use crate::db::{SystemDatabase, DB_RETRY_INTERVAL, PG_ERROR_UNIQUE_VIOLATION};
use crate::error::{DuradxError, Result};
use crate::workflow::{WorkflowStatus, WorkflowStatusType};
use sqlx::postgres::{PgArguments, PgRow};
use sqlx::{Executor, Postgres, Row, Transaction};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::{error, info};

/// Internal queue name used for resumed/forked workflows.
pub const DURADX_INTERNAL_QUEUE_NAME: &str = "_duradx_internal_queue";

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system clock before epoch")
        .as_millis() as i64
}

// ---------------------------------------------------------------------------
// Input / Output structs
// ---------------------------------------------------------------------------

#[derive(Clone)]
pub struct InsertWorkflowInput {
    pub status: WorkflowStatus,
    pub max_retries: i32,
    pub owner_xid: Option<String>,
    pub increment_attempts: bool,
}

pub struct InsertWorkflowResult {
    pub attempts: i32,
    pub status: String,
    pub name: String,
    pub queue_name: Option<String>,
    pub timeout: Option<Duration>,
    pub workflow_deadline: Option<i64>,
    pub owner_xid: String,
}

pub struct UpdateWorkflowOutcomeInput {
    pub workflow_id: String,
    pub status: String,
    pub output: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ListWorkflowsInput {
    pub workflow_name: Vec<String>,
    pub queue_name: Vec<String>,
    pub exclude_queue_names: Vec<String>,
    pub queues_only: bool,
    pub workflow_id_prefix: Vec<String>,
    pub workflow_ids: Vec<String>,
    pub authenticated_user: Vec<String>,
    pub start_time: Option<i64>,
    pub end_time: Option<i64>,
    pub status: Vec<String>,
    pub application_version: Vec<String>,
    pub executor_ids: Vec<String>,
    pub forked_from: Vec<String>,
    pub parent_workflow_id: Vec<String>,
    pub deduplication_id: Vec<String>,
    pub limit: Option<i64>,
    pub offset: Option<i64>,
    pub sort_desc: bool,
    pub load_input: bool,
    pub load_output: bool,
}

impl Default for ListWorkflowsInput {
    fn default() -> Self {
        Self {
            workflow_name: Vec::new(),
            queue_name: Vec::new(),
            exclude_queue_names: Vec::new(),
            queues_only: false,
            workflow_id_prefix: Vec::new(),
            workflow_ids: Vec::new(),
            authenticated_user: Vec::new(),
            start_time: None,
            end_time: None,
            status: Vec::new(),
            application_version: Vec::new(),
            executor_ids: Vec::new(),
            forked_from: Vec::new(),
            parent_workflow_id: Vec::new(),
            deduplication_id: Vec::new(),
            limit: None,
            offset: None,
            sort_desc: false,
            load_input: false,
            load_output: false,
        }
    }
}

/// Metric data returned by get_metrics().
pub struct MetricData {
    pub metric_name: String,
    pub metric_type: String,
    pub value: f64,
}

#[derive(Debug, Clone)]
pub struct ForkWorkflowInput {
    pub original_workflow_id: String,
    pub forked_workflow_id: Option<String>,
    pub start_step: i32,
    pub application_version: Option<String>,
}

pub struct GarbageCollectInput {
    pub cutoff_epoch_ms: Option<i64>,
    pub rows_threshold: Option<i32>,
}

// ---------------------------------------------------------------------------
// impl SystemDatabase — workflow queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Query workflow and step metrics for a time range.
    ///
    /// Returns workflow_count (grouped by workflow name) and step_count
    /// (grouped by function name) for the given epoch_ms range.
    pub async fn get_metrics(
        &self,
        start_epoch_ms: i64,
        end_epoch_ms: i64,
    ) -> crate::error::Result<Vec<MetricData>> {
        let mut metrics = Vec::new();

        // workflow_count — query workflow_status
        let workflow_sql = format!(
            "SELECT name, COUNT(workflow_uuid)::bigint AS cnt \
             FROM {schema}.workflow_status \
             WHERE created_at >= $1 AND created_at < $2 \
             GROUP BY name",
            schema = &self.schema
        );
        let wf_rows = sqlx::query(&workflow_sql)
            .bind(start_epoch_ms)
            .bind(end_epoch_ms)
            .fetch_all(self.pg())
            .await?;
        for row in wf_rows {
            use sqlx::Row;
            let name: String = row.try_get("name").unwrap_or_default();
            let cnt: i64 = row.try_get("cnt").unwrap_or(0);
            metrics.push(MetricData {
                metric_name: name,
                metric_type: "workflow_count".to_string(),
                value: cnt as f64,
            });
        }

        // step_count — query operation_outputs
        let step_sql = format!(
            "SELECT function_name, COUNT(*)::bigint AS cnt \
             FROM {schema}.operation_outputs \
             WHERE completed_at_epoch_ms >= $1 AND completed_at_epoch_ms < $2 \
             GROUP BY function_name",
            schema = &self.schema
        );
        let step_rows = sqlx::query(&step_sql)
            .bind(start_epoch_ms)
            .bind(end_epoch_ms)
            .fetch_all(self.pg())
            .await?;
        for row in step_rows {
            use sqlx::Row;
            let name: String = row.try_get("function_name").unwrap_or_default();
            let cnt: i64 = row.try_get("cnt").unwrap_or(0);
            metrics.push(MetricData {
                metric_name: name,
                metric_type: "step_count".to_string(),
                value: cnt as f64,
            });
        }

        Ok(metrics)
    }

    /// Insert a workflow status record. Uses INSERT ON CONFLICT to handle re-execution.
    ///
    /// Must be called within a transaction. If max_retries is exceeded, the workflow
    /// is moved to the dead-letter queue and `DuradxError::DeadLetterQueue` is returned.
    pub async fn insert_workflow_status(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: InsertWorkflowInput,
    ) -> Result<InsertWorkflowResult> {
        let schema = self.sanitized_schema();
        let ws = &input.status;

        let attempts: i32 = if ws.status == WorkflowStatusType::ENQUEUED {
            0
        } else {
            1
        };

        let updated_at = if ws.updated_at > 0 {
            ws.updated_at
        } else {
            now_ms()
        };

        let application_version: Option<&str> = ws
            .application_version
            .as_deref()
            .filter(|v| !v.is_empty());

        let deduplication_id: Option<&str> =
            ws.deduplication_id.as_deref().filter(|v| !v.is_empty());

        let queue_partition_key: Option<&str> =
            ws.queue_partition_key.as_deref().filter(|v| !v.is_empty());

        let parent_workflow_id: Option<&str> =
            ws.parent_workflow_id.as_deref().filter(|v| !v.is_empty());

        let authenticated_roles_json =
            serde_json::to_string(&ws.authenticated_roles.as_deref().unwrap_or(""))
                .map_err(|e| DuradxError::Serialization(format!("authenticated_roles: {e}")))?;

        let recovery_increment: i32 = if input.increment_attempts { 1 } else { 0 };

        let query = format!(
            r#"INSERT INTO {schema}.workflow_status (
                workflow_uuid,
                status,
                name,
                queue_name,
                authenticated_user,
                assumed_role,
                authenticated_roles,
                executor_id,
                application_version,
                application_id,
                created_at,
                recovery_attempts,
                updated_at,
                workflow_timeout_ms,
                workflow_deadline_epoch_ms,
                inputs,
                deduplication_id,
                priority,
                queue_partition_key,
                owner_xid,
                parent_workflow_id
            ) VALUES($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14, $15, $16, $17, $18, $19, $20, $21)
            ON CONFLICT (workflow_uuid)
                DO UPDATE SET
                    recovery_attempts = CASE
                        WHEN EXCLUDED.status != $22 THEN workflow_status.recovery_attempts + $24
                        ELSE workflow_status.recovery_attempts
                    END,
                    updated_at = EXCLUDED.updated_at,
                    executor_id = CASE
                        WHEN EXCLUDED.status = $23 THEN workflow_status.executor_id
                        ELSE EXCLUDED.executor_id
                    END
                RETURNING recovery_attempts, status, name, queue_name, workflow_timeout_ms, workflow_deadline_epoch_ms, owner_xid"#
        );

        let row = sqlx::query(&query)
            .bind(&ws.id) // $1
            .bind(&ws.status) // $2
            .bind(&ws.name) // $3
            .bind(&ws.queue_name) // $4
            .bind(&ws.authenticated_user) // $5
            .bind(&ws.assumed_role) // $6
            .bind(&authenticated_roles_json) // $7
            .bind(&ws.executor_id) // $8
            .bind(application_version) // $9
            .bind(&ws.application_id) // $10
            .bind(ws.created_at) // $11
            .bind(attempts) // $12
            .bind(updated_at) // $13
            .bind(ws.workflow_timeout_ms) // $14
            .bind(ws.workflow_deadline_epoch_ms) // $15
            .bind(&ws.inputs) // $16
            .bind(deduplication_id) // $17
            .bind(ws.priority) // $18
            .bind(queue_partition_key) // $19
            .bind(input.owner_xid.as_deref()) // $20
            .bind(parent_workflow_id) // $21
            .bind(WorkflowStatusType::ENQUEUED) // $22
            .bind(WorkflowStatusType::ENQUEUED) // $23
            .bind(recovery_increment) // $24
            .fetch_one(&mut **tx)
            .await
            .map_err(|e| {
                if let sqlx::Error::Database(ref db_err) = e {
                    if db_err.code().as_deref() == Some(PG_ERROR_UNIQUE_VIOLATION) {
                        return DuradxError::QueueDeduplicated {
                            workflow_id: ws.id.clone(),
                            queue_name: ws.queue_name.as_deref().unwrap_or("").to_string(),
                            deduplication_id: ws
                                .deduplication_id
                                .as_deref()
                                .unwrap_or("")
                                .to_string(),
                        };
                    }
                }
                DuradxError::Database(e)
            })?;

        let result_attempts: i64 = row.get("recovery_attempts");
        let result_status: String = row.get("status");
        let result_name: String = row.get("name");
        let result_queue_name: Option<String> = row.get("queue_name");
        let timeout_ms_result: Option<i64> = row.get("workflow_timeout_ms");
        let deadline_ms_result: Option<i64> = row.get("workflow_deadline_epoch_ms");
        let owner_xid_result: Option<String> = row.get("owner_xid");

        // Validate name and queue consistency
        if !ws.name.is_empty() && result_name != ws.name {
            return Err(DuradxError::ConflictingWorkflow {
                workflow_id: ws.id.clone(),
                message: format!(
                    "Workflow already exists with a different name: {}, but the provided name is: {}",
                    result_name, ws.name
                ),
            });
        }
        if let Some(ref input_queue) = ws.queue_name {
            if !input_queue.is_empty() {
                if let Some(ref existing_queue) = result_queue_name {
                    if input_queue != existing_queue {
                        return Err(DuradxError::ConflictingWorkflow {
                            workflow_id: ws.id.clone(),
                            message: format!(
                                "Workflow already exists in a different queue: {}, but the provided queue is: {}",
                                existing_queue, input_queue
                            ),
                        });
                    }
                }
            }
        }

        // Dead letter queue check
        if result_status != WorkflowStatusType::SUCCESS
            && result_status != WorkflowStatusType::ERROR
            && input.max_retries > 0
            && result_attempts > (input.max_retries + 1) as i64
        {
            let dlq_query = format!(
                r#"UPDATE {schema}.workflow_status
                   SET status = $1, deduplication_id = NULL, started_at_epoch_ms = NULL, queue_name = NULL
                   WHERE workflow_uuid = $2 AND status = $3"#
            );
            sqlx::query(&dlq_query)
                .bind(WorkflowStatusType::MAX_RECOVERY_ATTEMPTS_EXCEEDED)
                .bind(&ws.id)
                .bind(WorkflowStatusType::PENDING)
                .execute(&mut **tx)
                .await?;

            // Commit the transaction before returning the error
            // Note: the caller must handle this - we return the error and the caller
            // should not try to use the transaction after this.
            return Err(DuradxError::DeadLetterQueue {
                workflow_id: ws.id.clone(),
                max_retries: input.max_retries,
            });
        }

        let timeout = timeout_ms_result
            .filter(|&ms| ms > 0)
            .map(|ms| Duration::from_millis(ms as u64));

        Ok(InsertWorkflowResult {
            attempts: result_attempts as i32,
            status: result_status,
            name: result_name,
            queue_name: result_queue_name,
            timeout,
            workflow_deadline: deadline_ms_result,
            owner_xid: owner_xid_result.unwrap_or_default(),
        })
    }

    /// Update the status, output, and error of a completed workflow.
    ///
    /// Transitions from CANCELLED to SUCCESS or ERROR are forbidden.
    pub async fn update_workflow_outcome(
        &self,
        input: &UpdateWorkflowOutcomeInput,
    ) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.workflow_status
               SET status = $1, output = $2, error = $3, updated_at = $4, deduplication_id = NULL
               WHERE workflow_uuid = $5 AND NOT (status = $6 AND $1::TEXT IN ($7, $8))"#
        );

        let error_str = input.error.as_deref().unwrap_or("");

        sqlx::query(&query)
            .bind(&input.status)
            .bind(&input.output)
            .bind(error_str)
            .bind(now_ms())
            .bind(&input.workflow_id)
            .bind(WorkflowStatusType::CANCELLED)
            .bind(WorkflowStatusType::SUCCESS)
            .bind(WorkflowStatusType::ERROR)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Update the status, output, and error of a completed workflow within a transaction.
    pub async fn update_workflow_outcome_with_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &UpdateWorkflowOutcomeInput,
    ) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.workflow_status
               SET status = $1, output = $2, error = $3, updated_at = $4, deduplication_id = NULL
               WHERE workflow_uuid = $5 AND NOT (status = $6 AND $1::TEXT IN ($7, $8))"#
        );

        let error_str = input.error.as_deref().unwrap_or("");

        sqlx::query(&query)
            .bind(&input.status)
            .bind(&input.output)
            .bind(error_str)
            .bind(now_ms())
            .bind(&input.workflow_id)
            .bind(WorkflowStatusType::CANCELLED)
            .bind(WorkflowStatusType::SUCCESS)
            .bind(WorkflowStatusType::ERROR)
            .execute(&mut **tx)
            .await?;

        Ok(())
    }

    /// List workflows with dynamic filters, sorting, and pagination.
    ///
    /// Uses the connection pool. For transactional listing, use `list_workflows_tx`.
    pub async fn list_workflows(&self, input: &ListWorkflowsInput) -> Result<Vec<WorkflowStatus>> {
        self.list_workflows_impl(input, self.pg()).await
    }

    /// List workflows within a transaction.
    pub async fn list_workflows_tx(
        &self,
        input: &ListWorkflowsInput,
        tx: &mut Transaction<'_, Postgres>,
    ) -> Result<Vec<WorkflowStatus>> {
        self.list_workflows_impl(input, &mut **tx).await
    }

    async fn list_workflows_impl<'e, E>(&self, input: &ListWorkflowsInput, executor: E) -> Result<Vec<WorkflowStatus>>
    where
        E: Executor<'e, Database = Postgres>,
    {
        let schema = self.sanitized_schema();
        let mut qb = QueryBuilder::new();

        let mut columns = vec![
            "workflow_uuid",
            "status",
            "name",
            "authenticated_user",
            "assumed_role",
            "authenticated_roles",
            "executor_id",
            "created_at",
            "updated_at",
            "application_version",
            "application_id",
            "recovery_attempts",
            "queue_name",
            "workflow_timeout_ms",
            "workflow_deadline_epoch_ms",
            "started_at_epoch_ms",
            "deduplication_id",
            "priority",
            "queue_partition_key",
            "forked_from",
            "parent_workflow_id",
        ];

        if input.load_output {
            columns.push("output");
            columns.push("error");
        }
        if input.load_input {
            columns.push("inputs");
        }

        let cols_str = columns.join(", ");
        let base_query = format!("SELECT {cols_str} FROM {schema}.workflow_status");

        // Build WHERE clauses
        if !input.workflow_name.is_empty() {
            qb.add_where_any_str("name", &input.workflow_name);
        }
        if !input.queue_name.is_empty() {
            qb.add_where_any_str("queue_name", &input.queue_name);
        }
        if !input.exclude_queue_names.is_empty() {
            qb.add_where_not_any_str("queue_name", &input.exclude_queue_names);
        }
        if input.queues_only {
            qb.add_where_is_not_null("queue_name");
        }
        if !input.workflow_id_prefix.is_empty() {
            qb.add_where_like_any("workflow_uuid", &input.workflow_id_prefix, "%");
        }
        if !input.workflow_ids.is_empty() {
            qb.add_where_any_str("workflow_uuid", &input.workflow_ids);
        }
        if !input.authenticated_user.is_empty() {
            qb.add_where_any_str("authenticated_user", &input.authenticated_user);
        }
        if let Some(start) = input.start_time {
            qb.add_where_gte_i64("created_at", start);
        }
        if let Some(end) = input.end_time {
            qb.add_where_lte_i64("created_at", end);
        }
        if !input.status.is_empty() {
            qb.add_where_any_str("status", &input.status);
        }
        if !input.application_version.is_empty() {
            qb.add_where_any_str("application_version", &input.application_version);
        }
        if !input.executor_ids.is_empty() {
            qb.add_where_any_str("executor_id", &input.executor_ids);
        }
        if !input.forked_from.is_empty() {
            qb.add_where_any_str("forked_from", &input.forked_from);
        }
        if !input.parent_workflow_id.is_empty() {
            qb.add_where_any_str("parent_workflow_id", &input.parent_workflow_id);
        }
        if !input.deduplication_id.is_empty() {
            qb.add_where_any_str("deduplication_id", &input.deduplication_id);
        }

        let where_clause = qb.where_clause();
        let mut query = format!("{base_query}{where_clause}");

        // Sorting
        if input.sort_desc {
            query.push_str(" ORDER BY created_at DESC");
        } else {
            query.push_str(" ORDER BY created_at ASC");
        }

        // Limit & offset
        if let Some(limit) = input.limit {
            let param = qb.add_limit(limit);
            query.push_str(&format!(" LIMIT {param}"));
        }
        if let Some(offset) = input.offset {
            let param = qb.add_offset(offset);
            query.push_str(&format!(" OFFSET {param}"));
        }

        // Build PgArguments
        let mut pg_args = PgArguments::default();
        bind_query_args(&qb.args, &mut pg_args);

        let rows: Vec<PgRow> = sqlx::query_with(&query, pg_args)
            .fetch_all(executor)
            .await?;

        let mut workflows = Vec::with_capacity(rows.len());
        for row in &rows {
            let wf = self.scan_workflow_row(row, input.load_output, input.load_input)?;
            workflows.push(wf);
        }

        Ok(workflows)
    }

    /// Scan a single PgRow into a WorkflowStatus.
    fn scan_workflow_row(
        &self,
        row: &PgRow,
        load_output: bool,
        load_input: bool,
    ) -> Result<WorkflowStatus> {
        let output: Option<String> = if load_output {
            row.get("output")
        } else {
            None
        };
        let error: Option<String> = if load_output {
            row.get("error")
        } else {
            None
        };
        let inputs: Option<String> = if load_input {
            row.get("inputs")
        } else {
            None
        };

        Ok(WorkflowStatus {
            id: row.get("workflow_uuid"),
            status: row.get("status"),
            name: row.get("name"),
            authenticated_user: row.get("authenticated_user"),
            assumed_role: row.get("assumed_role"),
            authenticated_roles: row.get("authenticated_roles"),
            request: None,
            output,
            error,
            executor_id: row.get("executor_id"),
            created_at: row.get("created_at"),
            updated_at: row.get("updated_at"),
            application_version: row.get("application_version"),
            application_id: row.get("application_id"),
            class_name: None,
            config_name: None,
            recovery_attempts: row.get::<i64, _>("recovery_attempts"),
            queue_name: row.get("queue_name"),
            workflow_timeout_ms: row.get("workflow_timeout_ms"),
            workflow_deadline_epoch_ms: row.get("workflow_deadline_epoch_ms"),
            inputs,
            started_at_epoch_ms: row.get("started_at_epoch_ms"),
            deduplication_id: row.get("deduplication_id"),
            priority: row.get("priority"),
            queue_partition_key: row.get("queue_partition_key"),
            forked_from: row.get("forked_from"),
            parent_workflow_id: row.get("parent_workflow_id"),
        })
    }

    /// Poll the database until a workflow reaches a terminal state (SUCCESS, ERROR, CANCELLED, or MAX_RECOVERY_ATTEMPTS_EXCEEDED).
    ///
    /// Returns `(output, error_string)`. Returns `DuradxError::AwaitedWorkflowCancelled`
    /// if the workflow was cancelled, or `DuradxError::DeadLetterQueue` if max retries exceeded.
    pub async fn await_workflow_result(
        &self,
        workflow_id: &str,
        poll_interval: Option<Duration>,
    ) -> Result<Option<String>> {
        let schema = self.sanitized_schema();
        let query = format!(
            "SELECT status, output, error, recovery_attempts FROM {schema}.workflow_status WHERE workflow_uuid = $1"
        );
        let interval = poll_interval.unwrap_or(DB_RETRY_INTERVAL);

        loop {
            let result = sqlx::query(&query)
                .bind(workflow_id)
                .fetch_optional(self.pg())
                .await?;

            match result {
                None => {
                    tokio::time::sleep(interval).await;
                    continue;
                }
                Some(row) => {
                    let status: String = row.get("status");
                    let output: Option<String> = row.get("output");
                    let error_str: Option<String> = row.get("error");
                    let attempts: i64 = row.get("recovery_attempts");

                    match status.as_str() {
                        WorkflowStatusType::SUCCESS | WorkflowStatusType::ERROR => {
                            if let Some(ref err) = error_str {
                                if !err.is_empty() {
                                    return Err(DuradxError::WorkflowError {
                                        message: err.clone(),
                                    });
                                }
                            }
                            return Ok(output);
                        }
                        WorkflowStatusType::CANCELLED => {
                            return Err(DuradxError::AwaitedWorkflowCancelled {
                                workflow_id: workflow_id.to_string(),
                            });
                        }
                        WorkflowStatusType::MAX_RECOVERY_ATTEMPTS_EXCEEDED => {
                            return Err(DuradxError::DeadLetterQueue {
                                workflow_id: workflow_id.to_string(),
                                max_retries: (attempts - 2) as i32,
                            });
                        }
                        _ => {
                            tokio::time::sleep(interval).await;
                        }
                    }
                }
            }
        }
    }

    /// Cancel a workflow by setting its status to CANCELLED.
    ///
    /// No-op if the workflow is already in a terminal state (SUCCESS, ERROR, CANCELLED).
    pub async fn cancel_workflow(&self, workflow_id: &str) -> Result<()> {
        let input = ListWorkflowsInput {
            workflow_ids: vec![workflow_id.to_string()],
            load_input: true,
            load_output: true,
            ..Default::default()
        };

        let wfs = self.list_workflows(&input).await?;
        if wfs.is_empty() {
            return Err(DuradxError::NonExistentWorkflow {
                workflow_id: workflow_id.to_string(),
            });
        }

        let wf = &wfs[0];
        match wf.status.as_str() {
            WorkflowStatusType::SUCCESS
            | WorkflowStatusType::ERROR
            | WorkflowStatusType::CANCELLED => {
                return Ok(());
            }
            _ => {}
        }

        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.workflow_status
               SET status = $1, updated_at = $2, started_at_epoch_ms = NULL
               WHERE workflow_uuid = $3"#
        );

        sqlx::query(&query)
            .bind(WorkflowStatusType::CANCELLED)
            .bind(now_ms())
            .bind(workflow_id)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Cancel a workflow within a transaction.
    pub async fn cancel_workflow_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        workflow_id: &str,
    ) -> Result<()> {
        let input = ListWorkflowsInput {
            workflow_ids: vec![workflow_id.to_string()],
            load_input: true,
            load_output: true,
            ..Default::default()
        };

        let wfs = self.list_workflows_tx(&input, tx).await?;
        if wfs.is_empty() {
            return Err(DuradxError::NonExistentWorkflow {
                workflow_id: workflow_id.to_string(),
            });
        }

        let wf = &wfs[0];
        match wf.status.as_str() {
            WorkflowStatusType::SUCCESS
            | WorkflowStatusType::ERROR
            | WorkflowStatusType::CANCELLED => {
                return Ok(());
            }
            _ => {}
        }

        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.workflow_status
               SET status = $1, updated_at = $2, started_at_epoch_ms = NULL
               WHERE workflow_uuid = $3"#
        );

        sqlx::query(&query)
            .bind(WorkflowStatusType::CANCELLED)
            .bind(now_ms())
            .bind(workflow_id)
            .execute(&mut **tx)
            .await?;

        Ok(())
    }

    /// Cancel all workflows in PENDING or ENQUEUED state created before the cutoff time.
    pub async fn cancel_all_before(&self, cutoff_epoch_ms: i64) -> Result<()> {
        let input = ListWorkflowsInput {
            end_time: Some(cutoff_epoch_ms),
            status: vec![
                WorkflowStatusType::PENDING.to_string(),
                WorkflowStatusType::ENQUEUED.to_string(),
            ],
            ..Default::default()
        };

        let workflows = self.list_workflows(&input).await?;

        for wf in &workflows {
            if let Err(e) = self.cancel_workflow(&wf.id).await {
                error!(workflow_id = %wf.id, error = %e, "Failed to cancel workflow during cancel_all_before");
            }
        }

        Ok(())
    }

    /// Resume a workflow by setting its status to ENQUEUED on the internal queue.
    ///
    /// No-op if the workflow is already in SUCCESS or ERROR state.
    pub async fn resume_workflow(&self, workflow_id: &str) -> Result<()> {
        let input = ListWorkflowsInput {
            workflow_ids: vec![workflow_id.to_string()],
            load_input: true,
            load_output: true,
            ..Default::default()
        };

        let wfs = self.list_workflows(&input).await?;
        if wfs.is_empty() {
            return Err(DuradxError::NonExistentWorkflow {
                workflow_id: workflow_id.to_string(),
            });
        }

        let wf = &wfs[0];
        if wf.status == WorkflowStatusType::SUCCESS || wf.status == WorkflowStatusType::ERROR {
            return Ok(());
        }

        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.workflow_status
               SET status = $1, queue_name = $2, recovery_attempts = $3,
                   workflow_deadline_epoch_ms = NULL, deduplication_id = NULL,
                   started_at_epoch_ms = NULL, updated_at = $4
               WHERE workflow_uuid = $5"#
        );

        sqlx::query(&query)
            .bind(WorkflowStatusType::ENQUEUED)
            .bind(DURADX_INTERNAL_QUEUE_NAME)
            .bind(0i32)
            .bind(now_ms())
            .bind(workflow_id)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Resume a workflow within a transaction.
    pub async fn resume_workflow_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        workflow_id: &str,
    ) -> Result<()> {
        let input = ListWorkflowsInput {
            workflow_ids: vec![workflow_id.to_string()],
            load_input: true,
            load_output: true,
            ..Default::default()
        };

        let wfs = self.list_workflows_tx(&input, tx).await?;
        if wfs.is_empty() {
            return Err(DuradxError::NonExistentWorkflow {
                workflow_id: workflow_id.to_string(),
            });
        }

        let wf = &wfs[0];
        if wf.status == WorkflowStatusType::SUCCESS || wf.status == WorkflowStatusType::ERROR {
            return Ok(());
        }

        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.workflow_status
               SET status = $1, queue_name = $2, recovery_attempts = $3,
                   workflow_deadline_epoch_ms = NULL, deduplication_id = NULL,
                   started_at_epoch_ms = NULL, updated_at = $4
               WHERE workflow_uuid = $5"#
        );

        sqlx::query(&query)
            .bind(WorkflowStatusType::ENQUEUED)
            .bind(DURADX_INTERNAL_QUEUE_NAME)
            .bind(0i32)
            .bind(now_ms())
            .bind(workflow_id)
            .execute(&mut **tx)
            .await?;

        Ok(())
    }

    /// Fork a workflow: create a copy with a new ID, optionally copying operation outputs
    /// and events from steps before `start_step`.
    ///
    /// Returns the forked workflow's ID.
    pub async fn fork_workflow(&self, input: &ForkWorkflowInput) -> Result<String> {
        let forked_id = input
            .forked_workflow_id
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

        if input.start_step < 0 {
            return Err(DuradxError::Internal(format!(
                "start_step must be >= 0, got {}",
                input.start_step
            )));
        }

        let list_input = ListWorkflowsInput {
            workflow_ids: vec![input.original_workflow_id.clone()],
            load_input: true,
            ..Default::default()
        };

        let wfs = self.list_workflows(&list_input).await?;
        if wfs.is_empty() {
            return Err(DuradxError::NonExistentWorkflow {
                workflow_id: input.original_workflow_id.clone(),
            });
        }

        let original = &wfs[0];
        let app_version = input
            .application_version
            .as_deref()
            .filter(|v| !v.is_empty())
            .or(original.application_version.as_deref());

        let authenticated_roles_json = serde_json::to_string(
            &original.authenticated_roles.as_deref().unwrap_or(""),
        )
        .map_err(|e| DuradxError::Serialization(format!("authenticated_roles: {e}")))?;

        let schema = self.sanitized_schema();
        let now = now_ms();

        let insert_query = format!(
            r#"INSERT INTO {schema}.workflow_status (
                workflow_uuid, status, name, authenticated_user, assumed_role,
                authenticated_roles, application_version, application_id, queue_name,
                inputs, created_at, updated_at, recovery_attempts, forked_from
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)"#
        );

        sqlx::query(&insert_query)
            .bind(&forked_id)
            .bind(WorkflowStatusType::ENQUEUED)
            .bind(&original.name)
            .bind(&original.authenticated_user)
            .bind(&original.assumed_role)
            .bind(&authenticated_roles_json)
            .bind(app_version)
            .bind(&original.application_id)
            .bind(DURADX_INTERNAL_QUEUE_NAME)
            .bind(&original.inputs)
            .bind(now)
            .bind(now)
            .bind(0i32)
            .bind(&input.original_workflow_id)
            .execute(self.pg())
            .await?;

        if input.start_step > 0 {
            self.copy_fork_data(&schema, &forked_id, &input.original_workflow_id, input.start_step)
                .await?;
        }

        Ok(forked_id)
    }

    /// Fork a workflow within a transaction.
    pub async fn fork_workflow_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        input: &ForkWorkflowInput,
    ) -> Result<String> {
        let forked_id = input
            .forked_workflow_id
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

        if input.start_step < 0 {
            return Err(DuradxError::Internal(format!(
                "start_step must be >= 0, got {}",
                input.start_step
            )));
        }

        let list_input = ListWorkflowsInput {
            workflow_ids: vec![input.original_workflow_id.clone()],
            load_input: true,
            ..Default::default()
        };

        let wfs = self.list_workflows_tx(&list_input, tx).await?;
        if wfs.is_empty() {
            return Err(DuradxError::NonExistentWorkflow {
                workflow_id: input.original_workflow_id.clone(),
            });
        }

        let original = &wfs[0];
        let app_version = input
            .application_version
            .as_deref()
            .filter(|v| !v.is_empty())
            .or(original.application_version.as_deref());

        let authenticated_roles_json = serde_json::to_string(
            &original.authenticated_roles.as_deref().unwrap_or(""),
        )
        .map_err(|e| DuradxError::Serialization(format!("authenticated_roles: {e}")))?;

        let schema = self.sanitized_schema();
        let now = now_ms();

        let insert_query = format!(
            r#"INSERT INTO {schema}.workflow_status (
                workflow_uuid, status, name, authenticated_user, assumed_role,
                authenticated_roles, application_version, application_id, queue_name,
                inputs, created_at, updated_at, recovery_attempts, forked_from
            ) VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, $14)"#
        );

        sqlx::query(&insert_query)
            .bind(&forked_id)
            .bind(WorkflowStatusType::ENQUEUED)
            .bind(&original.name)
            .bind(&original.authenticated_user)
            .bind(&original.assumed_role)
            .bind(&authenticated_roles_json)
            .bind(app_version)
            .bind(&original.application_id)
            .bind(DURADX_INTERNAL_QUEUE_NAME)
            .bind(&original.inputs)
            .bind(now)
            .bind(now)
            .bind(0i32)
            .bind(&input.original_workflow_id)
            .execute(&mut **tx)
            .await?;

        if input.start_step > 0 {
            self.copy_fork_data_tx(tx, &schema, &forked_id, &input.original_workflow_id, input.start_step)
                .await?;
        }

        Ok(forked_id)
    }

    /// Copy operation outputs, events, and streams for forked workflow steps.
    async fn copy_fork_data(
        &self,
        schema: &str,
        forked_id: &str,
        original_id: &str,
        start_step: i32,
    ) -> Result<()> {
        // Copy operation outputs
        let q = format!(
            r#"INSERT INTO {schema}.operation_outputs
               (workflow_uuid, function_id, output, error, function_name, child_workflow_id, started_at_epoch_ms, completed_at_epoch_ms)
               SELECT $1, function_id, output, error, function_name, child_workflow_id, started_at_epoch_ms, completed_at_epoch_ms
               FROM {schema}.operation_outputs
               WHERE workflow_uuid = $2 AND function_id < $3"#
        );
        sqlx::query(&q)
            .bind(forked_id)
            .bind(original_id)
            .bind(start_step)
            .execute(self.pg())
            .await?;

        // Copy workflow events history
        let q = format!(
            r#"INSERT INTO {schema}.workflow_events_history
               (workflow_uuid, function_id, key, value)
               SELECT $1, function_id, key, value
               FROM {schema}.workflow_events_history
               WHERE workflow_uuid = $2 AND function_id < $3"#
        );
        sqlx::query(&q)
            .bind(forked_id)
            .bind(original_id)
            .bind(start_step)
            .execute(self.pg())
            .await?;

        // Copy latest events (highest function_id per key)
        let q = format!(
            r#"INSERT INTO {schema}.workflow_events (workflow_uuid, key, value)
               SELECT $1, key, value
               FROM (
                   SELECT DISTINCT ON (key) key, value
                   FROM {schema}.workflow_events_history
                   WHERE workflow_uuid = $2 AND function_id < $3
                   ORDER BY key, function_id DESC
               ) AS latest_events"#
        );
        sqlx::query(&q)
            .bind(forked_id)
            .bind(original_id)
            .bind(start_step)
            .execute(self.pg())
            .await?;

        // Copy streams
        let q = format!(
            r#"INSERT INTO {schema}.streams
               (workflow_uuid, key, value, "offset", function_id)
               SELECT $1, key, value, "offset", function_id
               FROM {schema}.streams
               WHERE workflow_uuid = $2 AND function_id < $3"#
        );
        sqlx::query(&q)
            .bind(forked_id)
            .bind(original_id)
            .bind(start_step)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Copy operation outputs, events, and streams within a transaction.
    async fn copy_fork_data_tx(
        &self,
        tx: &mut Transaction<'_, Postgres>,
        schema: &str,
        forked_id: &str,
        original_id: &str,
        start_step: i32,
    ) -> Result<()> {
        let q = format!(
            r#"INSERT INTO {schema}.operation_outputs
               (workflow_uuid, function_id, output, error, function_name, child_workflow_id, started_at_epoch_ms, completed_at_epoch_ms)
               SELECT $1, function_id, output, error, function_name, child_workflow_id, started_at_epoch_ms, completed_at_epoch_ms
               FROM {schema}.operation_outputs
               WHERE workflow_uuid = $2 AND function_id < $3"#
        );
        sqlx::query(&q)
            .bind(forked_id)
            .bind(original_id)
            .bind(start_step)
            .execute(&mut **tx)
            .await?;

        let q = format!(
            r#"INSERT INTO {schema}.workflow_events_history
               (workflow_uuid, function_id, key, value)
               SELECT $1, function_id, key, value
               FROM {schema}.workflow_events_history
               WHERE workflow_uuid = $2 AND function_id < $3"#
        );
        sqlx::query(&q)
            .bind(forked_id)
            .bind(original_id)
            .bind(start_step)
            .execute(&mut **tx)
            .await?;

        let q = format!(
            r#"INSERT INTO {schema}.workflow_events (workflow_uuid, key, value)
               SELECT $1, key, value
               FROM (
                   SELECT DISTINCT ON (key) key, value
                   FROM {schema}.workflow_events_history
                   WHERE workflow_uuid = $2 AND function_id < $3
                   ORDER BY key, function_id DESC
               ) AS latest_events"#
        );
        sqlx::query(&q)
            .bind(forked_id)
            .bind(original_id)
            .bind(start_step)
            .execute(&mut **tx)
            .await?;

        let q = format!(
            r#"INSERT INTO {schema}.streams
               (workflow_uuid, key, value, "offset", function_id)
               SELECT $1, key, value, "offset", function_id
               FROM {schema}.streams
               WHERE workflow_uuid = $2 AND function_id < $3"#
        );
        sqlx::query(&q)
            .bind(forked_id)
            .bind(original_id)
            .bind(start_step)
            .execute(&mut **tx)
            .await?;

        Ok(())
    }

    /// Garbage collect old completed workflows.
    ///
    /// Deletes workflow_status rows with `created_at < cutoff` that are NOT in PENDING or ENQUEUED status.
    /// If `rows_threshold` is set, keeps at least that many rows (adjusts cutoff accordingly).
    pub async fn garbage_collect_workflows(&self, input: &GarbageCollectInput) -> Result<u64> {
        if let Some(threshold) = input.rows_threshold {
            if threshold <= 0 {
                return Err(DuradxError::Internal(format!(
                    "rows_threshold must be greater than 0, got {threshold}"
                )));
            }
        }

        let schema = self.sanitized_schema();
        let mut cutoff = input.cutoff_epoch_ms;

        // If rows_threshold is provided, find the Nth newest workflow's timestamp
        if let Some(threshold) = input.rows_threshold {
            let query = format!(
                "SELECT created_at FROM {schema}.workflow_status ORDER BY created_at DESC LIMIT 1 OFFSET $1"
            );
            let row = sqlx::query(&query)
                .bind(threshold - 1)
                .fetch_optional(self.pg())
                .await?;

            if let Some(row) = row {
                let rows_based_cutoff: i64 = row.get("created_at");
                if rows_based_cutoff > 0 {
                    match cutoff {
                        None => cutoff = Some(rows_based_cutoff),
                        Some(c) if rows_based_cutoff > c => cutoff = Some(rows_based_cutoff),
                        _ => {}
                    }
                }
            }
        }

        let cutoff = match cutoff {
            Some(c) => c,
            None => return Ok(0),
        };

        let query = format!(
            r#"DELETE FROM {schema}.workflow_status
               WHERE created_at < $1
                 AND status NOT IN ($2, $3)"#
        );

        let result = sqlx::query(&query)
            .bind(cutoff)
            .bind(WorkflowStatusType::PENDING)
            .bind(WorkflowStatusType::ENQUEUED)
            .execute(self.pg())
            .await?;

        let deleted = result.rows_affected();
        info!(cutoff_timestamp = cutoff, deleted_count = deleted, "Garbage collected workflows");

        Ok(deleted)
    }
}