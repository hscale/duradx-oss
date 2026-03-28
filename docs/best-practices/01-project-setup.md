# Project Setup

How to scaffold a Rust project that uses DuraDX as its workflow engine, pick the right database backend, and get a minimal application running.

## Recommended Project Structure

Use the standard Rust binary+library layout. The library crate holds your workflow definitions and business logic; the binary crate wires everything together and starts the runtime.

```
my-workflow-app/
├── Cargo.toml
├── .env                    # local dev env vars (not committed)
├── src/
│   ├── main.rs             # entrypoint: config, registration, launch
│   ├── lib.rs              # re-exports for tests and other binaries
│   ├── config.rs           # structured config loading
│   └── workflows/
│       ├── mod.rs           # pub mod declarations
│       ├── onboarding.rs    # example workflow
│       └── billing.rs       # example workflow
├── workflows/               # declarative YAML workflows (optional)
│   └── nightly-report.yaml
└── tests/
    └── integration.rs       # end-to-end tests using SQLite in-memory
```

Separating workflows into their own module keeps the binary crate thin and makes each workflow independently testable.

## Cargo.toml Setup

```toml
[package]
name = "my-workflow-app"
version = "0.1.0"
edition = "2021"

[[bin]]
name = "my-workflow-app"
path = "src/main.rs"

[lib]
name = "my_workflow_app"
path = "src/lib.rs"

[dependencies]
duradx = { version = "0.2", features = ["postgres", "sqlite"] }
tokio  = { version = "1", features = ["full"] }
serde  = { version = "1", features = ["derive"] }
serde_json = "1"
anyhow = "1"
tracing = "0.1"
tracing-subscriber = { version = "0.3", features = ["env-filter"] }
dotenvy = "0.15"

[dev-dependencies]
tokio-test = "0.4"
```

### Feature Flags

Enable only the backends you need. Each flag pulls in the corresponding driver code.

| Flag | When to enable |
|------|----------------|
| `postgres` (default) | Production deployments on PostgreSQL 14+ |
| `sqlite` | Local development, CI, integration tests |
| `cockroachdb` | Multi-region / globally distributed production |
| `rocksdb` | High-throughput single-node, embedded use cases |
| `foundationdb` | Globally distributed with existing FDB infrastructure |

A common pattern is to enable both `postgres` and `sqlite` so you can develop locally with SQLite and deploy to production with Postgres -- the backend is selected at runtime from the `database_url` scheme, not at compile time.

```toml
# Dev + production in one binary
duradx = { version = "0.2", features = ["postgres", "sqlite"] }
```

## Config Initialization

### Loading from Environment Variables

Use `dotenvy` to load a `.env` file, then build the `Config` struct from environment variables. Never hard-code connection strings.

```rust
// src/config.rs
use anyhow::{Context, Result};
use duradx::config::Config;
use duradx::security::ApiAuth;
use std::env;

pub struct AppConfig {
    pub duradx: Config,
    pub port: u16,
}

pub fn load() -> Result<AppConfig> {
    // Load .env if present (no error if missing)
    let _ = dotenvy::dotenv();

    let database_url = env::var("DATABASE_URL")
        .context("DATABASE_URL must be set")?;

    let app_name = env::var("APP_NAME")
        .unwrap_or_else(|_| "my-workflow-app".to_string());

    let mut config = Config::new(&app_name, &database_url);

    // Admin server
    config.admin_server = env::var("DURADX_ADMIN_SERVER")
        .map(|v| v == "true" || v == "1")
        .unwrap_or(false);

    config.admin_server_port = env::var("DURADX_ADMIN_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3001);

    // Executor identity (useful in multi-node deployments)
    config.executor_id = env::var("DURADX__VMID").ok();

    // Application version (optional -- defaults to binary hash)
    config.application_version = env::var("DURADX__APPVERSION").ok();

    // Recovery limits
    config.max_recovery_attempts = env::var("DURADX_MAX_RECOVERY")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(50);

    // API auth for the admin server
    config.api_auth = match env::var("DURADX_API_TOKEN") {
        Ok(token) if !token.is_empty() => ApiAuth::Bearer(token),
        _ => ApiAuth::None,
    };

    let port = env::var("PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8080);

    Ok(AppConfig {
        duradx: config,
        port,
    })
}
```

### Config Fields Reference

| Field | Default | Description |
|-------|---------|-------------|
| `admin_server` | `false` | Enable the built-in HTTP admin API |
| `admin_server_port` | `3001` | Port for the admin server |
| `executor_id` | `"local"` | Unique ID for this process; scopes workflow recovery |
| `application_version` | Binary SHA-256 hash | Scopes recovery to matching binary versions |
| `max_recovery_attempts` | `50` | Max recovery retries before dead-letter queue |
| `api_auth` | `ApiAuth::None` | Auth mode for admin API (`None`, `Bearer(token)`) |
| `database_schema` | `"duradx"` | Database schema / namespace for system tables |
| `enable_patching` | `false` | Enable `patch()` / `deprecate_patch()` operations |

Environment variables `DURADX__APPVERSION` and `DURADX__VMID` always override the corresponding config fields, regardless of what you set in code.

## Database Selection Guide

Pick your backend based on your deployment target. The workflow API is identical across all backends.

```
                     ┌─────────────────────┐
                     │  How are you        │
                     │  deploying?         │
                     └────────┬────────────┘
                              │
              ┌───────────────┼───────────────┐
              ▼               ▼               ▼
        Single machine   Single region    Multi-region
              │           (server)        (distributed)
              │               │               │
     ┌────────┴────────┐     │        ┌──────┴──────┐
     ▼                 ▼     ▼        ▼             ▼
  Embedded?      Dev/Test  Postgres  CockroachDB  FoundationDB
     │               │                (existing     (existing
     ▼               ▼                 cluster)      cluster)
  RocksDB        SQLite
  (high I/O)   (zero-config)
```

### Decision Summary

| Scenario | Backend | `database_url` |
|----------|---------|-----------------|
| Local development | SQLite | `sqlite://duradx-dev.db` |
| Unit / integration tests | SQLite (memory) | `sqlite::memory:` |
| CI pipeline | SQLite (memory) | `sqlite::memory:` |
| Single-region production | PostgreSQL | `postgres://user:pass@host:5432/db` |
| Multi-region production | CockroachDB | `cockroachdb://root@host:26257/db` |
| Embedded / edge device | RocksDB | `rocksdb:///var/lib/app/duradx` |
| Existing FDB cluster | FoundationDB | `fdb://` |

### Why SQLite for Development

SQLite requires zero setup. No Docker container, no background process, no credentials. Your workflow code behaves identically -- the same `Config::new` call, the same `DuradxContext::new`, the same `run_workflow`. When you are ready for production, change the `DATABASE_URL` environment variable to a Postgres connection string and redeploy.

```bash
# Local dev -- just works
DATABASE_URL=sqlite://duradx-dev.db cargo run

# Production -- same binary, different env var
DATABASE_URL=postgres://prod-user:secret@db.internal:5432/workflows cargo run
```

### When to Use CockroachDB

Choose CockroachDB when you need multi-region writes with automatic failover. Be aware that LISTEN/NOTIFY is not supported; DuraDX falls back to polling, which adds a small latency cost for notification delivery. If your workflows can tolerate 1-2 seconds of polling delay, CockroachDB is a strong choice for globally distributed systems.

### When to Use RocksDB

RocksDB is compiled from source (requires a C++ toolchain) and stores data in a local directory. It delivers high write throughput without any external process. Use it for embedded or edge deployments where a database server is not practical. It does not support multi-process access.

### When to Use FoundationDB

FoundationDB is a distributed, ACID key-value store. Choose it only if you already operate an FDB cluster. The C client library must be installed on every machine that runs your application. All DuraDX features are supported, with in-process broadcast channels replacing LISTEN/NOTIFY.

## Minimal Hello-World Application

A complete, runnable example that registers a workflow, launches the engine, runs the workflow, and shuts down cleanly.

```rust
// src/main.rs
use anyhow::Result;
use duradx::config::Config;
use duradx::context::DuradxContext;
use duradx::error::Result as DuradxResult;
use duradx::queue::WorkflowQueue;
use duradx::serialization;
use duradx::workflow::{WorkflowContext, WorkflowOption};
use serde::{Deserialize, Serialize};
use std::time::Duration;
use tracing::info;

// --- Workflow input/output types ---

#[derive(Debug, Serialize, Deserialize)]
struct GreetInput {
    name: String,
}

#[derive(Debug, Serialize, Deserialize)]
struct GreetOutput {
    message: String,
}

// --- Workflow function ---

async fn greet_workflow(ctx: WorkflowContext, input: GreetInput) -> DuradxResult<GreetOutput> {
    // Each step is checkpointed. If the process crashes and recovers,
    // completed steps are replayed from the database -- not re-executed.
    let greeting: String = ctx
        .run_as_step(None, |_| async move {
            Ok(format!("Hello, {}! Welcome aboard.", input.name))
        })
        .await?;

    info!(greeting = %greeting, "workflow produced greeting");

    Ok(GreetOutput { message: greeting })
}

// --- Entrypoint ---

#[tokio::main]
async fn main() -> Result<()> {
    // Initialize tracing (respects RUST_LOG env var)
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "info,duradx=debug".into()),
        )
        .init();

    // Load .env if present
    let _ = dotenvy::dotenv();

    // Build config from environment
    let database_url = std::env::var("DATABASE_URL")
        .unwrap_or_else(|_| "sqlite://duradx-dev.db".to_string());

    let mut config = Config::new("hello-duradx", &database_url);
    config.admin_server = true;
    config.admin_server_port = 3001;

    // Create the DuraDX context (connects to DB, runs migrations)
    let ctx = DuradxContext::new(config).await?;

    // Register a queue (optional -- workflows run on the internal queue by default)
    let default_queue = WorkflowQueue::new("default");
    ctx.register_queue(default_queue);

    // Register the workflow
    ctx.register_workflow("greet", greet_workflow, 3, Some("Greeting Workflow"));

    // Start background tasks (recovery, queue polling, scheduler)
    ctx.launch().await?;

    // Run the workflow
    let input = GreetInput {
        name: "Alice".to_string(),
    };
    let encoded_input = serialization::encode(&input)?;
    let handle = ctx
        .run_workflow("greet", Some(encoded_input), &[])
        .await?;

    // Wait for the result
    let result = handle.get_result(Default::default()).await?;
    info!(workflow_id = %handle.get_workflow_id(), result = ?result, "workflow completed");

    // Graceful shutdown
    ctx.shutdown_with_timeout(Duration::from_secs(10)).await;

    Ok(())
}
```

### Using the Typed API

If you prefer automatic serialization, use `run_workflow_typed` instead:

```rust
let handle = ctx
    .run_workflow_typed::<GreetInput, GreetOutput>("greet", input, &[])
    .await?;

let output: GreetOutput = handle.get_result(Default::default()).await?;
println!("Result: {}", output.message);
```

## Dev Environment Setup

### .env File

Create a `.env` file in your project root for local development. Add it to `.gitignore`.

```bash
# .env -- local development only
DATABASE_URL=sqlite://duradx-dev.db
RUST_LOG=info,duradx=debug,my_workflow_app=debug
APP_NAME=my-workflow-app

# Optional: enable admin API locally
DURADX_ADMIN_SERVER=true
DURADX_ADMIN_PORT=3001
```

### .gitignore Additions

```gitignore
# DuraDX local database
duradx-dev.db
duradx-dev.db-wal
duradx-dev.db-shm

# Environment secrets
.env
```

### RUST_LOG Configuration

DuraDX uses the `tracing` crate. Control verbosity with `RUST_LOG`:

```bash
# Minimal: only warnings and errors
RUST_LOG=warn cargo run

# Development: info for your app, debug for DuraDX internals
RUST_LOG=info,duradx=debug cargo run

# Trace-level: see every checkpoint, every DB query
RUST_LOG=trace cargo run

# Production: structured JSON output
RUST_LOG=info cargo run
```

For production, use JSON-formatted logs by configuring the tracing subscriber:

```rust
tracing_subscriber::fmt()
    .json()
    .with_env_filter(tracing_subscriber::EnvFilter::from_default_env())
    .init();
```

### Running Locally with PostgreSQL

If you want to develop against Postgres locally, DuraDX ships a CLI helper:

```bash
# Start a local Postgres container (port 5432, user: postgres, password: duradx)
duradx postgres start

# Point your app at it
DATABASE_URL=postgres://postgres:duradx@localhost:5432/postgres cargo run
```

### Running Tests with SQLite In-Memory

Use `sqlite::memory:` in tests for fast, isolated workflow execution with no disk I/O:

```rust
#[tokio::test]
async fn test_greet_workflow() -> anyhow::Result<()> {
    let config = duradx::config::Config::new("test", "sqlite::memory:");
    let ctx = duradx::context::DuradxContext::new(config).await?;

    ctx.register_workflow("greet", greet_workflow, 0, None);
    ctx.launch().await?;

    let input = GreetInput { name: "Test".into() };
    let handle = ctx
        .run_workflow_typed::<GreetInput, GreetOutput>("greet", input, &[])
        .await?;

    let output = handle.get_result(Default::default()).await?;
    assert!(output.message.contains("Test"));

    ctx.shutdown().await;
    Ok(())
}
```

## Next Steps

Once your project is scaffolded and running:

- [Workflow Patterns](02-workflow-patterns.md) -- learn sequential, saga, fan-out, DAG, and scheduled patterns
- [Error Handling](04-error-handling.md) -- retries, determinism rules, dead-letter queue
- [Configuration Reference](../configuration.md) -- all config fields and environment variable overrides
- [Backends Reference](../backends.md) -- full backend comparison and connection URL examples
