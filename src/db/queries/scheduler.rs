use crate::db::SystemDatabase;
use crate::error::{DuradxError, Result};
use serde::{Deserialize, Serialize};

/// Row from the scheduler_state table.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduleStateRow {
    pub name: String,
    pub cron: String,
    pub workflow: String,
    pub last_run_at: Option<i64>,
    pub paused: bool,
    pub created_at: i64,
    pub updated_at: i64,
}

impl SystemDatabase {
    /// List all rows from scheduler_state.
    pub async fn list_schedules(&self) -> Result<Vec<ScheduleStateRow>> {
        let schema = self.schema();
        let sql = format!(
            "SELECT name, cron, workflow, last_run_at, paused, created_at, updated_at FROM {schema}.scheduler_state ORDER BY name"
        );

        let rows = sqlx::query_as::<_, ScheduleStateRowPg>(&sql)
            .fetch_all(self.pool())
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(rows.into_iter().map(|r| r.into()).collect())
    }

    /// Set the paused flag for a schedule.
    pub async fn set_schedule_paused(&self, name: &str, paused: bool) -> Result<()> {
        let schema = self.schema();
        let now_ms = chrono::Utc::now().timestamp_millis();
        let sql = format!(
            "UPDATE {schema}.scheduler_state SET paused = $1, updated_at = $2 WHERE name = $3"
        );

        let result = sqlx::query(&sql)
            .bind(paused)
            .bind(now_ms)
            .bind(name)
            .execute(self.pool())
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

        if result.rows_affected() == 0 {
            return Err(DuradxError::Internal(format!(
                "schedule not found: {name}"
            )));
        }

        Ok(())
    }

    /// Upsert a schedule entry (called on launch to sync registered schedules to DB).
    pub async fn upsert_schedule(
        &self,
        name: &str,
        cron: &str,
        workflow: &str,
    ) -> Result<()> {
        let schema = self.schema();
        let now_ms = chrono::Utc::now().timestamp_millis();

        let sql = if self.is_sqlite() {
            format!(
                "INSERT INTO scheduler_state (name, cron, workflow, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT(name) DO UPDATE SET cron = $2, workflow = $3, updated_at = $5"
            )
        } else {
            format!(
                "INSERT INTO {schema}.scheduler_state (name, cron, workflow, created_at, updated_at)
                 VALUES ($1, $2, $3, $4, $5)
                 ON CONFLICT(name) DO UPDATE SET cron = $2, workflow = $3, updated_at = $5"
            )
        };

        sqlx::query(&sql)
            .bind(name)
            .bind(cron)
            .bind(workflow)
            .bind(now_ms)
            .bind(now_ms)
            .execute(self.pool())
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;

        Ok(())
    }
}

// Internal Postgres row type for sqlx mapping
#[derive(sqlx::FromRow)]
struct ScheduleStateRowPg {
    name: String,
    cron: String,
    workflow: String,
    last_run_at: Option<i64>,
    paused: bool,
    created_at: i64,
    updated_at: i64,
}

impl From<ScheduleStateRowPg> for ScheduleStateRow {
    fn from(r: ScheduleStateRowPg) -> Self {
        Self {
            name: r.name,
            cron: r.cron,
            workflow: r.workflow,
            last_run_at: r.last_run_at,
            paused: r.paused,
            created_at: r.created_at,
            updated_at: r.updated_at,
        }
    }
}
