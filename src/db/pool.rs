use crate::config::ProcessedConfig;
use crate::error::{DuradxError, Result};
use sqlx::postgres::{PgConnectOptions, PgPoolOptions};
use sqlx::PgPool;
use std::str::FromStr;
use std::time::Duration;
use tracing::{debug, info, warn};

const POOL_MAX_CONNECTIONS: u32 = 20;
const POOL_MIN_CONNECTIONS: u32 = 0;
const POOL_MAX_LIFETIME: Duration = Duration::from_secs(3600);
const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(300);
const POOL_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const POOL_ACQUIRE_TIMEOUT: Duration = Duration::from_secs(10);

const DB_CONNECTION_RETRY_BASE_DELAY: Duration = Duration::from_secs(1);
const DB_CONNECTION_RETRY_FACTOR: f64 = 2.0;
const DB_CONNECTION_RETRY_MAX_RETRIES: u32 = 10;
const DB_CONNECTION_MAX_DELAY: Duration = Duration::from_secs(120);

/// Create a PgPool from the processed config.
///
/// If `config.system_db_pool` is set, validates and returns it directly.
/// Otherwise, parses `config.database_url`, creates the database if needed,
/// and returns a new pool.
pub async fn create_pool(config: &ProcessedConfig) -> Result<PgPool> {
    if let Some(ref pool) = config.system_db_pool {
        info!("Using custom database connection pool");
        validate_pool(pool).await?;
        return Ok(pool.clone());
    }

    let masked_url = mask_password(&config.database_url);
    info!(database_url = %masked_url, schema = %config.database_schema, "Connecting to system database");

    let connect_options = PgConnectOptions::from_str(&config.database_url)
        .map_err(|e| DuradxError::Internal(format!("failed to parse database URL: {e}")))?
        .application_name(&config.app_name);

    let pool = PgPoolOptions::new()
        .max_connections(POOL_MAX_CONNECTIONS)
        .min_connections(POOL_MIN_CONNECTIONS)
        .max_lifetime(POOL_MAX_LIFETIME)
        .idle_timeout(POOL_IDLE_TIMEOUT)
        .acquire_timeout(POOL_ACQUIRE_TIMEOUT)
        .connect_with(connect_options)
        .await
        .map_err(|e| DuradxError::Internal(format!("failed to create connection pool: {e}")))?;

    // Create database if it doesn't exist (retry with backoff)
    retry(|| create_database_if_not_exists(&pool, &config.database_url)).await?;

    // Ping to verify connectivity
    sqlx::query("SELECT 1")
        .execute(&pool)
        .await
        .map_err(DuradxError::Database)?;

    Ok(pool)
}

/// Validate that an existing pool is functional.
async fn validate_pool(pool: &PgPool) -> Result<()> {
    sqlx::query("SELECT 1")
        .execute(pool)
        .await
        .map_err(DuradxError::Database)?;
    Ok(())
}

/// Create the target database if it doesn't exist.
/// Connects to the default `postgres` database to issue `CREATE DATABASE`.
async fn create_database_if_not_exists(_pool: &PgPool, database_url: &str) -> Result<()> {
    let connect_options = PgConnectOptions::from_str(database_url)
        .map_err(|e| DuradxError::Internal(format!("failed to parse database URL: {e}")))?;

    let db_name = match connect_options.get_database() {
        Some(name) if !name.is_empty() => name.to_string(),
        _ => return Ok(()), // No specific database in URL, skip creation
    };

    // Connect to the `postgres` maintenance database
    let admin_options = connect_options.clone().database("postgres");
    let admin_pool = PgPoolOptions::new()
        .max_connections(1)
        .acquire_timeout(POOL_CONNECT_TIMEOUT)
        .connect_with(admin_options)
        .await
        .map_err(|e| {
            DuradxError::Internal(format!("failed to connect to postgres database: {e}"))
        })?;

    let exists: bool =
        sqlx::query_scalar("SELECT EXISTS(SELECT 1 FROM pg_database WHERE datname = $1)")
            .bind(&db_name)
            .fetch_one(&admin_pool)
            .await
            .map_err(|e| {
                DuradxError::Internal(format!("failed to check if database exists: {e}"))
            })?;

    if !exists {
        // Use format! for CREATE DATABASE since it doesn't support parameterized identifiers.
        let sanitized = sanitize_identifier(&db_name);
        let create_sql = format!("CREATE DATABASE {sanitized}");
        sqlx::query(&create_sql)
            .execute(&admin_pool)
            .await
            .map_err(|e| {
                DuradxError::Internal(format!("failed to create database {db_name}: {e}"))
            })?;
        debug!(name = %db_name, "Database created");
    }

    admin_pool.close().await;
    Ok(())
}

/// Detect whether the connected database is CockroachDB.
pub async fn is_cockroach_db(pool: &PgPool) -> bool {
    let result: std::result::Result<String, _> =
        sqlx::query_scalar("SELECT version()")
            .fetch_one(pool)
            .await;

    match result {
        Ok(version) => version.to_lowercase().contains("cockroachdb"),
        Err(_) => false,
    }
}

/// Retry an async operation with exponential backoff and jitter.
/// Retries on retryable errors up to `DB_CONNECTION_RETRY_MAX_RETRIES` times.
pub async fn retry<F, Fut>(mut f: F) -> Result<()>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<()>>,
{
    let mut attempt: u32 = 0;

    loop {
        match f().await {
            Ok(()) => return Ok(()),
            Err(e) => {
                if !is_retryable_error(&e) {
                    debug!(error = %e, "Non-retryable error encountered");
                    return Err(e);
                }

                if attempt >= DB_CONNECTION_RETRY_MAX_RETRIES {
                    return Err(e);
                }

                let delay = backoff_with_jitter(attempt);
                warn!(
                    attempt = attempt + 1,
                    max_retries = DB_CONNECTION_RETRY_MAX_RETRIES,
                    delay_ms = delay.as_millis() as u64,
                    error = %e,
                    "Retrying operation"
                );

                tokio::time::sleep(delay).await;
                attempt += 1;
            }
        }
    }
}

/// Retry an async operation that returns a value.
pub async fn retry_with_result<F, Fut, T>(mut f: F) -> Result<T>
where
    F: FnMut() -> Fut,
    Fut: std::future::Future<Output = Result<T>>,
{
    let mut attempt: u32 = 0;

    loop {
        match f().await {
            Ok(val) => return Ok(val),
            Err(e) => {
                if !is_retryable_error(&e) {
                    return Err(e);
                }

                if attempt >= DB_CONNECTION_RETRY_MAX_RETRIES {
                    return Err(e);
                }

                let delay = backoff_with_jitter(attempt);
                warn!(
                    attempt = attempt + 1,
                    delay_ms = delay.as_millis() as u64,
                    error = %e,
                    "Retrying operation"
                );

                tokio::time::sleep(delay).await;
                attempt += 1;
            }
        }
    }
}

/// Compute backoff duration with +-25% jitter, capped at `DB_CONNECTION_MAX_DELAY`.
fn backoff_with_jitter(attempt: u32) -> Duration {
    let base_ms = DB_CONNECTION_RETRY_BASE_DELAY.as_millis() as f64;
    let exp = base_ms * DB_CONNECTION_RETRY_FACTOR.powi(attempt as i32);

    let capped = if attempt >= DB_CONNECTION_RETRY_MAX_RETRIES
        || exp > DB_CONNECTION_MAX_DELAY.as_millis() as f64
    {
        DB_CONNECTION_MAX_DELAY.as_millis() as f64
    } else {
        exp
    };

    // Jitter: 0.75 to 1.25 of the computed delay
    let jitter = 0.75 + rand_f64() * 0.5;
    Duration::from_millis((capped * jitter) as u64)
}

/// Check if an error is retryable (connection-level failures).
fn is_retryable_error(err: &DuradxError) -> bool {
    match err {
        // Raw sqlx errors: delegate to sqlx-level checks
        DuradxError::Database(sqlx_err) => {
            match sqlx_err {
                sqlx::Error::Io(_) | sqlx::Error::PoolTimedOut => true,
                sqlx::Error::Database(db_err) => {
                    let code = db_err.code().unwrap_or_default();
                    matches!(
                        code.as_ref(),
                        "08000" | "08001" | "08003" | "08006" // connection exceptions
                        | "57P01" | "57P02" | "57P03"         // admin/crash shutdown, cannot connect
                    )
                }
                _ => {
                    // Catch-all: check the Display string for connection-related keywords
                    let msg = sqlx_err.to_string().to_lowercase();
                    msg.contains("connection")
                        || msg.contains("broken pipe")
                        || msg.contains("reset by peer")
                        || msg.contains("unexpected eof")
                }
            }
        }
        // Internal errors that wrap DB messages (from our create_database_if_not_exists, etc.)
        DuradxError::Internal(msg) => {
            let lower = msg.to_lowercase();
            lower.contains("connection")
                || lower.contains("broken pipe")
                || lower.contains("reset by peer")
                || lower.contains("timed out")
                || lower.contains("pool timed out")
                || lower.contains("unexpected eof")
        }
        _ => false,
    }
}

/// Sanitize a PostgreSQL identifier by double-quoting it.
/// This prevents SQL injection in DDL statements where parameterized queries are not supported.
pub fn sanitize_identifier(name: &str) -> String {
    // Replace any double quotes with escaped double quotes, then wrap in double quotes.
    let escaped = name.replace('"', "\"\"");
    format!("\"{escaped}\"")
}

/// Mask the password in a database URL for safe logging.
pub fn mask_password(url: &str) -> String {
    // Try URL-style: scheme://user:password@host...
    if let Some(scheme_end) = url.find("://") {
        let after_scheme = &url[scheme_end + 3..];
        if let Some(at_pos) = after_scheme.find('@') {
            let userinfo = &after_scheme[..at_pos];
            if let Some(colon_pos) = userinfo.find(':') {
                let username = &userinfo[..colon_pos];
                let rest = &after_scheme[at_pos..];
                return format!("{}://{}:***{}", &url[..scheme_end], username, rest);
            }
        }
        return url.to_string();
    }

    // Try key-value format: "user=foo password=bar host=..."
    if url.to_lowercase().contains("password") {
        let mut result = String::new();
        let mut remaining = url;
        while let Some(pos) = remaining.to_lowercase().find("password") {
            result.push_str(&remaining[..pos]);
            let after_key = &remaining[pos + 8..];
            // Skip optional spaces around =
            let after_eq = after_key.trim_start();
            if after_eq.starts_with('=') {
                let after_eq_sign = after_eq[1..].trim_start();
                // Find end of value (next space or end of string)
                let value_end = after_eq_sign.find(' ').unwrap_or(after_eq_sign.len());
                result.push_str("password=***");
                remaining = &after_eq_sign[value_end..];
            } else {
                result.push_str("password");
                remaining = after_key;
            }
        }
        result.push_str(remaining);
        return result;
    }

    url.to_string()
}

/// Simple pseudo-random f64 in [0, 1) using thread-local xorshift64.
/// Good enough for jitter, not cryptographic.
fn rand_f64() -> f64 {
    use std::cell::Cell;
    use std::time::SystemTime;

    thread_local! {
        static STATE: Cell<u64> = Cell::new(
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos() as u64
        );
    }

    STATE.with(|s| {
        let mut x = s.get();
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        s.set(x);
        (x as f64) / (u64::MAX as f64)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mask_password_url() {
        let url = "postgres://admin:secret123@localhost:5432/mydb";
        assert_eq!(mask_password(url), "postgres://admin:***@localhost:5432/mydb");
    }

    #[test]
    fn test_mask_password_no_password() {
        let url = "postgres://localhost:5432/mydb";
        assert_eq!(mask_password(url), "postgres://localhost:5432/mydb");
    }

    #[test]
    fn test_mask_password_keyvalue() {
        let kv = "user=admin password=secret host=localhost";
        assert_eq!(mask_password(kv), "user=admin password=*** host=localhost");
    }

    #[test]
    fn test_sanitize_identifier() {
        assert_eq!(sanitize_identifier("duradx"), "\"duradx\"");
        assert_eq!(sanitize_identifier("my_schema"), "\"my_schema\"");
        // Injection attempt
        assert_eq!(
            sanitize_identifier("evil\"; DROP TABLE users; --"),
            "\"evil\"\"; DROP TABLE users; --\""
        );
    }

    #[test]
    fn test_backoff_with_jitter_bounded() {
        for attempt in 0..20 {
            let delay = backoff_with_jitter(attempt);
            // Should never exceed max_delay * 1.25 (max jitter)
            let max_allowed =
                Duration::from_millis((DB_CONNECTION_MAX_DELAY.as_millis() as f64 * 1.25) as u64);
            assert!(
                delay <= max_allowed,
                "attempt {attempt}: delay {delay:?} exceeded max {max_allowed:?}"
            );
        }
    }

    #[test]
    fn test_is_retryable_error_internal_connection() {
        assert!(is_retryable_error(&DuradxError::Internal(
            "connection refused".to_string()
        )));
        assert!(is_retryable_error(&DuradxError::Internal(
            "pool timed out waiting for connection".to_string()
        )));
        assert!(!is_retryable_error(&DuradxError::Internal(
            "unique violation".to_string()
        )));
    }

    #[test]
    fn test_is_retryable_error_other_variants() {
        assert!(!is_retryable_error(&DuradxError::Initialization(
            "bad config".to_string()
        )));
        assert!(!is_retryable_error(&DuradxError::Serialization(
            "json error".to_string()
        )));
    }

    #[test]
    fn test_rand_f64_range() {
        for _ in 0..1000 {
            let val = rand_f64();
            assert!((0.0..1.0).contains(&val), "rand_f64 returned {val}");
        }
    }
}