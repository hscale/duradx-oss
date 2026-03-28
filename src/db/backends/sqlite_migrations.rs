// SQLite migrations for duradx.
//
// Equivalent to the 13 PostgreSQL migrations, adapted for SQLite:
// - No CREATE SCHEMA (SQLite uses databases, not schemas)
// - INTEGER PRIMARY KEY AUTOINCREMENT instead of BIGSERIAL
// - TEXT for timestamps (stored as ISO 8601 strings)
// - No pg_notify() triggers (replaced by polling loop)
// - Same duradx_migrations version tracking table

use crate::error::{DuradxError, Result};
use sqlx::SqlitePool;
use tracing::info;

// ---------------------------------------------------------------------------
// Migration definitions
// ---------------------------------------------------------------------------

struct Migration {
    version: i32,
    description: &'static str,
    sql: &'static str,
}

const MIGRATIONS: &[Migration] = &[
    Migration {
        version: 1,
        description: "create migrations tracking table",
        sql: "
CREATE TABLE IF NOT EXISTS duradx_migrations (
    version     INTEGER PRIMARY KEY,
    description TEXT    NOT NULL,
    applied_at  TEXT    NOT NULL DEFAULT (datetime('now'))
);
        ",
    },
    Migration {
        version: 2,
        description: "create workflow_status table",
        sql: "
CREATE TABLE IF NOT EXISTS workflow_status (
    workflow_id         TEXT    NOT NULL PRIMARY KEY,
    status              TEXT    NOT NULL DEFAULT 'ENQUEUED',
    name                TEXT    NOT NULL DEFAULT '',
    authenticated_user  TEXT,
    assumed_role        TEXT,
    request             TEXT,
    output              TEXT,
    error               TEXT,
    executor_id         TEXT    NOT NULL DEFAULT '',
    application_version TEXT    NOT NULL DEFAULT '',
    queue_name          TEXT,
    class_name          TEXT,
    config              TEXT,
    max_retries         INTEGER NOT NULL DEFAULT 0,
    attempts            INTEGER NOT NULL DEFAULT 0,
    owner_xid           TEXT,
    timeout             INTEGER,
    deadline_epoch_ms   INTEGER,
    parent_workflow_id  TEXT,
    deduplication_id    TEXT,
    priority            INTEGER NOT NULL DEFAULT 0,
    partition_key       TEXT,
    input               TEXT,
    forked_from         TEXT,
    rate_limit_key      TEXT,
    created_at          INTEGER NOT NULL DEFAULT 0,
    updated_at          INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_workflow_status_status     ON workflow_status (status);
CREATE INDEX IF NOT EXISTS idx_workflow_status_queue_name ON workflow_status (queue_name);
CREATE INDEX IF NOT EXISTS idx_workflow_status_name       ON workflow_status (name);
CREATE INDEX IF NOT EXISTS idx_workflow_status_created_at ON workflow_status (created_at);
CREATE UNIQUE INDEX IF NOT EXISTS idx_workflow_status_dedup ON workflow_status (deduplication_id)
    WHERE deduplication_id IS NOT NULL;
        ",
    },
    Migration {
        version: 3,
        description: "create operation_outputs table",
        sql: "
CREATE TABLE IF NOT EXISTS operation_outputs (
    id                      INTEGER PRIMARY KEY AUTOINCREMENT,
    workflow_id             TEXT    NOT NULL,
    step_id                 INTEGER NOT NULL,
    step_name               TEXT    NOT NULL DEFAULT '',
    output                  TEXT,
    error                   TEXT,
    child_workflow_id       TEXT,
    started_at_epoch_ms     INTEGER NOT NULL DEFAULT 0,
    completed_at_epoch_ms   INTEGER NOT NULL DEFAULT 0,
    created_at              INTEGER NOT NULL DEFAULT 0,
    UNIQUE (workflow_id, step_id)
);

CREATE INDEX IF NOT EXISTS idx_operation_outputs_workflow_id ON operation_outputs (workflow_id);
        ",
    },
    Migration {
        version: 4,
        description: "create notifications table",
        sql: "
CREATE TABLE IF NOT EXISTS notifications (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    destination     TEXT    NOT NULL,
    topic           TEXT    NOT NULL DEFAULT '',
    payload         TEXT    NOT NULL DEFAULT '',
    created_at      INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_notifications_destination ON notifications (destination, topic);
        ",
    },
    Migration {
        version: 5,
        description: "create workflow_events table",
        sql: "
CREATE TABLE IF NOT EXISTS workflow_events (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    workflow_id TEXT    NOT NULL,
    key         TEXT    NOT NULL,
    value       TEXT    NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL DEFAULT 0,
    UNIQUE (workflow_id, key)
);

CREATE INDEX IF NOT EXISTS idx_workflow_events_workflow_id ON workflow_events (workflow_id, key);
        ",
    },
    Migration {
        version: 6,
        description: "create workflow_inputs table",
        sql: "
CREATE TABLE IF NOT EXISTS workflow_inputs (
    workflow_id TEXT    NOT NULL PRIMARY KEY,
    input       TEXT    NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL DEFAULT 0
);
        ",
    },
    Migration {
        version: 7,
        description: "create workflow_queue table",
        sql: "
CREATE TABLE IF NOT EXISTS workflow_queue (
    id              INTEGER PRIMARY KEY AUTOINCREMENT,
    workflow_id     TEXT    NOT NULL UNIQUE,
    queue_name      TEXT    NOT NULL DEFAULT '',
    priority        INTEGER NOT NULL DEFAULT 0,
    partition_key   TEXT,
    rate_limit_key  TEXT,
    enqueued_at     INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_workflow_queue_queue_name ON workflow_queue (queue_name);
CREATE INDEX IF NOT EXISTS idx_workflow_queue_partition  ON workflow_queue (queue_name, partition_key);
        ",
    },
    Migration {
        version: 8,
        description: "create workflow_stream table",
        sql: "
CREATE TABLE IF NOT EXISTS workflow_stream (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    stream_id   TEXT    NOT NULL,
    seq         INTEGER NOT NULL DEFAULT 0,
    value       TEXT    NOT NULL DEFAULT '',
    closed      INTEGER NOT NULL DEFAULT 0,
    created_at  INTEGER NOT NULL DEFAULT 0,
    UNIQUE (stream_id, seq)
);

CREATE INDEX IF NOT EXISTS idx_workflow_stream_stream_id ON workflow_stream (stream_id, seq);
        ",
    },
    Migration {
        version: 9,
        description: "create scheduler_state table",
        sql: "
CREATE TABLE IF NOT EXISTS scheduler_state (
    name        TEXT    NOT NULL PRIMARY KEY,
    cron        TEXT    NOT NULL DEFAULT '',
    workflow    TEXT    NOT NULL DEFAULT '',
    last_run_at INTEGER,
    created_at  INTEGER NOT NULL DEFAULT 0,
    updated_at  INTEGER NOT NULL DEFAULT 0
);
        ",
    },
    Migration {
        version: 10,
        description: "create application_versions table",
        sql: "
CREATE TABLE IF NOT EXISTS application_versions (
    id          INTEGER PRIMARY KEY AUTOINCREMENT,
    version     TEXT    NOT NULL UNIQUE,
    executor_id TEXT    NOT NULL DEFAULT '',
    created_at  INTEGER NOT NULL DEFAULT 0
);
        ",
    },
    Migration {
        version: 11,
        description: "add forked_from to workflow_status (no-op: already in v2)",
        sql: "SELECT 1",
    },
    Migration {
        version: 12,
        description: "add rate_limit columns to workflow_status (no-op: already in v2)",
        sql: "SELECT 1",
    },
    Migration {
        version: 13,
        description: "add input column to workflow_status (no-op: already in v2)",
        sql: "SELECT 1",
    },
    Migration {
        version: 14,
        description: "add paused column to scheduler_state",
        sql: "ALTER TABLE scheduler_state ADD COLUMN paused INTEGER NOT NULL DEFAULT 0",
    },
];

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// Run all pending SQLite migrations.
///
/// Each migration is applied in version order. Already-applied migrations
/// (recorded in `duradx_migrations`) are skipped. Safe to call on every startup.
pub async fn run_migrations(pool: &SqlitePool) -> Result<()> {
    // Always ensure the migrations tracking table exists first.
    sqlx::query(MIGRATIONS[0].sql)
        .execute(pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

    for migration in MIGRATIONS.iter().skip(1) {
        let already_applied: bool = sqlx::query_scalar(
            "SELECT EXISTS(SELECT 1 FROM duradx_migrations WHERE version = ?)",
        )
        .bind(migration.version)
        .fetch_one(pool)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        if already_applied {
            continue;
        }

        // Run in a transaction so partial failures don't leave a half-applied migration.
        let mut tx = pool.begin().await.map_err(|e| DuradxError::Database(e.into()))?;

        // SQLite does not support multiple statements in one query() call, so split on ';'
        // and execute each non-empty statement individually.
        for stmt in migration.sql.split(';') {
            let stmt = stmt.trim();
            if stmt.is_empty() {
                continue;
            }
            sqlx::query(stmt)
                .execute(&mut *tx)
                .await
                .map_err(|e| {
                    DuradxError::Internal(format!(
                        "sqlite migration v{} failed on stmt '{}': {e}",
                        migration.version, &stmt[..stmt.len().min(60)]
                    ))
                })?;
        }

        sqlx::query(
            "INSERT INTO duradx_migrations (version, description) VALUES (?, ?)",
        )
        .bind(migration.version)
        .bind(migration.description)
        .execute(&mut *tx)
        .await
        .map_err(|e| DuradxError::Database(e.into()))?;

        tx.commit().await.map_err(|e| DuradxError::Database(e.into()))?;

        info!(
            version = migration.version,
            description = migration.description,
            "SQLite migration applied"
        );
    }

    info!("SQLite migrations complete");
    Ok(())
}

/// Drop all duradx tables and re-run migrations from scratch.
///
/// Used by `reset()` in the SQLite backend. Destructive — only call in
/// test/dev environments.
pub async fn reset_schema(pool: &SqlitePool) -> Result<()> {
    let tables = [
        "operation_outputs",
        "notifications",
        "workflow_events",
        "workflow_inputs",
        "workflow_queue",
        "workflow_stream",
        "scheduler_state",
        "application_versions",
        "workflow_status",
        "duradx_migrations",
    ];

    for table in &tables {
        sqlx::query(&format!("DROP TABLE IF EXISTS {table}"))
            .execute(pool)
            .await
            .map_err(|e| DuradxError::Database(e.into()))?;
    }

    run_migrations(pool).await
}