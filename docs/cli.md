# CLI

Reference for the `duradx` command-line tool in `duradx-rust`.

## Overview

The `duradx` CLI manages the full lifecycle of a DuraDX application: initializing projects, managing the local database instance, running migrations, starting the application, inspecting or controlling workflows, and performing database operations (export, import, backup, restore). All supported backends (PostgreSQL, CockroachDB, SQLite, RocksDB, FoundationDB) are accessible via the CLI using the appropriate `database_url` scheme.

## Installation

The CLI is built as a Rust binary from `src/bin/duradx.rs`. After building the project:

```
cargo install --path .
```

Or run directly:

```
cargo run --bin duradx -- <command>
```

## Global Options

| Option | Short | Env Var | Description |
|--------|-------|---------|-------------|
| `--db-url <URL>` | `-d` | `DURADX_DB_URL` | Database connection string. Scheme selects the backend (`postgres://`, `cockroachdb://`, `sqlite://`, `rocksdb://`, `fdb://`). Overrides config file. |
| `--config <PATH>` | `-c` | -- | Path to `duradx-config.yaml`. Default: `./duradx-config.yaml`. |
| `--schema <NAME>` | `-s` | -- | Database schema name. Default: `duradx`. |
| `--verbose` | `-v` | -- | Enable verbose logging output. |

Options are resolved in order: CLI flag > environment variable > config file > default.

## Configuration File

The CLI reads `duradx-config.yaml` (or the path specified by `--config`). Supported fields:

```
name: my-app
database_url: postgres://user:pass@localhost:5432/mydb
database:
  migrate:
    - migrations/
runtime_config:
  start:
    - cargo run --release
```

| Field | Description |
|-------|-------------|
| `name` | Application name. Used for `duradx init` scaffolding. |
| `database_url` | Database connection string. Scheme selects the backend. Supports `${ENV_VAR}` expansion. |
| `database.migrate` | List of migration directories to apply. |
| `runtime_config.start` | Command and arguments for `duradx start`. |

Environment variable expansion: any `${VAR}` or `$VAR` in the config file is replaced with the corresponding environment variable value at load time.

## Commands

### version

Print the duradx CLI version.

```
duradx version
```

Output includes the package version and the git commit hash (if available).

### init

Initialize a new duradx project.

```
duradx init [--name <project-name>]
```

| Option | Description |
|--------|-------------|
| `--name <name>` | Project directory name. Default: `duradx-app`. |

Creates a project directory with:

- `duradx-config.yaml` with default settings.
- `Cargo.toml` with the `duradx` dependency.
- `src/main.rs` with a minimal duradx application skeleton.
- `migrations/` directory for database migrations.

### start

Start the duradx application using the command from the config file.

```
duradx start
```

Reads `runtime_config.start` from the config file and executes it as a subprocess. If no start command is configured, prints an error.

### postgres

Manage a local PostgreSQL instance running in a Docker container.

```
duradx postgres start
duradx postgres stop
```

#### postgres start

Starts a PostgreSQL container using Docker with:

- Container name: `duradx-db`
- Image: `pgvector/pgvector:pg17-debian` (PostgreSQL 17 with pgvector extension)
- Port: `5432` (mapped to host)
- Data volume: `~/.duradx/pgdata` (persisted across restarts)
- Default credentials: `postgres` / `duradx`

The command waits for PostgreSQL to become ready (accepting connections) before returning. If the container already exists but is stopped, it restarts it.

#### postgres stop

Stops and removes the `duradx-db` container. The data volume (`~/.duradx/pgdata`) is preserved.

### migrate

Run database migrations.

```
duradx migrate [--app-role <role>]
```

| Option | Description |
|--------|-------------|
| `--app-role <role>` | PostgreSQL role to grant schema permissions to after migration. |

Behavior:

1. Connects to the database using the configured URL.
2. Creates the duradx system schema and tables if they do not exist.
3. Applies any pending SQL migrations from the directories listed in `database.migrate`.
4. If `--app-role` is specified, grants `USAGE` on the schema and appropriate permissions on all tables to the specified role.

Migrations are applied in alphabetical order by filename. Each migration file is executed in a transaction.

### reset

Drop and recreate the duradx system schema.

```
duradx reset [--yes]
```

| Option | Description |
|--------|-------------|
| `--yes` | Skip the confirmation prompt. |

This is a destructive operation. It drops the entire duradx system schema (all workflow state, checkpoints, events, streams, and queue data) and recreates it empty. Requires confirmation unless `--yes` is passed.

### workflow

Inspect and control workflows.

```
duradx workflow <action>
```

#### workflow list

List workflows with optional filters.

```
duradx workflow list [options]
```

| Option | Description |
|--------|-------------|
| `--limit <n>` | Maximum results. Default: 100. |
| `--offset <n>` | Pagination offset. |
| `--name <name>` | Filter by workflow name. |
| `--user <user>` | Filter by authenticated user. |
| `--status <status>` | Filter by status (PENDING, ENQUEUED, SUCCESS, ERROR, CANCELLED, MAX_RECOVERY_ATTEMPTS_EXCEEDED). |
| `--application-version <v>` | Filter by application version. |
| `--start-time <epoch_ms>` | Filter workflows created after this time. |
| `--end-time <epoch_ms>` | Filter workflows created before this time. |
| `--queue <name>` | Filter by queue name. |
| `--queues-only` | Only show workflows on a queue. |
| `--sort-desc` | Sort by creation time descending. |

Output: JSON array of workflow status objects printed to stdout.

Example:

```
duradx workflow list --status ERROR --limit 5 | jq .
```

#### workflow get

Get the full status of a single workflow.

```
duradx workflow get <workflow_id>
```

Output: JSON workflow status object.

Example:

```
duradx workflow get abc-123 | jq '.status'
```

#### workflow steps

List the step execution history for a workflow.

```
duradx workflow steps <workflow_id>
```

Output: JSON array of step info objects.

Example:

```
duradx workflow steps abc-123 | jq '.[] | {id: .function_id, name: .function_name, output: .output}'
```

#### workflow cancel

Cancel a running or enqueued workflow.

```
duradx workflow cancel <workflow_id>
```

Sets the workflow status to `CANCELLED`. If the workflow is running on an active executor, the cancellation token is signalled on that executor's side.

#### workflow resume

Resume a cancelled or dead-lettered workflow.

```
duradx workflow resume <workflow_id>
```

Re-enqueues the workflow on the internal queue. Only works for workflows in `CANCELLED` or `MAX_RECOVERY_ATTEMPTS_EXCEEDED` status.

#### workflow fork

Fork a workflow from a specific step.

```
duradx workflow fork <workflow_id> --step <n> [--application-version <v>] [--forked-workflow-id <id>]
```

| Option | Description |
|--------|-------------|
| `--step <n>` | Step index to fork from. Required. Steps before this index are copied from the original. |
| `--application-version <v>` | Override the application version for the forked workflow. |
| `--forked-workflow-id <id>` | Explicit ID for the new workflow. Auto-generated if omitted. |

Creates a new workflow that replays steps 0..n from the original's checkpoints and re-executes from step n onward.

### workflow run

Run a declarative workflow from a YAML or JSON definition file.

```
duradx workflow run --file <path> [--input <json>] [--wait]
```

| Option | Description |
|--------|-------------|
| `--file <path>` | Path to workflow definition file (YAML or JSON). |
| `--input <json>` | Input JSON string to pass to the workflow. |
| `--wait` | Wait for the workflow to complete before exiting. Default: true. |

### workflow validate

Validate a declarative workflow definition file without executing it.

```
duradx workflow validate --file <path>
```

Checks the workflow definition for structural errors and prints a validation result as JSON.

---

## db

Database management commands. All subcommands connect directly to the database and operate on the DuraDX system schema.

```
duradx db <subcommand>
```

These commands are the primary interface for database lifecycle management. The legacy top-level `duradx migrate` and `duradx reset` commands remain for backward compatibility and delegate to `duradx db migrate` and `duradx db reset` respectively.

### db migrate

Apply pending DuraDX system migrations.

```
duradx db migrate [--dry-run] [--target <version>] [--app-migrations <dir>] [--app-role <role>]
```

| Option | Description |
|--------|-------------|
| `--dry-run` | List pending migrations without applying them. Exits with code 2 if any are pending. |
| `--target <version>` | Migrate up to this version number only. |
| `--app-migrations <dir>` | Directory of user `.sql` files to apply after system migrations (sorted by filename). |
| `--app-role <role>` | Grant schema permissions to this PostgreSQL role after migration. |

Behavior:

1. Connects and creates the DuraDX system schema if it does not exist.
2. Applies all pending embedded system migrations in order.
3. Applies any `.sql` files from `--app-migrations` directory in filename order.
4. If `--app-role` is specified, grants `USAGE` on the schema and table permissions to the role.

Exit codes: `0` = success, `2` = dry-run with pending migrations found.

### db status

Show database status: backend type, schema version, table row counts, and disk size.

```
duradx db status [--json]
```

| Option | Description |
|--------|-------------|
| `--json` | Output as a JSON object instead of human-readable table. |

Example output:

```
backend:        postgres
schema:         duradx
schema_version: 13
tables:
  workflow_status              4,291 rows    1.2 MB
  operation_outputs           18,043 rows    8.7 MB
  notifications                    0 rows   16 KB
  workflow_events                  0 rows   16 KB
  workflow_inputs              4,291 rows    2.1 MB
  workflow_queue                 102 rows   64 KB
  workflow_stream                  0 rows   16 KB
  scheduler_state                  0 rows    8 KB
  application_versions             1 rows    8 KB
total size:     12.2 MB
```

### db export

Export DuraDX system tables to a file.

```
duradx db export --output <path> [--format <fmt>] [--table <name>] [--filter-status <status>] [--since <epoch_ms>]
```

| Option | Description |
|--------|-------------|
| `--output <path>` | Output file path. Use `-` for stdout. |
| `--format <fmt>` | Export format: `ndjson` (default), `json`, `csv`. |
| `--table <name>` | Export only this table (e.g. `workflow_status`). |
| `--filter-status <status>` | Export only workflows with this status (applies to `workflow_status` table). |
| `--since <epoch_ms>` | Export only records created after this Unix timestamp in milliseconds. |

**NDJSON format** (default): one JSON object per line. First line is the export header envelope. Each data line includes a `_table` field identifying the source table.

```
{"_duradx_export":{"duradx_version":"0.1.0","schema_version":13,"backend":"postgres","exported_at":1741651200000,"tables":["workflow_status",...]}}
{"_table":"workflow_status","workflow_uuid":"abc-123","status":"SUCCESS",...}
{"_table":"workflow_status","workflow_uuid":"def-456","status":"PENDING",...}
{"_table":"operation_outputs","workflow_uuid":"abc-123","function_id":"step-1","output":"..."}
```

**JSON format**: a single JSON document with a `header` key and one key per table containing an array of row objects.

**CSV format**: `--output` is treated as a directory prefix; one `.csv` file is written per table (e.g. `export/workflow_status.csv`).

Examples:

```
# Export all tables to NDJSON
duradx db export --output backup.ndjson

# Export to stdout and pipe to jq
duradx db export --output - | jq 'select(._table == "workflow_status") | .status'

# Export only failed workflows
duradx db export --output failed.ndjson --table workflow_status --filter-status ERROR

# Export recent data (last 24 hours)
duradx db export --output recent.ndjson --since $(date -d '24 hours ago' +%s000)
```

### db import

Import a DuraDX export file into the database.

```
duradx db import --input <path> [--conflict <strategy>] [--dry-run]
```

| Option | Description |
|--------|-------------|
| `--input <path>` | Path to export file (NDJSON format). |
| `--conflict <strategy>` | How to handle duplicate rows: `skip` (default), `replace`, `error`. |
| `--dry-run` | Validate the file and report what would be inserted without writing. Exits with code 2. |

Conflict strategies:

| Strategy | Behavior |
|----------|----------|
| `skip` | `INSERT ... ON CONFLICT DO NOTHING` — existing rows are preserved. |
| `replace` | `INSERT ... ON CONFLICT DO UPDATE` — existing rows are overwritten. |
| `error` | Plain `INSERT` — the command fails on any duplicate. |

Validation: the export header schema version must be less than or equal to the current database schema version. If not, run `duradx db migrate` first.

Progress is printed per table:

```
importing from 'backup.ndjson' (schema_version=13, backend=postgres, exported_at=1741651200000)
  workflow_status: 4,291 rows inserted
  operation_outputs: 18,043 rows inserted
import complete: 22,334 rows across 2 tables
```

Exit codes: `0` = success, `2` = dry-run.

### db backup

Create a full backup of the DuraDX database.

```
duradx db backup --output <path> [--compress]
```

| Option | Description |
|--------|-------------|
| `--output <path>` | Output path. For PostgreSQL: file path (`.dump` extension added). For RocksDB: directory path. |
| `--compress` | Compress the output with gzip (PostgreSQL and SQLite). |

Backend behavior:

| Backend | Tool | Output |
|---------|------|--------|
| PostgreSQL | `pg_dump -Fc` | `<path>.dump` (custom format) |
| CockroachDB | `pg_dump` | `<path>.dump` |
| SQLite | `PRAGMA wal_checkpoint` + file copy | `<path>.db` |
| RocksDB | `rocksdb::backup::BackupEngine` | directory at `<path>` |
| FoundationDB | prints manual `fdbbackup` instructions | — |

PostgreSQL and CockroachDB require `pg_dump` on the system `PATH`. If not found, the command fails with a clear error message.

Examples:

```
# Backup PostgreSQL
duradx db backup --output /data/backups/duradx-2026-03-11

# Compressed backup
duradx db backup --output /data/backups/duradx-2026-03-11 --compress
```

### db restore

Restore a DuraDX database from a backup.

```
duradx db restore --input <path> [--yes]
```

| Option | Description |
|--------|-------------|
| `--input <path>` | Backup file or directory to restore from. |
| `--yes` | Skip the confirmation prompt. |

Always prompts for confirmation unless `--yes` is passed, as this operation overwrites all existing data.

Backend behavior:

| Backend | Tool | Input |
|---------|------|-------|
| PostgreSQL | `pg_restore` (`.dump`) or `psql` (`.sql`) | backup file |
| CockroachDB | `psql` | `.sql` file |
| SQLite | file copy | `.db` backup file |
| RocksDB | `BackupEngine::restore_from_latest_backup` | backup directory |
| FoundationDB | prints manual `fdbrestore` instructions | — |

Compressed `.gz` files must be decompressed before restoring: `gunzip backup.dump.gz`.

### db seed

Load a seed data file into the database.

```
duradx db seed --file <path> [--reset] [--strict]
```

| Option | Description |
|--------|-------------|
| `--file <path>` | Seed file path (NDJSON or JSON export format). |
| `--reset` | Drop and re-migrate the schema before seeding (clean slate). |
| `--strict` | Abort on first import error instead of skipping. |

`db seed` is a thin wrapper around `db import` with `--conflict skip` as the default. Use it for loading fixtures into development or staging environments.

Example:

```
# Seed a fresh development database
duradx db seed --file fixtures/seed.ndjson --reset
```

### db drop

Drop all DuraDX schema objects (tables, triggers, functions).

```
duradx db drop [--yes]
```

| Option | Description |
|--------|-------------|
| `--yes` | Skip the confirmation prompt. |

Equivalent to `duradx reset`. All workflow data, checkpoints, events, streams, and queue entries are deleted. The schema itself is removed. Use `duradx db migrate` afterward to recreate it.

### db reset

Drop and re-migrate the DuraDX schema in one step.

```
duradx db reset [--yes]
```

| Option | Description |
|--------|-------------|
| `--yes` | Skip the confirmation prompt. |

Equivalent to `duradx db drop --yes && duradx db migrate`. Useful for wiping a development database to a clean state.

---

## Output Format

All `workflow` subcommands output JSON to stdout. Use `jq` or similar tools for filtering:

```
# Count pending workflows
duradx workflow list --status PENDING | jq length

# Get the output of a specific workflow
duradx workflow get wf-123 | jq -r '.output'

# Find the last successful step in a failed workflow
duradx workflow steps wf-123 | jq '[.[] | select(.output != null)] | last | .function_id'
```

## Exit Codes

| Code | Meaning |
|------|---------|
| 0 | Success. |
| 1 | General error (invalid arguments, connection failure, operation failed). |
| 2 | Dry-run mode: the command would have made changes but did not (used by `db migrate --dry-run` and `db import --dry-run`). |

## Patterns

### Local Development Setup

```
duradx init --name my-project
cd my-project
duradx postgres start
duradx db migrate
duradx start
```

### CI/CD Pipeline

```
duradx db migrate --app-role app_user
cargo test
```

### Seed a Development Database

```
duradx db seed --file fixtures/seed.ndjson --reset
```

### Export and Import Between Environments

```
# Export from production (filtered to last 7 days)
duradx db export --output prod-export.ndjson \
  --since $(date -d '7 days ago' +%s000) \
  --db-url "$PROD_DATABASE_URL"

# Import into staging (skip conflicts)
duradx db import --input prod-export.ndjson \
  --conflict skip \
  --db-url "$STAGING_DATABASE_URL"
```

### Scheduled Backup

```
# Add to cron: daily backup at 02:00
0 2 * * * duradx db backup \
  --output /data/backups/duradx-$(date +%Y-%m-%d) \
  --compress \
  --db-url "$DURADX_DATABASE_URL"
```

### Restore from Backup

```
# PostgreSQL custom-format backup
duradx db restore --input /data/backups/duradx-2026-03-11.dump --yes

# SQLite backup
duradx db restore --input /data/backups/duradx-2026-03-11.db --yes
```

### Check Database Health Before Deployment

```
duradx db status --json | jq '{schema_version, tables: [.tables[] | {name, row_count}]}'
```

### Preview Pending Migrations

```
duradx db migrate --dry-run
# exits 2 if migrations are pending, 0 if up to date
```

### Operational Debugging

```
# Find recent failures
duradx workflow list --status ERROR --sort-desc --limit 10

# Inspect a failed workflow
duradx workflow get $WF_ID
duradx workflow steps $WF_ID

# Fork from the last good step
LAST_STEP=$(duradx workflow steps $WF_ID | jq '[.[] | select(.output != null)] | last | .function_id')
duradx workflow fork $WF_ID --step $((LAST_STEP + 1))
```

### Bulk Resume Dead-Lettered Workflows

```
duradx workflow list --status MAX_RECOVERY_ATTEMPTS_EXCEEDED | \
  jq -r '.[].id' | \
  xargs -I{} duradx workflow resume {}
```

### Reset Development Database

```
duradx postgres stop
rm -rf ~/.duradx/pgdata
duradx postgres start
duradx db migrate
```

Or without removing data:

```
duradx db reset --yes
```

## Restrictions

- The CLI connects directly to the database using the configured URL. The backend is selected from the URL scheme.
- `duradx postgres start/stop` requires Docker and manages a local PostgreSQL container only. For SQLite and RocksDB, no server management is needed — they are embedded.
- For FoundationDB, the FDB cluster must be running and the `libfdb_c` system library must be installed before using the CLI with `fdb://` URLs.
- `duradx start` runs the configured command as a subprocess. It does not manage process lifecycle (no restart-on-crash, no daemonization).
- Migrations are plain SQL files. There is no rollback mechanism built into the CLI — use separate down-migration files if needed.
- The CLI does not support TLS configuration for PostgreSQL connections via flags. Use the connection string (e.g. `?sslmode=require`) for TLS settings.
- `duradx db backup` and `duradx db restore` for PostgreSQL require `pg_dump` and `pg_restore` (or `psql`) on the system PATH. Install the PostgreSQL client package for your OS.
- `duradx db backup` for RocksDB is only available when the binary is built with `--features rocksdb`.
- `duradx db export` uses `row_to_json()` which is a PostgreSQL-specific function. For SQLite and KV backends, export queries use the backend's own row serialization.
- Compressed backups (`.dump.gz`) must be decompressed with `gunzip` before restoring with `duradx db restore`.

## Related

- [Backends](backends.md) — backend comparison, URL schemes, and setup guides
- [Configuration](configuration.md) — config file format and all runtime settings
- [Workflows](workflows.md) — workflow status types and step info fields
- [Recovery](recovery.md) — cancel, resume, and fork semantics
- [Admin API](admin-api.md) — HTTP-based alternative for workflow management
- [Client](client.md) — programmatic Rust client for the same operations