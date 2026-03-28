// System database layer - Postgres operations, migrations, queries.
//
// Submodules:
// - pool: Connection pool setup and retry logic
// - migrations: Embedded SQL migrations and version tracking
// - queries: All SQL query implementations
// - backend: DatabaseBackend trait for multi-backend abstraction
// - backends: Feature-gated backend implementations (postgres, sqlite)

pub mod backend;
pub mod backends;
pub mod listener;
pub mod migrations;
pub mod pool;
pub mod queries;

use crate::config::ProcessedConfig;
use crate::db::backend::{BackendKind, DatabaseBackend};
use crate::db::queries::notification::{
    RecordOperationWithNotificationInput, RecordOperationWithSetEventInput,
    RecordOperationWithStreamWriteInput,
};
use crate::db::queries::workflow::{InsertWorkflowInput, InsertWorkflowResult};
use crate::error::{DuradxError, Result};
use dashmap::DashMap;
use sqlx::PgPool;
use std::str::FromStr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::Notify;
use tracing::{debug, info, warn};

/// PostgreSQL error codes used across query operations.
pub const PG_ERROR_UNIQUE_VIOLATION: &str = "23505";
pub const PG_ERROR_FOREIGN_KEY_VIOLATION: &str = "23503";

/// LISTEN/NOTIFY channel names.
pub const DURADX_NOTIFICATIONS_CHANNEL: &str = "duradx_notifications_channel";
pub const DURADX_WORKFLOW_EVENTS_CHANNEL: &str = "duradx_workflow_events_channel";

/// Sentinel value written to streams to indicate closure.
pub const DURADX_STREAM_CLOSED_SENTINEL: &str = "__DBOS_STREAM_CLOSED__";

/// Null topic marker for notifications without an explicit topic.
pub const DURADX_NULL_TOPIC: &str = "";

/// Default retry interval for DB operations.
pub const DB_RETRY_INTERVAL: Duration = Duration::from_secs(1);

/// The core system database handle.
///
/// Supports PostgreSQL, SQLite, CockroachDB, RocksDB, and FoundationDB backends.
/// The active backend is selected from the `database_url` scheme at startup.
pub struct SystemDatabase {
    /// Postgres connection pool. `None` when using a non-Postgres backend.
    pub(crate) pg: Option<PgPool>,

    /// SQLite backend. `Some` when the database URL uses the `sqlite://` scheme.
    #[cfg(feature = "sqlite")]
    pub(crate) sqlite_backend: Option<Arc<crate::db::backends::sqlite::SqliteBackend>>,

    /// CockroachDB backend. `Some` when the database URL uses the `cockroachdb://` scheme.
    #[cfg(feature = "cockroachdb")]
    pub(crate) cockroachdb_backend: Option<Arc<crate::db::backends::cockroachdb::CockroachDbBackend>>,

    /// RocksDB backend. `Some` when the database URL uses the `rocksdb://` scheme.
    #[cfg(feature = "rocksdb")]
    pub(crate) rocksdb_backend: Option<Arc<crate::db::backends::rocksdb_backend::RocksDbBackend>>,

    /// FoundationDB backend. `Some` when the database URL uses the `fdb://` scheme.
    #[cfg(feature = "foundationdb")]
    pub(crate) foundationdb_backend: Option<Arc<crate::db::backends::foundationdb_backend::FoundationDbBackend>>,

    pub(crate) schema: String,
    pub(crate) is_cockroach_db: bool,
    pub(crate) launched: AtomicBool,
    pub(crate) kind: BackendKind,

    /// Notification shutdown signal.
    pub(crate) notification_shutdown: Notify,

    /// Maps workflow_uuid -> broadcast sender for workflow completion signaling.
    pub(crate) workflow_notifications: DashMap<String, tokio::sync::broadcast::Sender<()>>,

    /// Repoll map: workflow UUIDs that need a re-poll after a NOTIFY race.
    pub(crate) workflow_notification_repoll: DashMap<String, ()>,

    /// Maps workflow_uuid::key -> broadcast for workflow event signaling.
    pub(crate) workflow_events: DashMap<String, tokio::sync::broadcast::Sender<()>>,

    /// Repoll map for workflow events.
    pub(crate) workflow_events_repoll: DashMap<String, ()>,
}

impl SystemDatabase {
    /// Create a new SystemDatabase.
    ///
    /// Detects the backend from `config.database_url`:
    /// - `postgres://` / `postgresql://` → PostgreSQL (default)
    /// - `sqlite://` → SQLite (requires `sqlite` feature)
    pub async fn new(config: &ProcessedConfig) -> Result<Self> {
        let schema = config.database_schema.clone();
        if schema.is_empty() {
            return Err(DuradxError::Initialization(
                "database schema cannot be empty".to_string(),
            ));
        }

        let kind = BackendKind::from_url(&config.database_url).ok_or_else(|| {
            DuradxError::Initialization(format!(
                "unsupported database URL scheme: {}",
                config.database_url
                    .split("://")
                    .next()
                    .unwrap_or(&config.database_url)
            ))
        })?;

        match &kind {
            #[cfg(feature = "postgres")]
            BackendKind::Postgres => {
                Self::new_postgres(config, schema, kind).await
            }
            #[cfg(feature = "sqlite")]
            BackendKind::Sqlite => {
                Self::new_sqlite(config, schema, kind).await
            }
            #[cfg(feature = "cockroachdb")]
            BackendKind::CockroachDb => {
                Self::new_cockroachdb(config, schema).await
            }
            #[cfg(feature = "rocksdb")]
            BackendKind::RocksDb => {
                Self::new_rocksdb(config, schema).await
            }
            #[cfg(feature = "foundationdb")]
            BackendKind::FoundationDb => {
                Self::new_foundationdb(config, schema).await
            }
        }
    }

    #[cfg(feature = "postgres")]
    async fn new_postgres(
        config: &ProcessedConfig,
        schema: String,
        kind: BackendKind,
    ) -> Result<Self> {
        let pool = pool::create_pool(config).await?;

        let is_cockroach = pool::is_cockroach_db(&pool).await;
        if is_cockroach {
            info!("Detected CockroachDB");
        }

        let pool_ref = &pool;
        let schema_ref = &schema;
        pool::retry(|| async {
            migrations::run_migrations(pool_ref, schema_ref, is_cockroach).await
        })
        .await?;

        sqlx::query("SELECT 1")
            .execute(&pool)
            .await
            .map_err(|e| DuradxError::Internal(format!("failed to ping database: {e}")))?;

        info!(schema = %schema, "System database initialized (PostgreSQL)");

        Ok(Self {
            pg: Some(pool),
            #[cfg(feature = "sqlite")]
            sqlite_backend: None,
            schema,
            is_cockroach_db: is_cockroach,
            launched: AtomicBool::new(false),
            kind,
            notification_shutdown: Notify::new(),
            workflow_notifications: DashMap::new(),
            workflow_notification_repoll: DashMap::new(),
            workflow_events: DashMap::new(),
            workflow_events_repoll: DashMap::new(),
            #[cfg(feature = "cockroachdb")]
            cockroachdb_backend: None,
            #[cfg(feature = "rocksdb")]
            rocksdb_backend: None,
            #[cfg(feature = "foundationdb")]
            foundationdb_backend: None,
        })
    }

    #[cfg(feature = "sqlite")]
    async fn new_sqlite(
        config: &ProcessedConfig,
        schema: String,
        kind: BackendKind,
    ) -> Result<Self> {
        use crate::db::backend::DatabaseBackend;
        use crate::db::backends::sqlite::SqliteBackend;

        let backend = SqliteBackend::new(&config.database_url, &schema).await?;
        backend.migrate().await?;

        info!(schema = %schema, "System database initialized (SQLite)");

        Ok(Self {
            pg: None,
            sqlite_backend: Some(Arc::new(backend)),
            schema,
            is_cockroach_db: false,
            launched: AtomicBool::new(false),
            kind,
            notification_shutdown: Notify::new(),
            workflow_notifications: DashMap::new(),
            workflow_notification_repoll: DashMap::new(),
            workflow_events: DashMap::new(),
            workflow_events_repoll: DashMap::new(),
            #[cfg(feature = "cockroachdb")]
            cockroachdb_backend: None,
            #[cfg(feature = "rocksdb")]
            rocksdb_backend: None,
            #[cfg(feature = "foundationdb")]
            foundationdb_backend: None,
        })
    }

    #[cfg(feature = "cockroachdb")]
    async fn new_cockroachdb(config: &ProcessedConfig, schema: String) -> Result<Self> {
        use crate::db::backends::cockroachdb::CockroachDbBackend;

        // CockroachDB speaks the PostgreSQL wire protocol.
        // Rewrite the scheme so sqlx's PgConnectOptions can parse it.
        let pg_url = config.database_url
            .replacen("cockroachdb://", "postgresql://", 1);

        let pg_connect_opts = sqlx::postgres::PgConnectOptions::from_str(&pg_url)
            .map_err(|e| DuradxError::Internal(format!("invalid CockroachDB URL: {e}")))?;

        let pool = sqlx::postgres::PgPoolOptions::new()
            .max_connections(20)
            .acquire_timeout(std::time::Duration::from_secs(10))
            .connect_with(pg_connect_opts)
            .await
            .map_err(|e| DuradxError::Internal(format!("failed to connect to CockroachDB: {e}")))?;

        // Run migrations with is_cockroach = true (skips pg_notify triggers).
        migrations::run_migrations(&pool, &schema, true).await?;

        // Build the backend wrapper (holds the same pool for DatabaseBackend impl).
        let backend = CockroachDbBackend::new_with_pool(pool.clone(), schema.clone());

        info!(schema = %schema, "System database initialized (CockroachDB)");

        Ok(Self {
            pg: Some(pool),
            #[cfg(feature = "sqlite")]
            sqlite_backend: None,
            schema,
            is_cockroach_db: true,
            launched: AtomicBool::new(false),
            kind: BackendKind::CockroachDb,
            notification_shutdown: Notify::new(),
            workflow_notifications: DashMap::new(),
            workflow_notification_repoll: DashMap::new(),
            workflow_events: DashMap::new(),
            workflow_events_repoll: DashMap::new(),
            cockroachdb_backend: Some(Arc::new(backend)),
            #[cfg(feature = "rocksdb")]
            rocksdb_backend: None,
            #[cfg(feature = "foundationdb")]
            foundationdb_backend: None,
        })
    }

    #[cfg(feature = "rocksdb")]
    async fn new_rocksdb(config: &ProcessedConfig, schema: String) -> Result<Self> {
        use crate::db::backends::rocksdb_backend::RocksDbBackend;
        use crate::db::backend::DatabaseBackend;

        let backend = RocksDbBackend::new(&config.database_url, &schema)?;
        backend.migrate().await?;

        info!(schema = %schema, "System database initialized (RocksDB)");

        Ok(Self {
            pg: None,
            #[cfg(feature = "sqlite")]
            sqlite_backend: None,
            #[cfg(feature = "cockroachdb")]
            cockroachdb_backend: None,
            #[cfg(feature = "rocksdb")]
            rocksdb_backend: Some(Arc::new(backend)),
            #[cfg(feature = "foundationdb")]
            foundationdb_backend: None,
            schema,
            is_cockroach_db: false,
            launched: AtomicBool::new(false),
            kind: BackendKind::RocksDb,
            notification_shutdown: Notify::new(),
            workflow_notifications: DashMap::new(),
            workflow_notification_repoll: DashMap::new(),
            workflow_events: DashMap::new(),
            workflow_events_repoll: DashMap::new(),
        })
    }

    #[cfg(feature = "foundationdb")]
    async fn new_foundationdb(config: &ProcessedConfig, schema: String) -> Result<Self> {
        use crate::db::backends::foundationdb_backend::FoundationDbBackend;
        use crate::db::backend::DatabaseBackend;

        let backend = FoundationDbBackend::new(&config.database_url, &schema)?;
        backend.migrate().await?;

        info!(schema = %schema, "System database initialized (FoundationDB)");

        Ok(Self {
            pg: None,
            #[cfg(feature = "sqlite")]
            sqlite_backend: None,
            #[cfg(feature = "cockroachdb")]
            cockroachdb_backend: None,
            #[cfg(feature = "rocksdb")]
            rocksdb_backend: None,
            #[cfg(feature = "foundationdb")]
            foundationdb_backend: Some(Arc::new(backend)),
            schema,
            is_cockroach_db: false,
            launched: AtomicBool::new(false),
            kind: BackendKind::FoundationDb,
            notification_shutdown: Notify::new(),
            workflow_notifications: DashMap::new(),
            workflow_notification_repoll: DashMap::new(),
            workflow_events: DashMap::new(),
            workflow_events_repoll: DashMap::new(),
        })
    }

    /// Returns the active `DatabaseBackend` for this database.
    ///
    /// For SQLite this is the SQLite backend. For Postgres this wraps `self`
    /// behind a `PostgresBackend` adapter.
    ///
    /// Use this when you need to call backend-abstracted operations.
    #[cfg(feature = "sqlite")]
    pub fn sqlite_backend(&self) -> Option<&Arc<crate::db::backends::sqlite::SqliteBackend>> {
        self.sqlite_backend.as_ref()
    }

    /// Returns `true` when this database is backed by SQLite.
    pub fn is_sqlite(&self) -> bool {
        #[cfg(feature = "sqlite")]
        {
            matches!(self.kind, BackendKind::Sqlite)
        }
        #[cfg(not(feature = "sqlite"))]
        {
            false
        }
    }

    /// Return the Postgres pool.
    ///
    /// Panics if called in SQLite mode — all Postgres-specific code should
    /// gate on `!is_sqlite()` before calling this.
    /// Create a minimal SystemDatabase from an existing PgPool.
    ///
    /// Used internally by CockroachDbBackend so it can delegate to SystemDatabase
    /// query methods without a circular reference.
    #[cfg(feature = "cockroachdb")]
    pub(crate) fn from_pg_pool(pool: PgPool, schema: String, is_cockroach_db: bool) -> Self {
        Self {
            pg: Some(pool),
            #[cfg(feature = "sqlite")]
            sqlite_backend: None,
            #[cfg(feature = "cockroachdb")]
            cockroachdb_backend: None,
            #[cfg(feature = "rocksdb")]
            rocksdb_backend: None,
            #[cfg(feature = "foundationdb")]
            foundationdb_backend: None,
            schema,
            is_cockroach_db,
            launched: AtomicBool::new(false),
            kind: BackendKind::CockroachDb,
            notification_shutdown: Notify::new(),
            workflow_notifications: DashMap::new(),
            workflow_notification_repoll: DashMap::new(),
            workflow_events: DashMap::new(),
            workflow_events_repoll: DashMap::new(),
        }
    }

    pub fn pg(&self) -> &PgPool {
        self.pg
            .as_ref()
            .expect("pg() called on a non-PostgreSQL SystemDatabase")
    }

    /// Alias for `pg()` — kept for call-site compatibility with legacy `pool()` callers.
    pub fn pool(&self) -> &PgPool {
        self.pg()
    }

    // -----------------------------------------------------------------------
    // Backend-agnostic combo operations
    //
    // These are used by communication.rs / stream.rs / workflow.rs / client.rs
    // to perform multi-step atomic operations in a backend-agnostic way.
    // -----------------------------------------------------------------------

    /// Insert a new workflow status row, handling both Postgres (transaction) and
    /// SQLite (backend call) modes transparently.
    pub async fn insert_workflow_status_auto(
        &self,
        input: InsertWorkflowInput,
    ) -> Result<InsertWorkflowResult> {
        #[cfg(feature = "sqlite")]
        if let Some(ref be) = self.sqlite_backend {
            return be.insert_workflow_status(input).await;
        }

        let mut tx = self.pg().begin().await?;
        let result = self.insert_workflow_status(&mut tx, input).await?;
        tx.commit().await?;
        Ok(result)
    }

    /// Atomically write a notification + record an operation checkpoint.
    ///
    /// For Postgres: wrapped in a single transaction.
    /// For SQLite: sequential writes (WAL guarantees durability).
    pub async fn send_notification_with_checkpoint(
        &self,
        input: &RecordOperationWithNotificationInput,
    ) -> Result<()> {
        #[cfg(feature = "sqlite")]
        if let Some(ref be) = self.sqlite_backend {
            be.send_notification(&input.notification).await?;
            be.record_operation_result(&input.checkpoint).await?;
            return Ok(());
        }

        let mut tx = self.pg().begin().await?;
        self.send_notification_tx(&mut tx, &input.notification).await?;
        self.record_operation_result_tx(&mut tx, &input.checkpoint).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Atomically set an event + record an operation checkpoint.
    ///
    /// For Postgres: wrapped in a single transaction.
    /// For SQLite: sequential writes (WAL guarantees durability).
    pub async fn set_event_with_checkpoint(
        &self,
        input: &RecordOperationWithSetEventInput,
    ) -> Result<()> {
        #[cfg(feature = "sqlite")]
        if let Some(ref be) = self.sqlite_backend {
            be.set_event(&input.event).await?;
            be.record_operation_result(&input.checkpoint).await?;
            return Ok(());
        }

        let mut tx = self.pg().begin().await?;
        self.set_event_tx(&mut tx, &input.event).await?;
        self.record_operation_result_tx(&mut tx, &input.checkpoint).await?;
        tx.commit().await?;
        Ok(())
    }

    /// Atomically write to a stream + record an operation checkpoint.
    ///
    /// For Postgres: wrapped in a single transaction.
    /// For SQLite: sequential writes (WAL guarantees durability).
    pub async fn write_stream_with_checkpoint(
        &self,
        input: &RecordOperationWithStreamWriteInput,
    ) -> Result<()> {
        #[cfg(feature = "sqlite")]
        if let Some(ref be) = self.sqlite_backend {
            be.write_stream(&input.stream_write).await?;
            be.record_operation_result(&input.checkpoint).await?;
            return Ok(());
        }

        let mut tx = self.pg().begin().await?;
        self.write_stream_tx(&mut tx, &input.stream_write).await?;
        self.record_operation_result_tx(&mut tx, &input.checkpoint).await?;
        tx.commit().await?;
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Lifecycle
    // -----------------------------------------------------------------------

    /// Start the background notification listener loop.
    pub fn launch(&self) {
        if self.launched.swap(true, Ordering::SeqCst) {
            warn!("SystemDatabase.launch() called more than once, ignoring");
            return;
        }
        debug!("Launching notification listener");
    }

    /// Gracefully shut down the system database.
    pub async fn shutdown(&self, timeout: Duration) {
        debug!("Shutting down system database");

        if self.launched.load(Ordering::SeqCst) {
            self.notification_shutdown.notify_one();
            let _ = tokio::time::timeout(timeout, async {}).await;
        }

        #[cfg(feature = "sqlite")]
        if let Some(ref be) = self.sqlite_backend {
            be.shutdown().await;
        }

        if let Some(ref pool) = self.pg {
            pool.close().await;
        }

        self.workflow_notifications.clear();
        self.workflow_notification_repoll.clear();
        self.workflow_events.clear();
        self.workflow_events_repoll.clear();

        self.launched.store(false, Ordering::SeqCst);
        info!("System database shut down");
    }

    // -----------------------------------------------------------------------
    // Accessors
    // -----------------------------------------------------------------------

    /// Get the schema name.
    pub fn schema(&self) -> &str {
        &self.schema
    }

    /// Get the sanitized (double-quoted) schema name for use in SQL format strings.
    pub fn sanitized_schema(&self) -> String {
        pool::sanitize_identifier(&self.schema)
    }

    /// Whether the connected database is CockroachDB.
    pub fn is_cockroach(&self) -> bool {
        self.is_cockroach_db
    }

    /// Reset the system database by dropping and recreating the schema.
    pub async fn reset(&self) -> Result<()> {
        #[cfg(feature = "sqlite")]
        if let Some(ref be) = self.sqlite_backend {
            // Drop all tables by deleting the SQLite file contents and re-running migrations.
            sqlx::query("DELETE FROM operation_outputs").execute(&be.pool).await.ok();
            sqlx::query("DELETE FROM workflow_status").execute(&be.pool).await.ok();
            sqlx::query("DELETE FROM notifications").execute(&be.pool).await.ok();
            sqlx::query("DELETE FROM workflow_events").execute(&be.pool).await.ok();
            sqlx::query("DELETE FROM workflow_queue").execute(&be.pool).await.ok();
            sqlx::query("DELETE FROM workflow_stream").execute(&be.pool).await.ok();
            sqlx::query("DELETE FROM scheduler_state").execute(&be.pool).await.ok();
            sqlx::query("DELETE FROM application_versions").execute(&be.pool).await.ok();
            info!(schema = %self.schema, "SQLite database reset complete");
            return Ok(());
        }

        let pool = self.pg();
        migrations::drop_schema(pool, &self.schema).await?;
        migrations::run_migrations(pool, &self.schema, self.is_cockroach_db).await?;
        info!(schema = %self.schema, "System database reset complete");
        Ok(())
    }

    // -----------------------------------------------------------------------
    // In-process notification signaling
    // -----------------------------------------------------------------------

    pub fn register_workflow_notification(
        &self,
        workflow_id: &str,
    ) -> tokio::sync::broadcast::Receiver<()> {
        let entry = self
            .workflow_notifications
            .entry(workflow_id.to_string())
            .or_insert_with(|| {
                let (tx, _) = tokio::sync::broadcast::channel(4);
                tx
            });
        entry.subscribe()
    }

    pub fn unregister_workflow_notification(&self, workflow_id: &str) {
        self.workflow_notifications.remove(workflow_id);
    }

    pub fn register_workflow_event(
        &self,
        workflow_id: &str,
        key: &str,
    ) -> tokio::sync::broadcast::Receiver<()> {
        let map_key = format!("{workflow_id}::{key}");
        let entry = self
            .workflow_events
            .entry(map_key)
            .or_insert_with(|| {
                let (tx, _) = tokio::sync::broadcast::channel(4);
                tx
            });
        entry.subscribe()
    }

    pub fn unregister_workflow_event(&self, workflow_id: &str, key: &str) {
        let map_key = format!("{workflow_id}::{key}");
        self.workflow_events.remove(&map_key);
    }

    pub fn mark_notification_repoll(&self, workflow_id: &str) {
        self.workflow_notification_repoll
            .insert(workflow_id.to_string(), ());
    }

    pub fn take_notification_repoll(&self, workflow_id: &str) -> bool {
        self.workflow_notification_repoll
            .remove(workflow_id)
            .is_some()
    }

    pub fn mark_event_repoll(&self, workflow_id: &str, key: &str) {
        let map_key = format!("{workflow_id}::{key}");
        self.workflow_events_repoll.insert(map_key, ());
    }

    pub fn take_event_repoll(&self, workflow_id: &str, key: &str) -> bool {
        let map_key = format!("{workflow_id}::{key}");
        self.workflow_events_repoll.remove(&map_key).is_some()
    }
}