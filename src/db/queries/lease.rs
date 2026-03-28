// Step lease DB query operations.
//
// Manages distributed step leases for the worker system (Spec 08).
// Workers acquire leases before executing steps; expired leases
// allow other workers to pick up abandoned work.

use crate::db::SystemDatabase;
use crate::error::Result;

// ---------------------------------------------------------------------------
// Input structs
// ---------------------------------------------------------------------------

pub struct AcquireLeaseInput {
    pub workflow_uuid: String,
    pub step_id: String,
    pub worker_id: String,
    pub expires_at: i64,
}

// ---------------------------------------------------------------------------
// impl SystemDatabase — step lease queries
// ---------------------------------------------------------------------------

impl SystemDatabase {
    /// Attempt to acquire a lease for a workflow step.
    ///
    /// Returns `true` if the lease was acquired, `false` if a conflicting
    /// active lease already exists (unique violation on primary key).
    pub async fn acquire_lease(&self, input: &AcquireLeaseInput) -> Result<bool> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"INSERT INTO {schema}.step_leases
                (workflow_uuid, step_id, worker_id, expires_at)
                VALUES ($1, $2, $3, $4)
                ON CONFLICT (workflow_uuid, step_id) DO NOTHING"#
        );

        let result = sqlx::query(&query)
            .bind(&input.workflow_uuid)
            .bind(&input.step_id)
            .bind(&input.worker_id)
            .bind(input.expires_at)
            .execute(self.pg())
            .await?;

        Ok(result.rows_affected() > 0)
    }

    /// Renew an existing lease by extending its expiration time.
    pub async fn renew_lease(
        &self,
        workflow_uuid: &str,
        step_id: &str,
        worker_id: &str,
    ) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.step_leases
                SET expires_at = expires_at + (expires_at - leased_at),
                    renewed_at = (EXTRACT(epoch FROM now())::numeric * 1000)::bigint
                WHERE workflow_uuid = $1 AND step_id = $2 AND worker_id = $3 AND status = 'active'"#
        );

        sqlx::query(&query)
            .bind(workflow_uuid)
            .bind(step_id)
            .bind(worker_id)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Release a lease by marking it as completed.
    pub async fn release_lease(
        &self,
        workflow_uuid: &str,
        step_id: &str,
    ) -> Result<()> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.step_leases
                SET status = 'completed'
                WHERE workflow_uuid = $1 AND step_id = $2"#
        );

        sqlx::query(&query)
            .bind(workflow_uuid)
            .bind(step_id)
            .execute(self.pg())
            .await?;

        Ok(())
    }

    /// Expire all active leases whose expiration time has passed.
    ///
    /// Returns the number of leases that were expired.
    pub async fn expire_leases(&self) -> Result<usize> {
        let schema = self.sanitized_schema();
        let query = format!(
            r#"UPDATE {schema}.step_leases
                SET status = 'expired'
                WHERE expires_at < (EXTRACT(epoch FROM now())::numeric * 1000)::bigint
                  AND status = 'active'"#
        );

        let result = sqlx::query(&query)
            .execute(self.pg())
            .await?;

        Ok(result.rows_affected() as usize)
    }
}
