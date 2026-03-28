# Backends

DuraDX supports five storage backends. The backend is selected automatically from the `database_url` scheme at runtime. All backends implement the same `DatabaseBackend` trait — workflow semantics, checkpoint guarantees, and the public API are identical regardless of which backend you use.

## Feature Flags

Enable backends via Cargo features:

```toml
[dependencies]
# PostgreSQL only (default)
duradx = { version = "0.1" }

# SQLite for local dev / testing
duradx = { version = "0.1", features = ["sqlite"] }

# RocksDB embedded
duradx = { version = "0.1", features = ["rocksdb"] }

# CockroachDB
duradx = { version = "0.1", features = ["cockroachdb"] }

# FoundationDB
duradx = { version = "0.1", features = ["foundationdb"] }

# Multiple backends in one binary
duradx = { version = "0.1", features = ["postgres", "sqlite", "rocksdb"] }
```

Multiple features can be enabled in the same binary. The active backend is selected at runtime based on the `database_url` scheme.

## Feature Matrix

| Feature | PostgreSQL | CockroachDB | SQLite | RocksDB | FoundationDB |
|---------|:----------:|:-----------:|:------:|:-------:|:------------:|
| Workflows | yes | yes | yes | yes | yes |
| Steps / checkpoints | yes | yes | yes | yes | yes |
| Queues | yes | yes | yes | yes | yes |
| send / recv | yes | yes | yes | yes | yes |
| set_event / get_event | yes | yes | yes | yes | yes |
| Streams | yes | yes | yes | yes | yes |
| Durable sleep | yes | yes | yes | yes | yes |
| Patching | yes | yes | yes | yes | yes |
| LISTEN/NOTIFY push | yes | no | no | no | no |
| Distributed multi-node | yes | yes | no | no | yes |
| External server required | yes | yes | no | no | yes |
| Zero-config local dev | no | no | yes | yes | no |

## Backend Reference

### PostgreSQL

The default and most feature-complete backend. Backed by `sqlx` with a `PgPool`. Supports LISTEN/NOTIFY for low-latency notification and event delivery without polling.

**URL scheme:** `postgres://` or `postgresql://`

**Feature flag:** `postgres` (default, always enabled)

**Requirements:** PostgreSQL 14+

**Setup:**

```toml
duradx = { version = "0.1" }
```

```rust
let config = Config::new("my-app", "postgres://user:pass@localhost:5432/mydb");
```

Start a local PostgreSQL instance with Docker:

```
duradx postgres start
```

This starts a `pgvector/pgvector:pg17-debian` container on port 5432 with credentials `postgres` / `duradx` and a persistent data volume at `~/.duradx/pgdata`.

**Notes:**
- LISTEN/NOTIFY channels deliver notifications and events in real time without polling overhead.
- Recommended for production and multi-node deployments.
- Connection pool size is configurable via the connection string (`?pool_max_connections=10`).

---

### CockroachDB

CockroachDB uses the PostgreSQL wire protocol. Most PostgreSQL features work, with the exception of LISTEN/NOTIFY, which is not supported by CockroachDB. DuraDX falls back to polling for notification and event delivery on this backend.

**URL scheme:** `cockroachdb://`

**Feature flag:** `cockroachdb`

**Requirements:** CockroachDB 22.1+

**Setup:**

```toml
duradx = { version = "0.1", features = ["cockroachdb"] }
```

```rust
let config = Config::new(
    "my-app",
    "cockroachdb://root@localhost:26257/defaultdb?sslmode=disable",
);
```

**Notes:**
- DuraDX detects CockroachDB at startup and adjusts certain queries for compatibility (e.g. uses `INSERT ... ON CONFLICT DO NOTHING` instead of advisory locks).
- LISTEN/NOTIFY is not supported. Notifications and events are delivered via polling at the configured interval.
- Suitable for horizontally-scaled, globally-distributed deployments.

---

### SQLite

Embedded, zero-config backend backed by `sqlx` with a local `.db` file (or in-memory database for tests). No external server required.

**URL scheme:** `sqlite://` or `sqlite::memory:`

**Feature flag:** `sqlite`

**Requirements:** none

**Setup:**

```toml
duradx = { version = "0.1", features = ["sqlite"] }
```

```rust
// File-based (persisted)
let config = Config::new("my-app", "sqlite://duradx.db");

// In-memory (test / ephemeral)
let config = Config::new("my-app", "sqlite::memory:");
```

**Notes:**
- Recommended for local development, CI, integration tests, and single-process deployments.
- Not suitable for multi-process or distributed deployments (SQLite does not support concurrent writers from multiple processes).
- LISTEN/NOTIFY is not supported. In-process signaling is used for notification and event delivery.
- In-memory databases (`sqlite::memory:`) are destroyed when the process exits. Use them for tests.

---

### RocksDB

Embedded key-value store compiled from source via `librocksdb-sys`. No external server or installation required. The database is a directory on the local filesystem.

**URL scheme:** `rocksdb://`

**Feature flag:** `rocksdb`

**Requirements:** C++ build toolchain (`clang` or `gcc`). RocksDB is compiled from source during `cargo build`.

**Setup:**

```toml
duradx = { version = "0.1", features = ["rocksdb"] }
```

```rust
let config = Config::new("my-app", "rocksdb:///var/lib/myapp/duradx");
```

The path after `rocksdb://` is the directory where the RocksDB database files are stored. It is created automatically on first use.

**Notes:**
- No external process or server required. The database is a local directory.
- High write throughput. Good for single-node, high-volume workflow processing.
- Not suitable for multi-process or distributed deployments.
- First build takes longer due to RocksDB compilation. Subsequent builds are incremental.
- Data is organized in column families (one per logical table), matching the PostgreSQL schema layout.
- In-process broadcast channels are used for notification and event delivery (no LISTEN/NOTIFY polling needed).

---

### FoundationDB

Distributed, ACID key-value store. Requires the FoundationDB C client library (`libfdb_c`) to be installed on the system. The Rust crate links to it dynamically.

**URL scheme:** `fdb://`

**Feature flag:** `foundationdb`

**Requirements:** FoundationDB 7.1 C client library installed. Download from the [FoundationDB releases page](https://github.com/apple/foundationdb/releases).

**Setup:**

```toml
duradx = { version = "0.1", features = ["foundationdb"] }
```

Install the FDB client library (macOS example):

```
# Download and install fdbclient from the FoundationDB releases page
# On macOS the library is installed to /usr/local/lib/libfdb_c.dylib
```

Configure the connection:

```rust
// Use default cluster file (/etc/foundationdb/fdb.cluster)
let config = Config::new("my-app", "fdb://");

// Use a specific cluster file
let config = Config::new("my-app", "fdb:///path/to/fdb.cluster");
```

**Notes:**
- Suitable for globally-distributed, fault-tolerant deployments.
- All operations are ACID-compliant with serializable isolation.
- FoundationDB's transaction retry loop is used internally for conflict resolution.
- The FDB C client library must be installed before building or running with this feature.
- In-process broadcast channels are used for notification and event delivery.

## Choosing a Backend

| Scenario | Recommended Backend |
|----------|-------------------|
| Production, single region | PostgreSQL |
| Production, multi-region / distributed | CockroachDB or FoundationDB |
| Local development | SQLite or RocksDB |
| Integration tests | SQLite (`sqlite::memory:`) |
| High-throughput single-node | RocksDB |
| Existing CockroachDB infrastructure | CockroachDB |
| Existing FoundationDB infrastructure | FoundationDB |

## Connection URL Reference

| Backend | Example URL |
|---------|-------------|
| PostgreSQL | `postgres://user:pass@localhost:5432/mydb` |
| PostgreSQL (TLS) | `postgres://user:pass@host:5432/mydb?sslmode=require` |
| CockroachDB | `cockroachdb://root@localhost:26257/defaultdb?sslmode=disable` |
| SQLite (file) | `sqlite://./duradx.db` |
| SQLite (memory) | `sqlite::memory:` |
| RocksDB | `rocksdb:///var/lib/myapp/duradx` |
| FoundationDB (default cluster) | `fdb://` |
| FoundationDB (cluster file) | `fdb:///etc/foundationdb/fdb.cluster` |

## Schema and Migrations

All backends use the same logical schema. Migrations are embedded in the binary and run automatically on startup via `SystemDatabase::new()`.

- **PostgreSQL / CockroachDB** — SQL migrations run inside a transaction. Schema is created under the configured name (default: `duradx`).
- **SQLite** — SQL migrations run inside a transaction. Schema is a single `.db` file.
- **RocksDB** — Migrations create column families. Schema version is stored in a dedicated column family.
- **FoundationDB** — Migrations create key namespaces. Schema version is stored at a reserved key prefix.

The migration version is tracked in a `duradx_migrations` table (SQL backends) or equivalent key (key-value backends). Each migration runs exactly once.

## Related

- [Architecture](architecture.md) — checkpoint model and database schema design
- [Configuration](configuration.md) — backend selection via `database_url`, schema name, pool settings
- [CLI](cli.md) — `duradx migrate`, `duradx postgres start`, `duradx reset`
- [Error Handling](error-handling.md) — backend-specific error variants