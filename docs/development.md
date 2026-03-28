# Development

Local development setup for DuraDX — server binary, console UI, and integration tests.

## Requirements

| Tool | Version | Notes |
|------|---------|-------|
| Rust | 1.75+ stable | `rustup update stable` |
| Node.js | 20+ | For console dev server |
| pnpm | 9+ | `npm install -g pnpm` |
| PostgreSQL | 14+ | Or use SQLite for zero-config local dev |

## Repository Layout

```
duradx/
  src/                  Rust library source
  duradx-console/       SvelteKit console UI
  tests/                Integration tests (require Postgres)
  examples/             Example Rust apps using duradx
  operations/duradx/    Deploy scripts and PM2 config
  docs/                 This documentation
```

## Backend (Rust)

### Run Locally

The `dev_server` binary in `src/bin/dev_server.rs` is the runnable server entry point.

```bash
# PostgreSQL backend (default)
DURADX_DATABASE_URL=postgres://postgres:password@localhost:5432/duradx_dev \
DURADX_ADMIN_PORT=8034 \
RUST_LOG=debug \
cargo run --bin dev_server

# SQLite backend (zero-config, no Postgres needed)
DURADX_DATABASE_URL=sqlite://duradx-dev.db \
DURADX_ADMIN_PORT=8034 \
RUST_LOG=debug \
cargo run --bin dev_server --features sqlite
```

On startup the server:
1. Connects to the database.
2. Runs embedded migrations automatically (creates `duradx` schema and all tables).
3. Starts the admin HTTP server on `DURADX_ADMIN_PORT`.
4. Registers example workflows (if any are wired in `dev_server.rs`).

### Feature Flags

| Feature | Enables | Default |
|---------|---------|---------|
| `postgres` | PostgreSQL + CockroachDB backend | yes |
| `sqlite` | SQLite backend | no |
| `rocksdb` | RocksDB backend | no |
| `foundationdb` | FoundationDB backend | no |

Enable multiple backends in the same binary:

```bash
cargo build --features "postgres,sqlite"
```

### Build for Production (Linux)

Cross-compile from macOS to Linux x86_64:

```bash
rustup target add x86_64-unknown-linux-gnu
cargo build --release --target x86_64-unknown-linux-gnu --bin dev_server
# Output: target/x86_64-unknown-linux-gnu/release/dev_server
```

The `openssl` dependency uses `features = ["vendored"]` — no system OpenSSL needed on the build machine.

### CLI Tool

```bash
# Database migration
cargo run --bin duradx -- migrate --database-url postgres://localhost/mydb

# Workflow inspection
cargo run --bin duradx -- workflow list
cargo run --bin duradx -- workflow get <id>
cargo run --bin duradx -- workflow cancel <id>
```

See [CLI reference](cli.md) for the full command list.

### Type Check

```bash
cargo check
cargo check --features sqlite
cargo check --features "postgres,sqlite,rocksdb"
```

### Clippy

```bash
cargo clippy -- -D warnings
```

## Console (SvelteKit)

The console is a fully static SvelteKit app. It talks to the DuraDX admin server API directly from the browser.

### Dev Server

```bash
cd duradx-console
pnpm install
pnpm dev
# Dev server: http://localhost:5173
# Proxies API calls to http://localhost:8034 by default
```

The dev server proxies requests to `VITE_API_ENDPOINT` (default `http://localhost:8034`). Your DuraDX backend must be running with `DURADX_ADMIN_PORT=8034`.

### Environment Variables

| Variable | Default | Description |
|----------|---------|-------------|
| `VITE_API_ENDPOINT` | `http://localhost:8034` | DuraDX admin server URL |

Set at build time to bake in a URL, or override at runtime via Settings in the UI.

### Build for Production

```bash
cd duradx-console
pnpm install --frozen-lockfile
VITE_API_ENDPOINT=https://your-domain.example.com/api pnpm build
# Output: duradx-console/build/
```

The build output is a static site. Serve it from any static file host (nginx, Cloudflare Pages, S3, etc.).

### Type Check

```bash
cd duradx-console
pnpm check
```

### Preview Production Build

```bash
cd duradx-console
pnpm build && pnpm preview
# Preview at http://localhost:4173
```

## Integration Tests

Integration tests require a live PostgreSQL instance. They skip automatically if `DURADX_TEST_DATABASE_URL` is not set.

```bash
# Run all tests (skips integration tests if no DB)
cargo test

# Run integration tests with a local Postgres
DURADX_TEST_DATABASE_URL=postgres://postgres:password@localhost:5432/duradx_test \
cargo test

# Run a specific test
DURADX_TEST_DATABASE_URL=postgres://localhost/duradx_test \
cargo test test_workflow_basic
```

Tests use a fresh schema per run. The test database is created and migrated automatically.

## Local PostgreSQL (Docker)

Quickest way to get a local Postgres:

```bash
docker run -d \
  --name duradx-postgres \
  -e POSTGRES_PASSWORD=password \
  -e POSTGRES_DB=duradx_dev \
  -p 5432:5432 \
  postgres:16

# Verify
psql postgres://postgres:password@localhost:5432/duradx_dev -c '\dt duradx.*'
```

## SQLite (Zero-Config Local Dev)

For local development without any database server:

```bash
DURADX_DATABASE_URL=sqlite://duradx-dev.db \
DURADX_ADMIN_PORT=8034 \
RUST_LOG=debug \
cargo run --bin dev_server --features sqlite
```

The `.db` file is created automatically. Delete it to reset state.

## Example App

A minimal example app is in `examples/example-app.rs`. Run it against a local database:

```bash
DURADX_DATABASE_URL=postgres://postgres:password@localhost:5432/duradx_dev \
cargo run --example example-app
```

## Verify the Admin API

With the server running locally on port 8034:

```bash
# Health check
curl http://localhost:8034/duradx-healthz

# List workflows
curl -X POST http://localhost:8034/workflows \
  -H 'Content-Type: application/json' \
  -d '{"limit": 10}'

# Queue metadata
curl http://localhost:8034/duradx-workflow-queues-metadata
```

## Environment Variable Reference

| Variable | Purpose |
|----------|---------|
| `DURADX_DATABASE_URL` | Database connection string (selects backend from URL scheme) |
| `DURADX_TEST_DATABASE_URL` | PostgreSQL URL for integration tests |
| `DURADX_ADMIN_PORT` | Admin HTTP server port (default: `3001`) |
| `DURADX__APPVERSION` | Override application version tag |
| `DURADX__VMID` | Override executor VM identifier |
| `RUST_LOG` | Log verbosity: `trace`, `debug`, `info`, `warn`, `error` |

## Dependency Management

```bash
# Add a Rust crate
cargo add <crate-name>

# Add a dev dependency
cargo add --dev <crate-name>

# Add an optional feature-gated crate
cargo add <crate-name> --optional

# Add a JS package to console
cd duradx-console && pnpm add <package>
```

Always use the package manager commands — do not manually edit `Cargo.toml` or `package.json`.

## Related

- [Backends](backends.md) — backend comparison, setup guides, URL schemes
- [Configuration](configuration.md) — all Config fields and environment variables
- [Deployment](deployment.md) — production deployment guide
- [Admin API](admin-api.md) — admin HTTP endpoint reference
- [CLI](cli.md) — CLI tool reference
- [Error Handling](error-handling.md) — error types and troubleshooting