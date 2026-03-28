# Configuration

Reference for all configuration options in DuraDX. Configuration is provided through the `Config` struct, which is validated and finalized into a `ProcessedConfig` via `config.process()`.

## Config Struct

Create a `Config` with the two required fields, then customize optional fields before calling `process()`:

```rust
// PostgreSQL (default)
let mut config = Config::new("my-app", "postgres://postgres:password@localhost:5432/mydb");

// SQLite (embedded, zero-config)
let mut config = Config::new("my-app", "sqlite://duradx.db");

// RocksDB (embedded key-value)
let mut config = Config::new("my-app", "rocksdb:///var/lib/myapp/duradx");

// CockroachDB
let mut config = Config::new("my-app", "cockroachdb://root@localhost:26257/defaultdb?sslmode=disable");

// FoundationDB
let mut config = Config::new("my-app", "fdb://");

config.admin_server = true;
config.admin_server_port = 3001;
config.enable_patching = false;

let processed = config.process()?;
```

The backend is selected automatically from the `database_url` scheme. See [Backends](backends.md) for a full comparison.

## Field Reference

| Field | Type | Default | Description |
|-------|------|---------|-------------|
| `app_name` | `String` | **(required)** | Application name for identification. Used in logging and executor registration. |
| `database_url` | `String` | **(required)** | Database connection string. The URL scheme selects the backend: `postgres://`, `cockroachdb://`, `sqlite://`, `rocksdb://`, `fdb://`. Either this or `system_db_pool` must be provided. |
| `system_db_pool` | `Option<PgPool>` | `None` | Pre-built sqlx connection pool (PostgreSQL / CockroachDB / SQLite only). Takes precedence over `database_url` if both are set. Useful when your application already manages its own pool. |
| `database_schema` | `String` | `"duradx"` | Schema / namespace name for all system tables. Used as the SQL schema name (PostgreSQL, CockroachDB, SQLite) or key namespace prefix (RocksDB, FoundationDB). |
| `admin_server` | `bool` | `false` | Enable the HTTP admin server on startup. |
| `admin_server_port` | `u16` | `3001` | Port for the admin HTTP server. Only used when `admin_server` is `true`. |
| `conductor_url` | `Option<String>` | `None` | URL for the DuraDX Conductor WebSocket service. If set, a persistent WebSocket connection is established on launch. |
| `conductor_api_key` | `Option<String>` | `None` | API key for authenticating with the Conductor service. |
| `application_version` | `Option<String>` | `None` (auto-computed) | Application version tag. Used to scope workflow recovery -- only workflows matching the current version are recovered. See [Version Resolution](#version-resolution). |
| `executor_id` | `Option<String>` | `None` (defaults to `"local"`) | Unique identifier for this executor process. Used to scope recovery scans. See [Executor Identity](#executor-identity). |
| `enable_patching` | `bool` | `false` | Enable the patching system for `patch()` and `deprecate_patch()` operations. When enabled and no explicit version is set, the application version is set to `PATCHING_ENABLED`. |
| `max_recovery_attempts` | `i32` | `50` | Maximum number of times a workflow can be recovered before it is moved to the dead-letter queue (`MAX_RECOVERY_ATTEMPTS_EXCEEDED` status). |
| `api_auth` | `ApiAuth` | `ApiAuth::None` | API authentication mode for the admin server. Variants: `None` (no auth), `Bearer(String)` (static bearer token), or a custom auth implementation. See [Security](security.md). |
| `shard_count` | `Option<usize>` | `None` | Total number of shards for partitioned deployments. When set, workflows are assigned to shards and each instance only processes its own shard. |
| `shard_id` | `Option<usize>` | `None` | The shard owned by this instance. Must be less than `shard_count` when both are set. Only workflows assigned to this shard are recovered and executed. |

## Environment Variable Overrides

Certain fields can be overridden by environment variables. Environment variables take precedence over values set in the `Config` struct.

| Environment Variable | Overrides | Description |
|---------------------|-----------|-------------|
| `DURADX__APPVERSION` | `application_version` | If set and non-empty, used as the application version regardless of the `Config` value. |
| `DURADX__VMID` | `executor_id` | If set and non-empty, used as the executor ID regardless of the `Config` value. |

## ProcessedConfig

Calling `config.process()` validates the configuration and returns a `ProcessedConfig` with all fields resolved:

- Empty `database_schema` is replaced with `"duradx"`.
- Zero `admin_server_port` is replaced with `3001`.
- `application_version` is resolved through the [version resolution](#version-resolution) chain.
- `executor_id` is resolved through the [executor identity](#executor-identity) chain.
- Non-positive `max_recovery_attempts` is replaced with `50`.

`process()` returns `Err(DuradxError::Initialization)` if:

- Both `database_url` and `system_db_pool` are empty/None.
- `app_name` is empty.
- The `database_url` scheme requires a feature flag that is not enabled (e.g. `rocksdb://` without `features = ["rocksdb"]`).

## Version Resolution

The application version is resolved in this priority order:

1. `DURADX__APPVERSION` environment variable (if set and non-empty).
2. `Config.application_version` (if `Some` and non-empty).
3. `"PATCHING_ENABLED"` (if `Config.enable_patching` is `true`).
4. SHA-256 hash of the current binary (computed at startup). Falls back to `"unknown"` if the binary cannot be read.

The application version is stored in `workflow_status` for every workflow execution. On recovery, only workflows matching the current version are recovered. This prevents a new binary from replaying workflows started by an incompatible older version.

## Executor Identity

The executor ID is resolved in this priority order:

1. `DURADX__VMID` environment variable (if set and non-empty).
2. `Config.executor_id` (if `Some` and non-empty).
3. `"local"` (default).

The executor ID is recorded in `workflow_status` and used to scope recovery scans. Only workflows that were running on this executor are recovered on startup.

## CLI Configuration File

When using the `duradx` CLI tool, configuration can also be loaded from a YAML file (`duradx-config.yaml` by default, or specified with `--config`). The CLI config file supports:

```yaml
name: my-app
database_url: postgres://postgres:password@localhost:5432/mydb
database:
  migrate:
    - ./migrations
runtime_config:
  start:
    - cargo run --release
```

The CLI config file supports environment variable expansion using `${VAR_NAME}` syntax. The `database_url` field can also reference `${PGPASSWORD}` and other standard PostgreSQL environment variables.

See the [CLI reference](cli.md) for details on CLI-specific configuration.

## Database Schema

The `database_schema` field controls the namespace for all DuraDX system tables. Its effect depends on the active backend:

- **PostgreSQL / CockroachDB** — a PostgreSQL schema (e.g. `CREATE SCHEMA duradx`). All tables are created under this schema. Created automatically if it does not exist.
- **SQLite** — used as a table name prefix (e.g. `duradx_workflow_status`).
- **RocksDB** — used as a column family name prefix.
- **FoundationDB** — used as a key namespace prefix for all stored keys.

To use a custom schema name:

```rust
let mut config = Config::new("my-app", "postgres://localhost/mydb");
config.database_schema = "my_custom_schema".to_string();
```

The schema name is sanitized when used in SQL statements to prevent injection. Migrations run automatically on startup.

## Providing a Pre-built Pool

If your application already manages a sqlx `PgPool`, you can pass it directly (PostgreSQL, CockroachDB, and SQLite only):

```rust
let pool: sqlx::PgPool = sqlx::PgPool::connect("postgres://localhost/mydb").await?;

let mut config = Config::new("my-app", "");
config.system_db_pool = Some(pool);

let processed = config.process()?;
```

When `system_db_pool` is provided, `database_url` is ignored for connection purposes (but must still be set to a non-empty value, or `system_db_pool` must be `Some`). For RocksDB and FoundationDB, always use `database_url` — there is no pool to inject.

## Related

- [Backends](backends.md) — backend comparison, URL schemes, setup guides, and feature matrix
- [Architecture](architecture.md) — system design and database schema overview
- [CLI](cli.md) — CLI configuration file format and commands
- [Recovery](recovery.md) — how application version and executor ID affect recovery
- [Error Handling](error-handling.md) — `DuradxError::Initialization` for config validation errors