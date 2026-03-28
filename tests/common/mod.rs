//! Shared test helpers for integration tests.
//!
//! Set DURADX_TEST_DATABASE_URL to point at a real Postgres instance.
//! If not set, tests that require a DB are skipped.

use duradx::config::Config;
use duradx::context::DuradxContext;

/// Return the test database URL, or None if not configured.
pub fn test_db_url() -> Option<String> {
    std::env::var("DURADX_TEST_DATABASE_URL")
        .ok()
        .or_else(|| std::env::var("DURADX_DATABASE_URL").ok())
}

/// Build a Config for a test with an isolated schema.
pub fn test_config(app_name: &str, schema: &str) -> Config {
    let db_url = test_db_url().expect("DURADX_TEST_DATABASE_URL must be set");
    let mut cfg = Config::new(app_name, db_url);
    cfg.database_schema = schema.to_string();
    cfg
}

/// Create and launch a DuradxContext for a test, using a unique schema.
/// Returns `None` if no DB URL is configured (test should be skipped).
pub async fn setup_context(app_name: &str, schema: &str) -> Option<DuradxContext> {
    let db_url = test_db_url()?;
    let mut cfg = Config::new(app_name, db_url);
    cfg.database_schema = schema.to_string();

    let ctx = DuradxContext::new(cfg).await.expect("DuradxContext::new failed");
    ctx.launch().await.expect("DuradxContext::launch failed");
    Some(ctx)
}

/// Create a DuradxContext without launching it.
/// Callers must call `ctx.register_queue()`, `ctx.listen_queues()`, and
/// `ctx.register_workflow()` before calling `ctx.launch()` manually.
/// Returns `None` if no DB URL is configured (test should be skipped).
pub async fn setup_context_no_launch(app_name: &str, schema: &str) -> Option<DuradxContext> {
    let db_url = test_db_url()?;
    let mut cfg = Config::new(app_name, db_url);
    cfg.database_schema = schema.to_string();

    let ctx = DuradxContext::new(cfg).await.expect("DuradxContext::new failed");
    Some(ctx)
}

/// Shut down a context and wait for clean stop.
pub async fn teardown_context(ctx: DuradxContext) {
    ctx.shutdown().await;
}

/// Drop and recreate the test schema to ensure a clean slate.
pub async fn reset_schema(db_url: &str, schema: &str) {
    use sqlx::postgres::PgPoolOptions;
    let pool = PgPoolOptions::new()
        .max_connections(1)
        .connect(db_url)
        .await
        .expect("connect for reset_schema");

    sqlx::query(&format!("DROP SCHEMA IF EXISTS {} CASCADE", schema))
        .execute(&pool)
        .await
        .expect("drop schema");
    sqlx::query(&format!("CREATE SCHEMA {}", schema))
        .execute(&pool)
        .await
        .expect("create schema");

    pool.close().await;
}