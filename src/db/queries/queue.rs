// Queue DB query operations.
//
// Ported from Go system_database.go queue section.
// These are the pure DB-level operations for workflow queues.
// Queues support concurrency limits (worker + global), rate limiting,
// priority ordering, partition keys, and locking strategies.

use crate::db::SystemDatabase;
use crate::error::Result;
use crate::workflow::WorkflowStatusType;
use sqlx::Row;
use tracing::{debug, warn};

// ---------------------------------------------------------------------------
// Input / Output structs
// ---------------------------------------------------------------------------

pub struct DequeuedWorkflow {
    pub id: String,
    pub name: String,
    pub input: Option<String>,
}

/// Rate limiter configuration for a queue.
pub struct RateLimiter {
    pub limit: i32,
    pub period_ms: i64,
}

/// Queue configuration passed to dequeue.
pub struct QueueConfig {
    pub name: String,
    pub worker_concurrency: Option<i32>,
    pub global_concurrency: Option<i32>,
    pub priority_enabled: bool,
    pub rate_limit: Option<RateLimiter>,
    pub max_tasks_per_iteration: i32,
    pub partition_queue: bool,
}

pub struct DequeueWorkflowsInput {
    pub queue: QueueConfig,
    pub executor_id: String,
    pub application_version: String,
    pub queue_partition_key: Option<String>,
}

// ---------------------------------------------------------------------------
// impl SystemDatabase — queue queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Dequeue workflows from a queue, respecting concurrency limits, rate
    /// limits, priority ordering, and partition keys.
    ///
    /// Uses REPEATABLE READ isolation. Selects enqueued workflows, updates
    /// them to PENDING status, and returns their details.
    pub async fn dequeue_workflows(
        &self,
        input: &DequeueWorkflowsInput,
    ) -> Result<Vec<DequeuedWorkflow>> {
        let schema = self.sanitized_schema();
        let mut tx = self.pg().begin().await?;

        // Set transaction isolation level to repeatable read
        sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
            .execute(&mut *tx)
            .await?;

        // --- Rate limiter check ---
        let mut num_recent_queries: i64 = 0;
        if let Some(ref rate_limit) = input.queue.rate_limit {
            let cutoff_ms = chrono::Utc::now().timestamp_millis() - rate_limit.period_ms;

            let has_partition = input.queue_partition_key.is_some();
            let limiter_query = if has_partition {
                format!(
                    r#"SELECT COUNT(*)
                       FROM {schema}.workflow_status
                       WHERE queue_name = $1
                         AND status != $2
                         AND started_at_epoch_ms > $3
                         AND queue_partition_key = $4"#
                )
            } else {
                format!(
                    r#"SELECT COUNT(*)
                       FROM {schema}.workflow_status
                       WHERE queue_name = $1
                         AND status != $2
                         AND started_at_epoch_ms > $3"#
                )
            };

            let row = if has_partition {
                sqlx::query(&limiter_query)
                    .bind(&input.queue.name)
                    .bind(WorkflowStatusType::ENQUEUED)
                    .bind(cutoff_ms)
                    .bind(input.queue_partition_key.as_deref().unwrap())
                    .fetch_one(&mut *tx)
                    .await?
            } else {
                sqlx::query(&limiter_query)
                    .bind(&input.queue.name)
                    .bind(WorkflowStatusType::ENQUEUED)
                    .bind(cutoff_ms)
                    .fetch_one(&mut *tx)
                    .await?
            };

            num_recent_queries = row.get::<i64, _>(0);

            if num_recent_queries >= rate_limit.limit as i64 {
                return Ok(Vec::new());
            }
        }

        // --- Calculate max_tasks based on concurrency limits ---
        let mut max_tasks = input.queue.max_tasks_per_iteration;

        if input.queue.worker_concurrency.is_some() || input.queue.global_concurrency.is_some() {
            let has_partition = input.queue_partition_key.is_some();
            let pending_query = if has_partition {
                format!(
                    r#"SELECT executor_id, COUNT(*) as task_count
                       FROM {schema}.workflow_status
                       WHERE queue_name = $1 AND status = $2
                         AND queue_partition_key = $3
                       GROUP BY executor_id"#
                )
            } else {
                format!(
                    r#"SELECT executor_id, COUNT(*) as task_count
                       FROM {schema}.workflow_status
                       WHERE queue_name = $1 AND status = $2
                       GROUP BY executor_id"#
                )
            };

            let rows = if has_partition {
                sqlx::query(&pending_query)
                    .bind(&input.queue.name)
                    .bind(WorkflowStatusType::PENDING)
                    .bind(input.queue_partition_key.as_deref().unwrap())
                    .fetch_all(&mut *tx)
                    .await?
            } else {
                sqlx::query(&pending_query)
                    .bind(&input.queue.name)
                    .bind(WorkflowStatusType::PENDING)
                    .fetch_all(&mut *tx)
                    .await?
            };

            let mut pending_by_executor: std::collections::HashMap<String, i32> =
                std::collections::HashMap::new();
            for row in &rows {
                let eid: String = row.get("executor_id");
                let count: i64 = row.get("task_count");
                pending_by_executor.insert(eid, count as i32);
            }

            let local_pending = *pending_by_executor
                .get(&input.executor_id)
                .unwrap_or(&0);

            // Worker concurrency limit
            if let Some(worker_concurrency) = input.queue.worker_concurrency {
                if local_pending > worker_concurrency {
                    warn!(
                        local_pending = local_pending,
                        queue_name = %input.queue.name,
                        concurrency_limit = worker_concurrency,
                        "local pending workflows exceeds worker concurrency limit"
                    );
                }
                let available = (worker_concurrency - local_pending).max(0);
                max_tasks = available;
            }

            // Global concurrency limit
            if let Some(global_concurrency) = input.queue.global_concurrency {
                let global_pending: i32 = pending_by_executor.values().sum();
                if global_pending > global_concurrency {
                    warn!(
                        total_pending = global_pending,
                        queue_name = %input.queue.name,
                        concurrency_limit = global_concurrency,
                        "total pending workflows exceeds global concurrency limit"
                    );
                }
                let available = (global_concurrency - global_pending).max(0);
                if available < max_tasks {
                    max_tasks = available;
                }
            }
        }

        if max_tasks <= 0 {
            return Ok(Vec::new());
        }

        // --- Select enqueued workflows ---
        let has_partition = input.queue_partition_key.is_some();
        let partition_clause = if has_partition {
            " AND queue_partition_key = $4"
        } else {
            ""
        };

        let order_clause = if input.queue.priority_enabled {
            "ORDER BY priority ASC, created_at ASC"
        } else {
            "ORDER BY created_at ASC"
        };

        // Use SKIP LOCKED when no global concurrency to avoid blocking;
        // use NOWAIT to ensure consistent view across processes otherwise.
        let lock_clause = if input.queue.global_concurrency.is_none() {
            "FOR UPDATE SKIP LOCKED"
        } else {
            "FOR UPDATE NOWAIT"
        };

        let select_query = format!(
            r#"SELECT workflow_uuid
               FROM {schema}.workflow_status
               WHERE queue_name = $1
                 AND status = $2
                 AND (application_version = $3 OR application_version IS NULL)
                 {partition_clause}
               {order_clause}
               {lock_clause}
               LIMIT {max_tasks}"#
        );

        let dequeued_ids: Vec<String> = if has_partition {
            let rows = sqlx::query(&select_query)
                .bind(&input.queue.name)
                .bind(WorkflowStatusType::ENQUEUED)
                .bind(&input.application_version)
                .bind(input.queue_partition_key.as_deref().unwrap())
                .fetch_all(&mut *tx)
                .await?;
            rows.iter().map(|r| r.get("workflow_uuid")).collect()
        } else {
            let rows = sqlx::query(&select_query)
                .bind(&input.queue.name)
                .bind(WorkflowStatusType::ENQUEUED)
                .bind(&input.application_version)
                .fetch_all(&mut *tx)
                .await?;
            rows.iter().map(|r| r.get("workflow_uuid")).collect()
        };

        if !dequeued_ids.is_empty() {
            debug!(
                queue_name = %input.queue.name,
                num_tasks = dequeued_ids.len(),
                "attempting to dequeue task(s)"
            );
        }

        // --- Update each workflow to PENDING and collect details ---
        let update_query = format!(
            r#"UPDATE {schema}.workflow_status
               SET status = $1,
                   application_version = $2,
                   executor_id = $3,
                   started_at_epoch_ms = $4,
                   workflow_deadline_epoch_ms = CASE
                       WHEN workflow_timeout_ms IS NOT NULL AND workflow_deadline_epoch_ms IS NULL
                       THEN (EXTRACT(epoch FROM NOW()) * 1000)::BIGINT + workflow_timeout_ms
                       ELSE workflow_deadline_epoch_ms
                   END
               WHERE workflow_uuid = $5
               RETURNING name, inputs"#
        );

        let now_ms = chrono::Utc::now().timestamp_millis();
        let mut result = Vec::with_capacity(dequeued_ids.len());

        for id in &dequeued_ids {
            // Respect rate limit while iterating
            if let Some(ref rate_limit) = input.queue.rate_limit {
                if (result.len() as i64) + num_recent_queries >= rate_limit.limit as i64 {
                    break;
                }
            }

            let row = sqlx::query(&update_query)
                .bind(WorkflowStatusType::PENDING)
                .bind(&input.application_version)
                .bind(&input.executor_id)
                .bind(now_ms)
                .bind(id)
                .fetch_one(&mut *tx)
                .await?;

            result.push(DequeuedWorkflow {
                id: id.clone(),
                name: row.get("name"),
                input: row.get("inputs"),
            });
        }

        // Commit only if workflows were dequeued (avoids WAL bloat)
        if !result.is_empty() {
            tx.commit().await?;
        }

        Ok(result)
    }

    /// Clear a workflow's queue assignment by resetting it to ENQUEUED status.
    ///
    /// Returns `true` if the workflow was successfully reset, `false` if it
    /// was no longer in PENDING state or not in a queue.
    pub async fn clear_queue_assignment(
        &self,
        workflow_id: &str,
    ) -> Result<bool> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.workflow_status
               SET status = $1, started_at_epoch_ms = NULL
               WHERE workflow_uuid = $2
                 AND queue_name IS NOT NULL
                 AND status = $3"#
        );

        let result = sqlx::query(&query)
            .bind(WorkflowStatusType::ENQUEUED)
            .bind(workflow_id)
            .bind(WorkflowStatusType::PENDING)
            .execute(self.pg())
            .await?;

        Ok(result.rows_affected() > 0)
    }

    // -----------------------------------------------------------------------
    // Queue depth tracking (backpressure)
    // -----------------------------------------------------------------------

    /// Get the current depth of a queue from the `queue_depth` table.
    /// Returns 0 if no row exists for the given queue.
    pub async fn get_queue_depth(&self, queue_name: &str) -> Result<i64> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"SELECT current_depth FROM {schema}.queue_depth WHERE queue_name = $1"#
        );
        let row = sqlx::query(&query)
            .bind(queue_name)
            .fetch_optional(self.pg())
            .await?;
        Ok(row.map(|r| r.get::<i32, _>("current_depth") as i64).unwrap_or(0))
    }

    /// Increment the queue depth counter by 1, inserting a new row if none exists.
    pub async fn increment_queue_depth(&self, queue_name: &str) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"INSERT INTO {schema}.queue_depth (queue_name, current_depth, updated_at)
               VALUES ($1, 1, $2)
               ON CONFLICT (queue_name) DO UPDATE
               SET current_depth = {schema}.queue_depth.current_depth + 1,
                   updated_at = $2"#
        );
        let now_ms = chrono::Utc::now().timestamp_millis();
        sqlx::query(&query)
            .bind(queue_name)
            .bind(now_ms)
            .execute(self.pg())
            .await?;
        Ok(())
    }

    /// Decrement the queue depth counter by 1. The depth will not go below 0.
    pub async fn decrement_queue_depth(&self, queue_name: &str) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.queue_depth
               SET current_depth = GREATEST(current_depth - 1, 0),
                   updated_at = $2
               WHERE queue_name = $1"#
        );
        let now_ms = chrono::Utc::now().timestamp_millis();
        sqlx::query(&query)
            .bind(queue_name)
            .bind(now_ms)
            .execute(self.pg())
            .await?;
        Ok(())
    }

    /// Get all unique partition keys for enqueued workflows in a queue.
    pub async fn get_queue_partitions(
        &self,
        queue_name: &str,
    ) -> Result<Vec<String>> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"SELECT DISTINCT queue_partition_key
               FROM {schema}.workflow_status
               WHERE queue_name = $1
                 AND status = $2
                 AND queue_partition_key IS NOT NULL"#
        );

        let rows = sqlx::query(&query)
            .bind(queue_name)
            .bind(WorkflowStatusType::ENQUEUED)
            .fetch_all(self.pg())
            .await?;

        let partitions: Vec<String> = rows
            .iter()
            .map(|r| r.get("queue_partition_key"))
            .collect();

        Ok(partitions)
    }
}