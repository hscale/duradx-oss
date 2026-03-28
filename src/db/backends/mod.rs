// Database backend implementations.
//
// Feature-gated submodules:
// - `postgres`: PostgreSQL backend (default feature)
// - `sqlite`: SQLite backend (opt-in via `features = ["sqlite"]`)
// - `cockroachdb`: CockroachDB backend (opt-in via `features = ["cockroachdb"]`)
// - `rocksdb_backend`: RocksDB backend (opt-in via `features = ["rocksdb"]`)
// - `foundationdb_backend`: FoundationDB backend (opt-in via `features = ["foundationdb"]`)

#[cfg(feature = "postgres")]
pub mod postgres;

#[cfg(feature = "sqlite")]
pub mod sqlite;

#[cfg(feature = "sqlite")]
pub mod sqlite_migrations;

#[cfg(feature = "cockroachdb")]
pub mod cockroachdb;

#[cfg(feature = "rocksdb")]
pub mod rocksdb_backend;

#[cfg(feature = "foundationdb")]
pub mod foundationdb_backend;