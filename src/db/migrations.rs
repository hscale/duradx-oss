use crate::db::pool::sanitize_identifier;
use crate::error::{DuradxError, Result};
use sqlx::PgPool;
use tracing::{debug, info};

const DURADX_MIGRATION_TABLE: &str = "duradx_migrations";

/// The highest migration version embedded in this build.
pub const CURRENT_MIGRATION_VERSION: i64 = 14;

struct MigrationFile {
    version: i64,
    sql: &'static str,
}

// Embed all migration SQL files at compile time.
const MIGRATION_1_SQL: &str = include_str!("migrations/1_initial_duradx_schema.sql");
const MIGRATION_1_LISTEN_NOTIFY_SQL: &str =
    include_str!("migrations/1_initial_duradx_schema_listen_notify.sql");
const MIGRATION_2_SQL: &str = include_str!("migrations/2_add_queue_partition_key.sql");
const MIGRATION_3_SQL: &str = include_str!("migrations/3_add_workflow_status_index.sql");
const MIGRATION_4_SQL: &str = include_str!("migrations/4_add_forked_from.sql");
const MIGRATION_5_SQL: &str = include_str!("migrations/5_add_step_timestamps.sql");
const MIGRATION_6_SQL: &str = include_str!("migrations/6_add_workflow_events_history.sql");
const MIGRATION_7_SQL: &str = include_str!("migrations/7_add_owner_xid.sql");
const MIGRATION_8_SQL: &str = include_str!("migrations/8_add_parent_workflow_id.sql");
const MIGRATION_9_SQL: &str = include_str!("migrations/9_add_workflow_schedules.sql");
const MIGRATION_10_SQL: &str = include_str!("migrations/10_add_notifications_pkey.sql");
const MIGRATION_11_SQL: &str = include_str!("migrations/11_add_serialization_columns.sql");
const MIGRATION_12_SQL: &str = include_str!("migrations/12_add_notifications_consumed.sql");
const MIGRATION_13_SQL: &str = include_str!("migrations/13_add_application_versions.sql");
const MIGRATION_14_SQL: &str = include_str!("migrations/14_v2_schema.sql");
const MIGRATION_15_SQL: &str = include_str!("migrations/15_scheduler_paused.sql");

/// Replace every `%s` placeholder in the template with the sanitized schema name.
fn process_migration_sql(template: &str, sanitized_schema: &str) -> String {
    template.replace("%s", sanitized_schema)
}

/// Run all pending migrations inside a single transaction.
///
/// Migration 1 also appends LISTEN/NOTIFY trigger SQL unless `is_cockroach` is true.
/// Migration 10 uses application-level logic for CockroachDB compatibility.
pub async fn run_migrations(pool: &PgPool, schema: &str, is_cockroach: bool) -> Result<()> {
    let sanitized = sanitize_identifier(schema);

    let base_migrations: Vec<MigrationFile> = vec![
        MigrationFile { version: 1,  sql: MIGRATION_1_SQL },
        MigrationFile { version: 2,  sql: MIGRATION_2_SQL },
        MigrationFile { version: 3,  sql: MIGRATION_3_SQL },
        MigrationFile { version: 4,  sql: MIGRATION_4_SQL },
        MigrationFile { version: 5,  sql: MIGRATION_5_SQL },
        MigrationFile { version: 6,  sql: MIGRATION_6_SQL },
        MigrationFile { version: 7,  sql: MIGRATION_7_SQL },
        MigrationFile { version: 8,  sql: MIGRATION_8_SQL },
        MigrationFile { version: 9,  sql: MIGRATION_9_SQL },
        MigrationFile { version: 10, sql: MIGRATION_10_SQL },
        MigrationFile { version: 11, sql: MIGRATION_11_SQL },
        MigrationFile { version: 12, sql: MIGRATION_12_SQL },
        MigrationFile { version: 13, sql: MIGRATION_13_SQL },
        MigrationFile { version: 14, sql: MIGRATION_14_SQL },
        MigrationFile { version: 15, sql: MIGRATION_15_SQL },
    ];

    // Process migration SQL: replace all `%s` with the sanitized schema identifier.
    let mut processed: Vec<(i64, String)> = base_migrations
        .iter()
        .map(|m| (m.version, process_migration_sql(m.sql, &sanitized)))
        .collect();

    // Migration 1: append LISTEN/NOTIFY triggers (PostgreSQL only).
    if !is_cockroach {
        let listen_notify = process_migration_sql(MIGRATION_1_LISTEN_NOTIFY_SQL, &sanitized);
        processed[0].1.push('\n');
        processed[0].1.push_str(&listen_notify);
    }

    // Begin a transaction for atomic migration execution.
    let mut tx = pool.begin().await.map_err(|e| {
        DuradxError::Internal(format!("failed to begin migration transaction: {e}"))
    })?;

    // Ensure the schema exists.
    let schema_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM information_schema.schemata WHERE schema_name = $1)",
    )
    .bind(schema)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| DuradxError::Internal(format!("failed to check schema existence: {e}")))?;

    if !schema_exists {
        let create_schema = format!("CREATE SCHEMA {sanitized}");
        sqlx::query(&create_schema)
            .execute(&mut *tx)
            .await
            .map_err(|e| DuradxError::Internal(format!("failed to create schema {schema}: {e}")))?;
        debug!(schema = %schema, "Schema created");
    }

    // Ensure the migration tracking table exists.
    let table_exists: bool = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM information_schema.tables WHERE table_schema = $1 AND table_name = $2)",
    )
    .bind(schema)
    .bind(DURADX_MIGRATION_TABLE)
    .fetch_one(&mut *tx)
    .await
    .map_err(|e| DuradxError::Internal(format!("failed to check migration table: {e}")))?;

    if !table_exists {
        let create_table = format!(
            "CREATE TABLE {sanitized}.{DURADX_MIGRATION_TABLE} (version BIGINT NOT NULL PRIMARY KEY)"
        );
        sqlx::query(&create_table)
            .execute(&mut *tx)
            .await
            .map_err(|e| {
                DuradxError::Internal(format!("failed to create migrations table: {e}"))
            })?;
        debug!("Migration table created");
    }

    // Read the current migration version.
    let current_version: i64 = {
        let query = format!(
            "SELECT version FROM {sanitized}.{DURADX_MIGRATION_TABLE} LIMIT 1"
        );
        sqlx::query_scalar::<_, i64>(&query)
            .fetch_optional(&mut *tx)
            .await
            .map_err(|e| {
                DuradxError::Internal(format!("failed to get current migration version: {e}"))
            })?
            .unwrap_or(0)
    };

    let mut applied_version = current_version;

    for (version, sql) in &processed {
        if *version <= current_version {
            continue;
        }

        // Migration 10: CockroachDB-compatible path (application-level ALTER TABLE).
        if *version == 10 && is_cockroach {
            apply_migration_10_cockroach(&mut tx, schema, &sanitized).await?;
        } else {
            sqlx::raw_sql(sql)
                .execute(&mut *tx)
                .await
                .map_err(|e| {
                    DuradxError::Internal(format!("failed to execute migration {version}: {e}"))
                })?;
        }

        // Update the migration version tracker.
        if applied_version == 0 && current_version == 0 {
            let insert = format!(
                "INSERT INTO {sanitized}.{DURADX_MIGRATION_TABLE} (version) VALUES ($1)"
            );
            sqlx::query(&insert)
                .bind(version)
                .execute(&mut *tx)
                .await
                .map_err(|e| {
                    DuradxError::Internal(format!(
                        "failed to insert migration version {version}: {e}"
                    ))
                })?;
        } else {
            let update = format!(
                "UPDATE {sanitized}.{DURADX_MIGRATION_TABLE} SET version = $1"
            );
            sqlx::query(&update)
                .bind(version)
                .execute(&mut *tx)
                .await
                .map_err(|e| {
                    DuradxError::Internal(format!(
                        "failed to update migration version to {version}: {e}"
                    ))
                })?;
        }

        applied_version = *version;
        debug!(version = version, "Migration applied");
    }

    tx.commit().await.map_err(|e| {
        DuradxError::Internal(format!("failed to commit migration transaction: {e}"))
    })?;

    if applied_version > current_version {
        info!(
            from_version = current_version,
            to_version = applied_version,
            "Migrations complete"
        );
    } else {
        debug!(version = current_version, "Migrations already up to date");
    }

    Ok(())
}

/// CockroachDB-compatible path for migration 10.
///
/// CockroachDB does not support `DO` blocks with `ALTER TABLE`.
/// Check if the primary key already exists and add it if missing.
async fn apply_migration_10_cockroach(
    tx: &mut sqlx::Transaction<'_, sqlx::Postgres>,
    schema: &str,
    sanitized: &str,
) -> Result<()> {
    let check_pk = r#"
        SELECT 1 FROM pg_constraint c
        JOIN pg_class cl ON c.conrelid = cl.oid
        JOIN pg_namespace n ON cl.relnamespace = n.oid
        WHERE n.nspname = $1
          AND cl.relname = 'notifications'
          AND c.contype = 'p'
    "#;

    let has_pk: Option<i32> = sqlx::query_scalar(check_pk)
        .bind(schema)
        .fetch_optional(&mut **tx)
        .await
        .map_err(|e| {
            DuradxError::Internal(format!(
                "failed to check notifications primary key for migration 10: {e}"
            ))
        })?;

    if has_pk.is_none() {
        let alter = format!(
            "ALTER TABLE {sanitized}.notifications ADD CONSTRAINT notifications_pkey PRIMARY KEY (message_uuid)"
        );
        sqlx::query(&alter)
            .execute(&mut **tx)
            .await
            .map_err(|e| {
                DuradxError::Internal(format!("failed to execute migration 10: {e}"))
            })?;
    }

    Ok(())
}

/// Drop the entire duradx schema (used by reset/test tooling).
pub async fn drop_schema(pool: &PgPool, schema: &str) -> Result<()> {
    let sanitized = sanitize_identifier(schema);
    let drop_sql = format!("DROP SCHEMA IF EXISTS {sanitized} CASCADE");
    sqlx::query(&drop_sql)
        .execute(pool)
        .await
        .map_err(|e| DuradxError::Internal(format!("failed to drop schema {schema}: {e}")))?;
    info!(schema = %schema, "Schema dropped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_process_migration_sql_replaces_placeholders() {
        let template = "CREATE TABLE %s.my_table (id INT); CREATE INDEX ON %s.my_table (id);";
        let result = process_migration_sql(template, "\"duradx\"");
        assert_eq!(
            result,
            "CREATE TABLE \"duradx\".my_table (id INT); CREATE INDEX ON \"duradx\".my_table (id);"
        );
    }

    #[test]
    fn test_process_migration_sql_no_placeholders() {
        let template = "SELECT 1";
        let result = process_migration_sql(template, "\"duradx\"");
        assert_eq!(result, "SELECT 1");
    }

    #[test]
    fn test_migration_files_embedded() {
        assert!(!MIGRATION_1_SQL.is_empty());
        assert!(!MIGRATION_1_LISTEN_NOTIFY_SQL.is_empty());
        assert!(!MIGRATION_2_SQL.is_empty());
        assert!(!MIGRATION_3_SQL.is_empty());
        assert!(!MIGRATION_4_SQL.is_empty());
        assert!(!MIGRATION_5_SQL.is_empty());
        assert!(!MIGRATION_6_SQL.is_empty());
        assert!(!MIGRATION_7_SQL.is_empty());
        assert!(!MIGRATION_8_SQL.is_empty());
        assert!(!MIGRATION_9_SQL.is_empty());
        assert!(!MIGRATION_10_SQL.is_empty());
        assert!(!MIGRATION_11_SQL.is_empty());
        assert!(!MIGRATION_12_SQL.is_empty());
        assert!(!MIGRATION_13_SQL.is_empty());
        assert!(!MIGRATION_14_SQL.is_empty());
    }

    #[test]
    fn test_migration_1_contains_workflow_status_table() {
        assert!(MIGRATION_1_SQL.contains("workflow_status"));
        assert!(MIGRATION_1_SQL.contains("operation_outputs"));
        assert!(MIGRATION_1_SQL.contains("notifications"));
        assert!(MIGRATION_1_SQL.contains("workflow_events"));
        assert!(MIGRATION_1_SQL.contains("streams"));
    }

    #[test]
    fn test_migration_1_listen_notify_contains_triggers() {
        assert!(MIGRATION_1_LISTEN_NOTIFY_SQL.contains("pg_notify"));
    }

    #[test]
    fn test_all_migrations_have_schema_placeholders() {
        let migrations_with_placeholders = [
            MIGRATION_1_SQL,
            MIGRATION_2_SQL,
            MIGRATION_3_SQL,
            MIGRATION_4_SQL,
            MIGRATION_5_SQL,
            MIGRATION_6_SQL,
            MIGRATION_7_SQL,
            MIGRATION_8_SQL,
            MIGRATION_9_SQL,
            MIGRATION_11_SQL,
            MIGRATION_12_SQL,
            MIGRATION_13_SQL,
            MIGRATION_14_SQL,
        ];
        for (i, sql) in migrations_with_placeholders.iter().enumerate() {
            assert!(
                sql.contains("%s"),
                "Migration {} should contain %s placeholder",
                i + 1
            );
        }
    }
}