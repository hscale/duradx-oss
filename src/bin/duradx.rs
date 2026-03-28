// duradx CLI binary.
//
// Provides subcommands for managing duradx applications:
//   duradx init [project-name]
//   duradx start
//   duradx postgres start / stop
//   duradx migrate
//   duradx reset
//   duradx workflow list / get / steps / cancel / resume / fork
//   duradx db migrate / status / export / import / backup / restore / seed / drop / reset
//   duradx version

use clap::{Parser, Subcommand};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::str::FromStr;

use duradx::declarative::{DeclarativeWorkflowEngine, load_file};

// ---------------------------------------------------------------------------
// CLI structure
// ---------------------------------------------------------------------------

#[derive(Parser)]
#[command(
    name = "duradx",
    about = "duradx CLI — manage duradx workflows and infrastructure",
    version
)]
struct Cli {
    /// PostgreSQL database URL (overrides config file and env var)
    #[arg(short = 'D', long)]
    db_url: Option<String>,

    /// Path to duradx-config.yaml (default: ./duradx-config.yaml)
    #[arg(long)]
    config: Option<String>,

    /// Database schema name (default: duradx)
    #[arg(long, default_value = "duradx")]
    schema: String,

    /// Enable verbose (DEBUG) logging
    #[arg(long)]
    verbose: bool,

    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Show version information
    Version,
    /// Initialize a new duradx application from a template
    Init {
        /// Project name (default: duradx-rust-starter)
        name: Option<String>,
    },
    /// Start your duradx application using the start commands in duradx-config.yaml
    Start,
    /// Manage local Postgres database with Docker
    Postgres {
        #[command(subcommand)]
        action: PostgresAction,
    },
    /// Create/migrate duradx system tables
    Migrate {
        /// Grant duradx schema permissions to this database role
        #[arg(short = 'r', long)]
        app_role: Option<String>,
    },
    /// Reset the duradx system database (drops and recreates schema)
    Reset {
        /// Skip the confirmation prompt
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Manage duradx workflows
    Workflow {
        #[command(subcommand)]
        action: WorkflowAction,
    },
    /// Database management: migrate, status, export, import, backup, restore, seed, drop, reset
    Db {
        #[command(subcommand)]
        action: DbAction,
    },
}

#[derive(Subcommand)]
enum DbAction {
    /// Apply pending DuraDX system migrations
    Migrate {
        /// Print pending migrations without applying them (exit 2 if any pending)
        #[arg(long)]
        dry_run: bool,
        /// Migrate to a specific version number (up or down)
        #[arg(long)]
        target: Option<i64>,
        /// Directory of user-provided SQL migration files to apply after system migrations
        #[arg(long)]
        app_migrations: Option<String>,
        /// Grant schema permissions to this database role after migration
        #[arg(short = 'r', long)]
        app_role: Option<String>,
    },
    /// Show database status: backend, schema version, table row counts, disk size
    Status {
        /// Output as JSON
        #[arg(long)]
        json: bool,
    },
    /// Export DuraDX system tables to a file
    Export {
        /// Output file path (use '-' for stdout)
        #[arg(short, long)]
        output: String,
        /// Export format: ndjson (default), json, csv
        #[arg(short, long, default_value = "ndjson")]
        format: String,
        /// Export only this table (e.g. workflow_status)
        #[arg(long)]
        table: Option<String>,
        /// Export only workflows with this status (e.g. SUCCESS)
        #[arg(long)]
        filter_status: Option<String>,
        /// Export only records created after this Unix timestamp (ms)
        #[arg(long)]
        since: Option<i64>,
    },
    /// Import a DuraDX export file into the database
    Import {
        /// Input file path
        #[arg(short, long)]
        input: String,
        /// Conflict strategy: skip (default), replace, error
        #[arg(long, default_value = "skip")]
        conflict: String,
        /// Validate and report what would be inserted without writing
        #[arg(long)]
        dry_run: bool,
    },
    /// Create a full backup of the DuraDX database
    Backup {
        /// Output path (file for SQL/SQLite, directory for RocksDB)
        #[arg(short, long)]
        output: String,
        /// Compress the output with gzip
        #[arg(long)]
        compress: bool,
    },
    /// Restore a DuraDX database backup
    Restore {
        /// Input backup path
        #[arg(short, long)]
        input: String,
        /// Skip the confirmation prompt
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Load a seed file into the database (import with optional reset)
    Seed {
        /// Path to seed file (JSON or NDJSON export format)
        #[arg(short, long)]
        file: String,
        /// Drop and re-migrate before seeding
        #[arg(long)]
        reset: bool,
        /// Abort on first import error
        #[arg(long)]
        strict: bool,
    },
    /// Drop all DuraDX schema objects (tables, triggers, functions)
    Drop {
        /// Skip the confirmation prompt
        #[arg(short = 'y', long)]
        yes: bool,
    },
    /// Drop and re-migrate the DuraDX schema (clean slate)
    Reset {
        /// Skip the confirmation prompt
        #[arg(short = 'y', long)]
        yes: bool,
    },
}

/// Export output format.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ExportFormat {
    Ndjson,
    Json,
    Csv,
}

impl FromStr for ExportFormat {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> anyhow::Result<Self> {
        match s.to_lowercase().as_str() {
            "ndjson" => Ok(Self::Ndjson),
            "json" => Ok(Self::Json),
            "csv" => Ok(Self::Csv),
            other => Err(anyhow::anyhow!("unknown format '{}': use ndjson, json, or csv", other)),
        }
    }
}

/// Conflict strategy for import.
#[derive(Debug, Clone, PartialEq, Eq)]
enum ConflictStrategy {
    Skip,
    Replace,
    Error,
}

impl FromStr for ConflictStrategy {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> anyhow::Result<Self> {
        match s.to_lowercase().as_str() {
            "skip" => Ok(Self::Skip),
            "replace" => Ok(Self::Replace),
            "error" => Ok(Self::Error),
            other => Err(anyhow::anyhow!("unknown conflict strategy '{}': use skip, replace, or error", other)),
        }
    }
}

/// Export file header — first line of every NDJSON export.
#[derive(Debug, Serialize, Deserialize)]
struct ExportHeader {
    duradx_version: String,
    schema_version: i64,
    backend: String,
    exported_at: i64,
    tables: Vec<String>,
}

/// Per-table info for db status.
#[derive(Debug, Serialize, Deserialize)]
struct TableInfo {
    name: String,
    row_count: i64,
    size_bytes: Option<i64>,
}

/// Overall status report for db status.
#[derive(Debug, Serialize, Deserialize)]
struct StatusReport {
    backend: String,
    schema: String,
    schema_version: i64,
    tables: Vec<TableInfo>,
    disk_size_bytes: Option<u64>,
}

#[derive(Subcommand)]
enum PostgresAction {
    /// Start a local Postgres database in Docker
    Start,
    /// Stop the local Postgres database
    Stop,
}

#[derive(Subcommand)]
enum WorkflowAction {
    /// List workflows
    List {
        #[arg(short, long, default_value_t = 10)]
        limit: i32,
        #[arg(short, long, default_value_t = 0)]
        offset: i32,
        #[arg(short, long)]
        name: Option<String>,
        #[arg(short = 'u', long)]
        user: Option<String>,
        #[arg(
            short = 'S',
            long,
            help = "PENDING|SUCCESS|ERROR|ENQUEUED|CANCELLED|MAX_RECOVERY_ATTEMPTS_EXCEEDED"
        )]
        status: Option<String>,
        #[arg(short = 'v', long)]
        application_version: Option<String>,
        #[arg(short = 's', long, help = "ISO 8601 timestamp")]
        start_time: Option<String>,
        #[arg(short = 'e', long, help = "ISO 8601 timestamp")]
        end_time: Option<String>,
        #[arg(short = 'q', long)]
        queue: Option<String>,
        #[arg(short = 'Q', long)]
        queues_only: bool,
        #[arg(short = 'd', long)]
        sort_desc: bool,
    },
    /// Get status of a single workflow
    Get { workflow_id: String },
    /// List steps of a workflow
    Steps { workflow_id: String },
    /// Cancel a workflow
    Cancel { workflow_id: String },
    /// Resume a cancelled workflow
    Resume { workflow_id: String },
    /// Fork a workflow from the beginning or a specific step
    Fork {
        workflow_id: String,
        #[arg(short = 's', long, default_value_t = 1)]
        step: i32,
        #[arg(short = 'a', long)]
        application_version: Option<String>,
        #[arg(short = 'f', long)]
        forked_workflow_id: Option<String>,
    },
    /// Run a declarative workflow from YAML/JSON file
    Run {
        /// Path to workflow definition file (YAML or JSON)
        #[arg(short, long)]
        file: String,
        /// Input JSON string
        #[arg(short, long)]
        input: Option<String>,
        /// Wait for workflow completion
        #[arg(short, long, default_value_t = true)]
        wait: bool,
    },
    /// Validate a declarative workflow file without executing
    Validate {
        /// Path to workflow definition file (YAML or JSON)
        #[arg(short, long)]
        file: String,
    },
}

// ---------------------------------------------------------------------------
// Config file (duradx-config.yaml)
// ---------------------------------------------------------------------------

#[derive(Deserialize, Default)]
struct CliConfig {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    database_url: Option<String>,
    #[serde(default)]
    database: Option<DatabaseConfig>,
    #[serde(default, rename = "runtimeConfig")]
    runtime_config: Option<RuntimeCfg>,
}

#[derive(Deserialize, Default)]
struct DatabaseConfig {
    #[serde(default)]
    migrate: Option<Vec<String>>,
}

#[derive(Deserialize, Default)]
struct RuntimeCfg {
    #[serde(default)]
    start: Option<Vec<String>>,
}

/// Load duradx-config.yaml from the given path, or `./duradx-config.yaml` by default.
/// Returns None if the file does not exist (not an error for most commands).
fn load_config(config_path: Option<&str>) -> Option<CliConfig> {
    let path = config_path.unwrap_or("duradx-config.yaml");
    let content = std::fs::read_to_string(path).ok()?;
    let mut cfg: CliConfig = serde_yaml::from_str(&content).ok()?;
    // Expand env vars in database_url (e.g. $PGPASSWORD or ${PGPASSWORD})
    if let Some(ref url) = cfg.database_url {
        cfg.database_url = Some(expand_env_vars(url));
    }
    Some(cfg)
}

/// Simple env var expansion: replaces `$VAR` and `${VAR}` with their values.
fn expand_env_vars(s: &str) -> String {
    let mut result = String::with_capacity(s.len());
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '$' {
            let braced = chars.peek() == Some(&'{');
            if braced {
                chars.next(); // consume '{'
            }
            let mut var_name = String::new();
            while let Some(&nc) = chars.peek() {
                if braced && nc == '}' {
                    chars.next();
                    break;
                }
                if !braced && !nc.is_alphanumeric() && nc != '_' {
                    break;
                }
                var_name.push(nc);
                chars.next();
            }
            if let Ok(val) = std::env::var(&var_name) {
                result.push_str(&val);
            }
        } else {
            result.push(c);
        }
    }
    result
}

/// Resolve the database URL from: 1) --db-url flag, 2) config file, 3) env var.
fn resolve_db_url(flag: Option<&str>, config: Option<&CliConfig>) -> anyhow::Result<String> {
    // 1. CLI flag takes highest precedence
    if let Some(url) = flag {
        return Ok(url.to_string());
    }
    // 2. Config file database_url
    if let Some(cfg) = config {
        if let Some(ref url) = cfg.database_url {
            if !url.is_empty() {
                return Ok(url.clone());
            }
        }
    }
    // 3. Environment variable
    if let Ok(url) = std::env::var("DURADX_SYSTEM_DATABASE_URL") {
        if !url.is_empty() {
            return Ok(url);
        }
    }
    Err(anyhow::anyhow!(
        "missing database URL: set it via --db-url flag, \
         database_url in duradx-config.yaml, or DURADX_SYSTEM_DATABASE_URL env var"
    ))
}

// ---------------------------------------------------------------------------
// Docker / Postgres helpers
// ---------------------------------------------------------------------------

const CONTAINER_NAME: &str = "duradx-db";
const IMAGE_NAME: &str = "pgvector/pgvector:pg16";
const HOST_VOLUME: &str = "pgdata";
const PG_DATA: &str = "/var/lib/postgresql/data";

async fn postgres_start() -> anyhow::Result<()> {
    use bollard::Docker;
    use bollard::models::{ContainerCreateBody, HostConfig, PortBinding, VolumeCreateRequest};
    use bollard::query_parameters::{
        CreateContainerOptions, CreateImageOptions, ListContainersOptions, ListImagesOptions,
    };
    use futures_util::stream::StreamExt;
    use std::collections::HashMap;

    let docker = Docker::connect_with_local_defaults()
        .map_err(|e| anyhow::anyhow!("Docker not detected locally: {}. Please install Docker to use this feature", e))?;

    // Verify Docker is reachable
    docker.ping().await.map_err(|e| {
        anyhow::anyhow!(
            "Docker not running or not accessible: {}. Please start Docker.",
            e
        )
    })?;

    eprintln!("Attempting to create a Docker Postgres container...");

    // Check if container already exists
    let mut filters = HashMap::new();
    filters.insert("name".to_string(), vec![CONTAINER_NAME.to_string()]);
    let containers = docker
        .list_containers(Some(ListContainersOptions {
            all: true,
            filters: Some(filters),
            ..Default::default()
        }))
        .await?;

    for c in &containers {
        let names = c.names.as_deref().unwrap_or_default();
        if names.iter().any(|n| n == &format!("/{}", CONTAINER_NAME)) {
            let state = c.state.as_ref().map(|s| format!("{:?}", s)).unwrap_or_default();
            if state.to_lowercase().contains("running") {
                eprintln!("Container '{}' is already running.", CONTAINER_NAME);
                return Ok(());
            } else {
                let id = c.id.as_deref().unwrap_or("");
                docker.start_container(id, None).await?;
                eprintln!("Container '{}' was stopped and has been restarted.", CONTAINER_NAME);
                return wait_for_postgres().await;
            }
        }
    }

    // Pull image if not present
    let mut img_filters = HashMap::new();
    img_filters.insert("reference".to_string(), vec![IMAGE_NAME.to_string()]);
    let images = docker
        .list_images(Some(ListImagesOptions {
            filters: Some(img_filters),
            ..Default::default()
        }))
        .await?;

    if images.is_empty() {
        eprintln!("Pulling Docker image {}...", IMAGE_NAME);
        let mut stream = docker.create_image(
            Some(CreateImageOptions {
                from_image: Some(IMAGE_NAME.to_string()),
                ..Default::default()
            }),
            None,
            None,
        );
        while let Some(result) = stream.next().await {
            result?;
        }
    }

    let password = std::env::var("PGPASSWORD").unwrap_or_else(|_| "duradx".to_string());

    // Create Docker volume for persistence (ignore error if already exists)
    docker
        .create_volume(VolumeCreateRequest {
            name: Some(HOST_VOLUME.to_string()),
            ..Default::default()
        })
        .await
        .ok();

    let mut port_bindings = HashMap::new();
    port_bindings.insert(
        "5432/tcp".to_string(),
        Some(vec![PortBinding {
            host_ip: Some("0.0.0.0".to_string()),
            host_port: Some("5432".to_string()),
        }]),
    );

    let host_config = HostConfig {
        port_bindings: Some(port_bindings),
        auto_remove: Some(true),
        binds: Some(vec![format!("{}:{}", HOST_VOLUME, PG_DATA)]),
        ..Default::default()
    };

    let container = docker
        .create_container(
            Some(CreateContainerOptions {
                name: Some(CONTAINER_NAME.to_string()),
                ..Default::default()
            }),
            ContainerCreateBody {
                image: Some(IMAGE_NAME.to_string()),
                env: Some(vec![
                    format!("POSTGRES_PASSWORD={}", password),
                    format!("PGDATA={}", PG_DATA),
                ]),
                host_config: Some(host_config),
                ..Default::default()
            },
        )
        .await?;

    docker.start_container(&container.id, None).await?;

    let short_id = &container.id[..12.min(container.id.len())];
    eprintln!("Created container {}", short_id);

    wait_for_postgres().await?;

    let encoded_pw = urlencoding::encode(&password).into_owned();
    eprintln!(
        "Postgres available at: postgres://postgres:{}@localhost:5432",
        encoded_pw
    );
    Ok(())
}

async fn wait_for_postgres() -> anyhow::Result<()> {
    use sqlx::postgres::PgPoolOptions;

    eprintln!("Waiting for Postgres Docker container to start...");

    let password = std::env::var("PGPASSWORD").unwrap_or_else(|_| "duradx".to_string());
    let encoded_pw = urlencoding::encode(&password).into_owned();
    let conn_str = format!(
        "postgres://postgres:{}@localhost:5432/postgres?connect_timeout=2&sslmode=disable",
        encoded_pw
    );

    for i in 0..30 {
        if i > 0 && i % 5 == 0 {
            eprintln!("Still waiting for Postgres Docker container to start...");
        }
        match PgPoolOptions::new()
            .max_connections(1)
            .connect(&conn_str)
            .await
        {
            Ok(pool) => {
                pool.close().await;
                return Ok(());
            }
            Err(_) => tokio::time::sleep(std::time::Duration::from_secs(1)).await,
        }
    }

    anyhow::bail!(
        "Container '{}' did not start in time (30s timeout)",
        CONTAINER_NAME
    )
}

async fn postgres_stop() -> anyhow::Result<()> {
    use bollard::Docker;
    use bollard::query_parameters::{ListContainersOptions, StopContainerOptions};
    use std::collections::HashMap;

    let docker = Docker::connect_with_local_defaults()?;

    eprintln!("Stopping Docker Postgres container '{}'...", CONTAINER_NAME);

    let mut filters = HashMap::new();
    filters.insert("name".to_string(), vec![CONTAINER_NAME.to_string()]);
    let containers = docker
        .list_containers(Some(ListContainersOptions {
            all: true,
            filters: Some(filters),
            ..Default::default()
        }))
        .await?;

    for c in &containers {
        let names = c.names.as_deref().unwrap_or_default();
        if names.iter().any(|n| n == &format!("/{}", CONTAINER_NAME)) {
            let state = c.state.as_ref().map(|s| format!("{:?}", s)).unwrap_or_default();
            let id = c.id.as_deref().unwrap_or("");
            if state.to_lowercase().contains("running") {
                docker
                    .stop_container(
                        id,
                        Some(StopContainerOptions {
                            t: Some(10),
                            signal: None,
                        }),
                    )
                    .await?;
                eprintln!("Successfully stopped container '{}'.", CONTAINER_NAME);
            } else {
                eprintln!("Container '{}' exists but is not running.", CONTAINER_NAME);
            }
            return Ok(());
        }
    }

    eprintln!("Container '{}' does not exist.", CONTAINER_NAME);
    Ok(())
}

// ---------------------------------------------------------------------------
// DB helpers (direct sqlx — no full DuradxContext needed for CLI ops)
// ---------------------------------------------------------------------------

async fn get_system_db(
    db_url: &str,
    schema: &str,
) -> anyhow::Result<duradx::db::SystemDatabase> {
    use duradx::config::Config;
    use duradx::db::SystemDatabase;

    let mut cfg = Config::new("duradx-cli", db_url);
    cfg.database_schema = schema.to_string();

    let processed = cfg
        .process()
        .map_err(|e| anyhow::anyhow!("Invalid config: {}", e))?;

    SystemDatabase::new(&processed)
        .await
        .map_err(|e| anyhow::anyhow!("Failed to connect to database: {}", e))
}

// ---------------------------------------------------------------------------
// Output helper
// ---------------------------------------------------------------------------

fn print_json<T: serde::Serialize>(v: &T) -> anyhow::Result<()> {
    let s = serde_json::to_string_pretty(v)?;
    println!("{}", s);
    Ok(())
}

// ---------------------------------------------------------------------------
// migrate
// ---------------------------------------------------------------------------

async fn run_migrate(
    db_url: &str,
    schema: &str,
    app_role: Option<&str>,
    config: Option<&CliConfig>,
) -> anyhow::Result<()> {
    eprintln!("Running duradx migrations on schema '{}'...", schema);
    let _db = get_system_db(db_url, schema).await?;

    // Grant permissions to application role if specified
    if let Some(role) = app_role {
        grant_schema_permissions(db_url, role, schema).await?;
    }

    // Run custom migration commands from config
    if let Some(cfg) = config {
        if let Some(ref db_cfg) = cfg.database {
            if let Some(ref commands) = db_cfg.migrate {
                if !commands.is_empty() {
                    eprintln!("Executing migration commands from config file...");
                    for command in commands {
                        eprintln!("  $ {}", command);
                        let status = tokio::process::Command::new("sh")
                            .arg("-c")
                            .arg(command)
                            .status()
                            .await
                            .map_err(|e| anyhow::anyhow!("failed to run migration command: {}", e))?;
                        if !status.success() {
                            return Err(anyhow::anyhow!(
                                "migration command failed with exit code: {}",
                                status.code().unwrap_or(-1)
                            ));
                        }
                    }
                }
            }
        }
    }

    eprintln!("Migrations complete.");
    Ok(())
}

/// Grant duradx schema permissions to the specified database role.
async fn grant_schema_permissions(db_url: &str, role: &str, schema: &str) -> anyhow::Result<()> {
    use sqlx::{Connection, Executor, postgres::PgConnection};

    eprintln!("Granting permissions on schema '{}' to role '{}'...", schema, role);

    let mut conn = PgConnection::connect(db_url)
        .await
        .map_err(|e| anyhow::anyhow!("failed to connect for grant: {}", e))?;

    // Sanitize identifiers to prevent SQL injection
    let schema_ident = format!("\"{}\"", schema.replace('"', "\"\""));
    let role_ident = format!("\"{}\"", role.replace('"', "\"\""));

    let queries = [
        format!("GRANT USAGE ON SCHEMA {} TO {}", schema_ident, role_ident),
        format!("GRANT ALL PRIVILEGES ON ALL TABLES IN SCHEMA {} TO {}", schema_ident, role_ident),
        format!("GRANT ALL PRIVILEGES ON ALL SEQUENCES IN SCHEMA {} TO {}", schema_ident, role_ident),
        format!("GRANT EXECUTE ON ALL FUNCTIONS IN SCHEMA {} TO {}", schema_ident, role_ident),
        format!("ALTER DEFAULT PRIVILEGES IN SCHEMA {} GRANT ALL ON TABLES TO {}", schema_ident, role_ident),
        format!("ALTER DEFAULT PRIVILEGES IN SCHEMA {} GRANT ALL ON SEQUENCES TO {}", schema_ident, role_ident),
        format!("ALTER DEFAULT PRIVILEGES IN SCHEMA {} GRANT EXECUTE ON FUNCTIONS TO {}", schema_ident, role_ident),
    ];

    for q in &queries {
        conn.execute(q.as_str())
            .await
            .map_err(|e| anyhow::anyhow!("grant failed: {}", e))?;
    }

    eprintln!("Permissions granted.");
    Ok(())
}

// ---------------------------------------------------------------------------
// reset
// ---------------------------------------------------------------------------

async fn run_reset(db_url: &str, schema: &str, yes: bool) -> anyhow::Result<()> {
    if !yes {
        eprintln!(
            "WARNING: This will reset the duradx system database schema '{}', \
             deleting all workflow metadata. Type 'yes' to confirm: ",
            schema
        );
        let mut input = String::new();
        std::io::stdin()
            .read_line(&mut input)
            .map_err(|e| anyhow::anyhow!("Failed to read input: {}", e))?;
        let trimmed = input.trim();
        if trimmed != "yes" && trimmed != "y" {
            eprintln!("Operation cancelled.");
            return Ok(());
        }
    }

    eprintln!("Resetting duradx system database schema '{}'...", schema);
    let db = get_system_db(db_url, schema).await?;
    db.reset()
        .await
        .map_err(|e| anyhow::anyhow!("Failed to reset system database: {}", e))?;
    eprintln!("System database reset successfully.");
    Ok(())
}

// ---------------------------------------------------------------------------
// workflow subcommands
// ---------------------------------------------------------------------------

async fn workflow_list(
    db_url: &str,
    schema: &str,
    limit: i32,
    offset: i32,
    name: Option<String>,
    user: Option<String>,
    status: Option<String>,
    application_version: Option<String>,
    start_time: Option<String>,
    end_time: Option<String>,
    queue: Option<String>,
    queues_only: bool,
    sort_desc: bool,
) -> anyhow::Result<()> {
    use duradx::db::queries::workflow::ListWorkflowsInput;

    let db = get_system_db(db_url, schema).await?;

    let start_time_ms = start_time
        .as_deref()
        .map(|s| chrono::DateTime::parse_from_rfc3339(s).map(|dt| dt.timestamp_millis()))
        .transpose()
        .map_err(|e| anyhow::anyhow!("invalid start-time: {}", e))?;

    let end_time_ms = end_time
        .as_deref()
        .map(|s| chrono::DateTime::parse_from_rfc3339(s).map(|dt| dt.timestamp_millis()))
        .transpose()
        .map_err(|e| anyhow::anyhow!("invalid end-time: {}", e))?;

    let input = ListWorkflowsInput {
        workflow_ids: vec![],
        authenticated_user: user.into_iter().collect(),
        start_time: start_time_ms,
        end_time: end_time_ms,
        status: status.into_iter().collect(),
        application_version: application_version.into_iter().collect(),
        workflow_name: name.into_iter().collect(),
        limit: Some(limit as i64),
        offset: Some(offset as i64),
        sort_desc,
        queue_name: queue.into_iter().collect(),
        queues_only,
        ..Default::default()
    };

    let workflows = db
        .list_workflows(&input)
        .await
        .map_err(|e| anyhow::anyhow!("failed to list workflows: {}", e))?;

    print_json(&workflows)
}

async fn workflow_get(db_url: &str, schema: &str, workflow_id: &str) -> anyhow::Result<()> {
    use duradx::db::queries::workflow::ListWorkflowsInput;

    let db = get_system_db(db_url, schema).await?;

    let input = ListWorkflowsInput {
        workflow_ids: vec![workflow_id.to_string()],
        limit: Some(1),
        ..Default::default()
    };

    let workflows = db
        .list_workflows(&input)
        .await
        .map_err(|e| anyhow::anyhow!("failed to retrieve workflow: {}", e))?;

    match workflows.into_iter().next() {
        Some(wf) => print_json(&wf),
        None => anyhow::bail!("workflow not found: {}", workflow_id),
    }
}

async fn workflow_steps(db_url: &str, schema: &str, workflow_id: &str) -> anyhow::Result<()> {
    use duradx::db::queries::operation::GetWorkflowStepsInput;

    let db = get_system_db(db_url, schema).await?;

    let steps = db
        .get_workflow_steps(&GetWorkflowStepsInput {
            workflow_id: workflow_id.to_string(),
            load_output: true,
        })
        .await
        .map_err(|e| anyhow::anyhow!("failed to get workflow steps: {}", e))?;

    // StepInfo may not implement Serialize — output as debug if needed
    print_json(&steps)
}

async fn workflow_cancel(db_url: &str, schema: &str, workflow_id: &str) -> anyhow::Result<()> {
    let db = get_system_db(db_url, schema).await?;
    db.cancel_workflow(workflow_id)
        .await
        .map_err(|e| anyhow::anyhow!("failed to cancel workflow: {}", e))?;
    eprintln!("Successfully cancelled workflow '{}'", workflow_id);
    Ok(())
}

async fn workflow_resume(db_url: &str, schema: &str, workflow_id: &str) -> anyhow::Result<()> {
    use duradx::db::queries::workflow::ListWorkflowsInput;

    let db = get_system_db(db_url, schema).await?;
    db.resume_workflow(workflow_id)
        .await
        .map_err(|e| anyhow::anyhow!("failed to resume workflow: {}", e))?;

    // Return updated status
    let input = ListWorkflowsInput {
        workflow_ids: vec![workflow_id.to_string()],
        limit: Some(1),
        ..Default::default()
    };
    let workflows = db
        .list_workflows(&input)
        .await
        .map_err(|e| anyhow::anyhow!("failed to retrieve workflow status after resume: {}", e))?;

    match workflows.into_iter().next() {
        Some(wf) => print_json(&wf),
        None => {
            eprintln!("Workflow '{}' resumed.", workflow_id);
            Ok(())
        }
    }
}

async fn workflow_fork(
    db_url: &str,
    schema: &str,
    workflow_id: &str,
    step: i32, // passed as start_step directly (i32 matches ForkWorkflowParams)
    application_version: Option<String>,
    forked_workflow_id: Option<String>,
) -> anyhow::Result<()> {
    use duradx::db::queries::workflow::ListWorkflowsInput;
    use duradx::workflow::WorkflowHandle;
    use duradx::recovery::{fork_workflow, ForkWorkflowParams};
    use std::sync::Arc;

    let db = get_system_db(db_url, schema).await?;
    let db = Arc::new(db);

    let params = ForkWorkflowParams {
        original_workflow_id: workflow_id.to_string(),
        start_step: step,
        application_version,
        forked_workflow_id,
    };

    let handle = fork_workflow(&db, params)
        .await
        .map_err(|e| anyhow::anyhow!("failed to fork workflow: {}", e))?;

    let forked_id = handle.get_workflow_id().to_string();

    // Return the forked workflow status
    let input = ListWorkflowsInput {
        workflow_ids: vec![forked_id.clone()],
        limit: Some(1),
        ..Default::default()
    };
    let workflows = db
        .list_workflows(&input)
        .await
        .map_err(|e| anyhow::anyhow!("failed to retrieve forked workflow status: {}", e))?;

    match workflows.into_iter().next() {
        Some(wf) => print_json(&wf),
        None => {
            eprintln!("Forked workflow '{}'.", forked_id);
            Ok(())
        }
    }
}

// ---------------------------------------------------------------------------
// workflow run (declarative)
// ---------------------------------------------------------------------------

async fn workflow_run(
    db_url: &str,
    schema: &str,
    file: &str,
    input: Option<String>,
    wait: bool,
) -> anyhow::Result<()> {
    // Load workflow definition
    let definition = load_file(file)
        .map_err(|e| anyhow::anyhow!("failed to load workflow file: {}", e))?;

    let workflow_name = definition.name.clone();

    // Create engine and validate
    let engine = DeclarativeWorkflowEngine::new();
    engine
        .validate(&definition)
        .map_err(|e| anyhow::anyhow!("workflow validation failed: {}", e))?;

    // Parse input and encode
    let encoded_input: Option<String> = match input {
        Some(json_str) => {
            // Validate it's valid JSON
            let _: serde_json::Value = serde_json::from_str(&json_str)
                .map_err(|e| anyhow::anyhow!("invalid input JSON: {}", e))?;
            Some(json_str)
        }
        None => None,
    };

    // Create DuraDX config and context
    let mut config = duradx::config::Config::new("duradx-cli", db_url);
    config.database_schema = schema.to_string();

    let ctx = duradx::context::DuradxContext::new(config)
        .await
        .map_err(|e| anyhow::anyhow!("failed to create context: {}", e))?;

    // Register workflow
    engine
        .register_workflow(&ctx, definition)
        .map_err(|e| anyhow::anyhow!("failed to register workflow: {}", e))?;

    // Launch context
    ctx.launch()
        .await
        .map_err(|e| anyhow::anyhow!("failed to launch context: {}", e))?;

    // Invoke workflow
    let mut handle = ctx
        .run_workflow(&workflow_name, encoded_input, &[])
        .await
        .map_err(|e| anyhow::anyhow!("failed to invoke workflow: {}", e))?;

    let workflow_id = handle.get_workflow_id().to_string();

    if wait {
        // Wait for result
        let result = handle
            .get_result_raw()
            .await
            .map_err(|e| anyhow::anyhow!("workflow failed: {}", e))?;

        print_json(&serde_json::json!({
            "workflow_id": workflow_id,
            "status": "SUCCESS",
            "output": result
        }))?;
    } else {
        print_json(&serde_json::json!({
            "workflow_id": workflow_id,
            "status": "STARTED"
        }))?;
    }

    ctx.shutdown().await;
    Ok(())
}

// ---------------------------------------------------------------------------
// workflow validate (declarative)
// ---------------------------------------------------------------------------

fn workflow_validate(file: &str) -> anyhow::Result<()> {
    // Load workflow definition
    let definition = load_file(file)
        .map_err(|e| anyhow::anyhow!("failed to load workflow file: {}", e))?;

    // Create engine and validate
    let engine = DeclarativeWorkflowEngine::new();
    match engine.validate(&definition) {
        Ok(()) => {
            print_json(&serde_json::json!({
                "file": file,
                "name": definition.name,
                "steps": definition.steps.len(),
                "valid": true
            }))?;
        }
        Err(e) => {
            print_json(&serde_json::json!({
                "file": file,
                "name": definition.name,
                "valid": false,
                "error": e.to_string()
            }))?;
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// version
// ---------------------------------------------------------------------------

fn run_version() -> anyhow::Result<()> {
    let mut info: HashMap<&str, &str> = HashMap::new();
    let version = env!("CARGO_PKG_VERSION");
    info.insert("version", version);
    info.insert("language", "rust");
    print_json(&info)
}

// ---------------------------------------------------------------------------
// init
// ---------------------------------------------------------------------------

fn run_init(project_name: &str) -> anyhow::Result<()> {
    if std::path::Path::new(project_name).exists() {
        return Err(anyhow::anyhow!("directory '{}' already exists", project_name));
    }

    std::fs::create_dir_all(format!("{}/src", project_name))?;

    // Cargo.toml
    let cargo_toml = format!(
        r#"[package]
name = "{name}"
version = "0.1.0"
edition = "2021"

[dependencies]
duradx = "0.1"
tokio = {{ version = "1", features = ["full"] }}
serde = {{ version = "1", features = ["derive"] }}
serde_json = "1"
"#,
        name = project_name
    );
    std::fs::write(format!("{}/Cargo.toml", project_name), cargo_toml)?;

    // src/main.rs
    let main_rs = r#"use duradx::prelude::*;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let config = duradx::config::Config::from_env("my-app")?;
    let ctx = DuradxContext::new(config).await?;

    ctx.register_workflow("hello_workflow", |wf_ctx| async move {
        let greeting: String = wf_ctx
            .run_as_step("make_greeting", &Default::default(), || async {
                Ok("Hello from DuraDX!".to_string())
            })
            .await?;
        println!("{}", greeting);
        Ok(serde_json::Value::String(greeting))
    });

    ctx.launch().await?;
    println!("duradx application started. Press Ctrl+C to stop.");
    tokio::signal::ctrl_c().await?;
    ctx.shutdown().await;
    Ok(())
}
"#;
    std::fs::write(format!("{}/src/main.rs", project_name), main_rs)?;

    // duradx-config.yaml
    let config_yaml = format!(
        r#"name: {name}
database_url: ${{DURADX_SYSTEM_DATABASE_URL}}
runtimeConfig:
  start:
    - cargo run
"#,
        name = project_name
    );
    std::fs::write(format!("{}/duradx-config.yaml", project_name), config_yaml)?;

    eprintln!("Created new duradx application: {}", project_name);
    eprintln!("To get started:");
    eprintln!("  cd {}", project_name);
    eprintln!("  export DURADX_SYSTEM_DATABASE_URL=\"postgres://<user>:<password>@<host>:<port>/<db>\"");
    eprintln!("  cargo run");

    Ok(())
}

// ---------------------------------------------------------------------------
// start
// ---------------------------------------------------------------------------

async fn run_start(config: &CliConfig) -> anyhow::Result<()> {
    let commands = config
        .runtime_config
        .as_ref()
        .and_then(|rc| rc.start.as_ref())
        .filter(|cmds| !cmds.is_empty())
        .ok_or_else(|| anyhow::anyhow!("no start commands found in config file"))?;

    for command in commands {
        eprintln!("Executing: {}", command);

        let mut child = tokio::process::Command::new("sh")
            .arg("-c")
            .arg(command)
            .stdin(std::process::Stdio::inherit())
            .stdout(std::process::Stdio::inherit())
            .stderr(std::process::Stdio::inherit())
            .spawn()
            .map_err(|e| anyhow::anyhow!("failed to start command: {}", e))?;

        // Wait for child or Ctrl+C
        tokio::select! {
            status = child.wait() => {
                let status = status.map_err(|e| anyhow::anyhow!("command failed: {}", e))?;
                if !status.success() {
                    return Err(anyhow::anyhow!(
                        "command failed with exit code: {}",
                        status.code().unwrap_or(-1)
                    ));
                }
            }
            _ = tokio::signal::ctrl_c() => {
                eprintln!("Received signal, stopping...");
                child.kill().await.ok();
                std::process::exit(0);
            }
        }
    }

    Ok(())
}

// ---------------------------------------------------------------------------
// db migrate
// ---------------------------------------------------------------------------

/// Returns exit code: 0 = success, 2 = dry-run (pending migrations found).
async fn db_migrate(
    db_url: &str,
    schema: &str,
    dry_run: bool,
    target: Option<i64>,
    app_migrations: Option<&str>,
    app_role: Option<&str>,
    config: Option<&CliConfig>,
) -> anyhow::Result<i32> {
    use duradx::db::migrations::CURRENT_MIGRATION_VERSION;

    if dry_run {
        // Connect and check which migrations are pending.
        let db = get_system_db(db_url, schema).await?;
        let applied: Vec<i64> = sqlx::query_scalar(
            "SELECT version FROM duradx_migrations ORDER BY version",
        )
        .fetch_all(db.pool())
        .await
        .unwrap_or_default();

        let applied_set: std::collections::HashSet<i64> = applied.into_iter().collect();
        let max_version = target.unwrap_or(CURRENT_MIGRATION_VERSION);
        let pending: Vec<i64> = (1..=max_version)
            .filter(|v| !applied_set.contains(v))
            .collect();

        if pending.is_empty() {
            eprintln!("dry-run: no pending migrations (current version: {})", max_version);
            return Ok(0);
        }
        eprintln!("dry-run: {} pending migration(s):", pending.len());
        for v in &pending {
            eprintln!("  [{}]", v);
        }
        if let Some(dir) = app_migrations {
            let mut files = collect_sql_files(dir)?;
            files.sort();
            if !files.is_empty() {
                eprintln!("  + {} app migration file(s) from '{}'", files.len(), dir);
            }
        }
        return Ok(2);
    }

    // Normal migrate path.
    let db = get_system_db(db_url, schema).await?;

    // Print current version before.
    let before: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version), 0) FROM duradx_migrations",
    )
    .fetch_one(db.pool())
    .await
    .unwrap_or(0);

    eprintln!("schema version before: {}", before);

    // System migrations are already applied by SystemDatabase::new(). Report what ran.
    let after: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version), 0) FROM duradx_migrations",
    )
    .fetch_one(db.pool())
    .await
    .unwrap_or(0);

    eprintln!("schema version after:  {}", after);

    // Grant permissions if requested.
    if let Some(role) = app_role {
        grant_schema_permissions(db_url, role, schema).await?;
    }

    // App migrations from directory.
    if let Some(dir) = app_migrations {
        let mut files = collect_sql_files(dir)?;
        files.sort();
        eprintln!("running {} app migration file(s) from '{}'...", files.len(), dir);
        for path in &files {
            let sql = std::fs::read_to_string(path)
                .map_err(|e| anyhow::anyhow!("failed to read {}: {}", path, e))?;
            eprintln!("  applying {}", path);
            sqlx::raw_sql(&sql)
                .execute(db.pool())
                .await
                .map_err(|e| anyhow::anyhow!("migration {} failed: {}", path, e))?;
        }
    }

    // Legacy config-file migration commands.
    if let Some(cfg) = config {
        if let Some(ref db_cfg) = cfg.database {
            if let Some(ref commands) = db_cfg.migrate {
                for command in commands {
                    eprintln!("  $ {}", command);
                    let status = tokio::process::Command::new("sh")
                        .arg("-c")
                        .arg(command)
                        .status()
                        .await
                        .map_err(|e| anyhow::anyhow!("failed to run migration command: {}", e))?;
                    if !status.success() {
                        return Err(anyhow::anyhow!(
                            "migration command failed with exit code: {}",
                            status.code().unwrap_or(-1)
                        ));
                    }
                }
            }
        }
    }

    eprintln!("migrate: complete");
    Ok(0)
}

/// Collect .sql files from a directory (non-recursive).
fn collect_sql_files(dir: &str) -> anyhow::Result<Vec<String>> {
    let rd = std::fs::read_dir(dir)
        .map_err(|e| anyhow::anyhow!("cannot read directory '{}': {}", dir, e))?;
    let mut files = Vec::new();
    for entry in rd.flatten() {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) == Some("sql") {
            if let Some(s) = path.to_str() {
                files.push(s.to_string());
            }
        }
    }
    Ok(files)
}

// ---------------------------------------------------------------------------
// db status
// ---------------------------------------------------------------------------

const SYSTEM_TABLES: &[&str] = &[
    "workflow_status",
    "operation_outputs",
    "notifications",
    "workflow_events",
    "workflow_inputs",
    "workflow_queue",
    "workflow_stream",
    "scheduler_state",
    "application_versions",
];

async fn db_status(db_url: &str, schema: &str, json: bool) -> anyhow::Result<()> {
    use duradx::db::backend::BackendKind;

    let db = get_system_db(db_url, schema).await?;

    let backend = BackendKind::from_url(db_url)
        .map(|k| format!("{:?}", k).to_lowercase())
        .unwrap_or_else(|| "unknown".to_string());

    let schema_version: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version), 0) FROM duradx_migrations",
    )
    .fetch_one(db.pool())
    .await
    .unwrap_or(0);

    let is_postgres = backend == "postgres" || backend == "cockroachdb";

    let mut tables = Vec::new();
    let mut total_bytes: i64 = 0;

    for &tbl in SYSTEM_TABLES {
        let full = format!("{}.{}", schema, tbl);
        let count: i64 = sqlx::query_scalar(&format!("SELECT COUNT(*) FROM {}", full))
            .fetch_one(db.pool())
            .await
            .unwrap_or(0);

        let size_bytes: Option<i64> = if is_postgres {
            sqlx::query_scalar(&format!(
                "SELECT pg_total_relation_size('{}')",
                full
            ))
            .fetch_one(db.pool())
            .await
            .ok()
        } else {
            None
        };

        if let Some(s) = size_bytes {
            total_bytes += s;
        }

        tables.push(TableInfo { name: tbl.to_string(), row_count: count, size_bytes });
    }

    let disk_size_bytes = if is_postgres { Some(total_bytes as u64) } else { None };

    let report = StatusReport {
        backend: backend.clone(),
        schema: schema.to_string(),
        schema_version,
        tables,
        disk_size_bytes,
    };

    if json {
        print_json(&report)?;
    } else {
        eprintln!("backend:        {}", report.backend);
        eprintln!("schema:         {}", report.schema);
        eprintln!("schema_version: {}", report.schema_version);
        eprintln!("tables:");
        for t in &report.tables {
            let size_str = t
                .size_bytes
                .map(|b| format_bytes(b as u64))
                .unwrap_or_else(|| "-".to_string());
            eprintln!("  {:<28} {:>10} rows   {}", t.name, format_count(t.row_count), size_str);
        }
        if let Some(total) = report.disk_size_bytes {
            eprintln!("total size:     {}", format_bytes(total));
        }
    }
    Ok(())
}

fn format_bytes(b: u64) -> String {
    if b >= 1_073_741_824 {
        format!("{:.1} GB", b as f64 / 1_073_741_824.0)
    } else if b >= 1_048_576 {
        format!("{:.1} MB", b as f64 / 1_048_576.0)
    } else if b >= 1_024 {
        format!("{:.0} KB", b as f64 / 1_024.0)
    } else {
        format!("{} B", b)
    }
}

fn format_count(n: i64) -> String {
    // Simple thousands separator.
    let s = n.to_string();
    let mut result = String::new();
    for (i, ch) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            result.push(',');
        }
        result.push(ch);
    }
    result.chars().rev().collect()
}

// ---------------------------------------------------------------------------
// db export
// ---------------------------------------------------------------------------

async fn db_export(
    db_url: &str,
    schema: &str,
    output: &str,
    format: ExportFormat,
    table: Option<&str>,
    filter_status: Option<&str>,
    since: Option<i64>,
) -> anyhow::Result<()> {
    use duradx::db::backend::BackendKind;
    use std::io::Write;

    let db = get_system_db(db_url, schema).await?;

    let backend = BackendKind::from_url(db_url)
        .map(|k| format!("{:?}", k).to_lowercase())
        .unwrap_or_else(|| "unknown".to_string());

    let schema_version: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version), 0) FROM duradx_migrations",
    )
    .fetch_one(db.pool())
    .await
    .unwrap_or(0);

    let tables_to_export: Vec<&str> = if let Some(t) = table {
        vec![t]
    } else {
        SYSTEM_TABLES.to_vec()
    };

    let exported_at = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64;

    let header = ExportHeader {
        duradx_version: env!("CARGO_PKG_VERSION").to_string(),
        schema_version,
        backend,
        exported_at,
        tables: tables_to_export.iter().map(|s| s.to_string()).collect(),
    };

    // Open output sink.
    let use_stdout = output == "-";
    let mut out: Box<dyn Write> = if use_stdout {
        Box::new(std::io::stdout())
    } else {
        Box::new(
            std::fs::File::create(output)
                .map_err(|e| anyhow::anyhow!("cannot create output file '{}': {}", output, e))?,
        )
    };

    match format {
        ExportFormat::Ndjson => {
            // First line: header envelope.
            let header_line = serde_json::to_string(&serde_json::json!({"_duradx_export": header}))?;
            writeln!(out, "{}", header_line)?;

            for &tbl in &tables_to_export {
                let full = format!("{}.{}", schema, tbl);
                let rows = export_table_rows(db.pool(), &full, tbl, filter_status, since).await?;
                for row in rows {
                    let mut obj = row;
                    // Inject _table marker.
                    if let serde_json::Value::Object(ref mut m) = obj {
                        m.insert("_table".to_string(), serde_json::Value::String(tbl.to_string()));
                    }
                    writeln!(out, "{}", serde_json::to_string(&obj)?)?;
                }
                eprintln!("exported: {}", tbl);
            }
        }
        ExportFormat::Json => {
            let mut root = serde_json::json!({ "header": header });
            for &tbl in &tables_to_export {
                let full = format!("{}.{}", schema, tbl);
                let rows = export_table_rows(db.pool(), &full, tbl, filter_status, since).await?;
                root[tbl] = serde_json::Value::Array(rows);
                eprintln!("exported: {}", tbl);
            }
            writeln!(out, "{}", serde_json::to_string_pretty(&root)?)?;
        }
        ExportFormat::Csv => {
            // CSV: one file per table using output as a directory prefix.
            if !use_stdout {
                std::fs::create_dir_all(output)
                    .map_err(|e| anyhow::anyhow!("cannot create output dir '{}': {}", output, e))?;
            }
            for &tbl in &tables_to_export {
                let full = format!("{}.{}", schema, tbl);
                let rows = export_table_rows(db.pool(), &full, tbl, filter_status, since).await?;
                let csv_path = if use_stdout {
                    format!("{}.csv", tbl)
                } else {
                    format!("{}/{}.csv", output, tbl)
                };
                let mut f = std::fs::File::create(&csv_path)
                    .map_err(|e| anyhow::anyhow!("cannot create '{}': {}", csv_path, e))?;
                // Write header row from first record keys.
                if let Some(first) = rows.first() {
                    if let serde_json::Value::Object(m) = first {
                        let keys: Vec<&str> = m.keys().map(|k| k.as_str()).collect();
                        writeln!(f, "{}", keys.join(","))?;
                    }
                }
                for row in &rows {
                    if let serde_json::Value::Object(m) = row {
                        let vals: Vec<String> = m.values().map(|v| {
                            match v {
                                serde_json::Value::String(s) => format!("\"{}\"", s.replace('"', "\"\"")),
                                serde_json::Value::Null => String::new(),
                                other => other.to_string(),
                            }
                        }).collect();
                        writeln!(f, "{}", vals.join(","))?;
                    }
                }
                eprintln!("exported: {} → {}", tbl, csv_path);
            }
        }
    }

    eprintln!("export complete");
    Ok(())
}

/// Stream rows from a table in batches of 500, applying optional filters.
async fn export_table_rows(
    pool: &sqlx::PgPool,
    full_table: &str,
    table_name: &str,
    filter_status: Option<&str>,
    since: Option<i64>,
) -> anyhow::Result<Vec<serde_json::Value>> {
    let mut rows_out = Vec::new();
    let mut offset: i64 = 0;
    let batch = 500i64;

    loop {
        // Build WHERE clause for workflow_status table filters.
        let where_clause = build_export_where(table_name, filter_status, since);
        let sql = format!(
            "SELECT row_to_json(t) FROM (SELECT * FROM {} {} LIMIT {} OFFSET {}) t",
            full_table, where_clause, batch, offset
        );

        let batch_rows: Vec<serde_json::Value> =
            sqlx::query_scalar::<_, serde_json::Value>(&sql)
                .fetch_all(pool)
                .await
                .map_err(|e| anyhow::anyhow!("export query failed on {}: {}", full_table, e))?;

        let got = batch_rows.len();
        rows_out.extend(batch_rows);

        if got < batch as usize {
            break;
        }
        offset += batch;
    }

    Ok(rows_out)
}

fn build_export_where(table_name: &str, filter_status: Option<&str>, since: Option<i64>) -> String {
    if table_name != "workflow_status" {
        return String::new();
    }
    let mut clauses: Vec<String> = Vec::new();
    if let Some(s) = filter_status {
        clauses.push(format!("status = '{}'", s.replace('\'', "''")));
    }
    if let Some(ms) = since {
        // created_at is stored as timestamptz; convert ms to interval.
        clauses.push(format!(
            "created_at >= to_timestamp({} / 1000.0)",
            ms
        ));
    }
    if clauses.is_empty() {
        String::new()
    } else {
        format!("WHERE {}", clauses.join(" AND "))
    }
}

// ---------------------------------------------------------------------------
// db import
// ---------------------------------------------------------------------------

/// Returns exit code: 0 = success, 2 = dry-run.
async fn db_import(
    db_url: &str,
    schema: &str,
    input: &str,
    conflict: ConflictStrategy,
    dry_run: bool,
) -> anyhow::Result<i32> {
    use std::io::{BufRead, BufReader};

    let file = std::fs::File::open(input)
        .map_err(|e| anyhow::anyhow!("cannot open '{}': {}", input, e))?;
    let reader = BufReader::new(file);
    let mut lines = reader.lines();

    // First line must be the header.
    let first_line = lines
        .next()
        .ok_or_else(|| anyhow::anyhow!("export file is empty"))?
        .map_err(|e| anyhow::anyhow!("failed to read header: {}", e))?;

    let header_env: serde_json::Value = serde_json::from_str(&first_line)
        .map_err(|e| anyhow::anyhow!("invalid export header: {}", e))?;

    let header: ExportHeader = serde_json::from_value(
        header_env["_duradx_export"].clone(),
    )
    .map_err(|e| anyhow::anyhow!("missing or invalid _duradx_export header: {}", e))?;

    // Validate schema version.
    let db = get_system_db(db_url, schema).await?;
    let current_version: i64 = sqlx::query_scalar(
        "SELECT COALESCE(MAX(version), 0) FROM duradx_migrations",
    )
    .fetch_one(db.pool())
    .await
    .unwrap_or(0);

    if header.schema_version > current_version {
        return Err(anyhow::anyhow!(
            "export schema version {} is newer than current {}; run 'db migrate' first",
            header.schema_version,
            current_version
        ));
    }

    eprintln!(
        "importing from '{}' (schema_version={}, backend={}, exported_at={})",
        input, header.schema_version, header.backend, header.exported_at
    );

    // Group records by table.
    let mut by_table: std::collections::HashMap<String, Vec<serde_json::Value>> =
        std::collections::HashMap::new();

    for line in lines {
        let line = line.map_err(|e| anyhow::anyhow!("read error: {}", e))?;
        if line.trim().is_empty() {
            continue;
        }
        let mut record: serde_json::Value = serde_json::from_str(&line)
            .map_err(|e| anyhow::anyhow!("invalid JSON line: {}", e))?;

        let table = record["_table"]
            .as_str()
            .ok_or_else(|| anyhow::anyhow!("record missing _table field"))?
            .to_string();

        // Remove the _table marker before inserting.
        if let serde_json::Value::Object(ref mut m) = record {
            m.remove("_table");
        }

        by_table.entry(table).or_default().push(record);
    }

    if dry_run {
        eprintln!("dry-run: would import:");
        for (tbl, rows) in &by_table {
            eprintln!("  {}: {} rows", tbl, rows.len());
        }
        return Ok(2);
    }

    let mut total = 0usize;
    for (tbl, rows) in &by_table {
        let inserted = import_table_rows(db.pool(), schema, tbl, rows, &conflict).await?;
        eprintln!("  {}: {} rows inserted", tbl, inserted);
        total += inserted;
    }

    eprintln!("import complete: {} rows across {} tables", total, by_table.len());
    Ok(0)
}

/// Insert rows into a system table using the chosen conflict strategy.
async fn import_table_rows(
    pool: &sqlx::PgPool,
    schema: &str,
    table: &str,
    rows: &[serde_json::Value],
    conflict: &ConflictStrategy,
) -> anyhow::Result<usize> {
    if rows.is_empty() {
        return Ok(0);
    }

    let full = format!("{}.{}", schema, table);
    let mut inserted = 0usize;
    let conflict_clause = match conflict {
        ConflictStrategy::Skip => " ON CONFLICT DO NOTHING",
        ConflictStrategy::Replace => " ON CONFLICT DO UPDATE SET *",
        ConflictStrategy::Error => "",
    };

    // Batch in groups of 500.
    for chunk in rows.chunks(500) {
        let mut tx = pool.begin().await.map_err(|e| anyhow::anyhow!("tx begin: {}", e))?;

        for row in chunk {
            if let serde_json::Value::Object(map) = row {
                let cols: Vec<&str> = map.keys().map(|k| k.as_str()).collect();
                let placeholders: Vec<String> =
                    (1..=cols.len()).map(|i| format!("${}", i)).collect();

                let sql = format!(
                    "INSERT INTO {} ({}) VALUES ({}){}",
                    full,
                    cols.join(", "),
                    placeholders.join(", "),
                    conflict_clause
                );

                let mut query = sqlx::query(&sql);
                for key in &cols {
                    let val = &map[*key];
                    query = query.bind(val.as_str().map(|s| s.to_string()).unwrap_or_else(|| val.to_string()));
                }
                query
                    .execute(&mut *tx)
                    .await
                    .map_err(|e| anyhow::anyhow!("insert into {} failed: {}", full, e))?;
                inserted += 1;
            }
        }

        tx.commit().await.map_err(|e| anyhow::anyhow!("tx commit: {}", e))?;
    }

    Ok(inserted)
}

// ---------------------------------------------------------------------------
// db backup
// ---------------------------------------------------------------------------

async fn db_backup(db_url: &str, schema: &str, output: &str, compress: bool) -> anyhow::Result<()> {
    use duradx::db::backend::BackendKind;

    let backend = BackendKind::from_url(db_url)
        .map(|k| format!("{:?}", k).to_lowercase())
        .unwrap_or_else(|| "unknown".to_string());

    let start = std::time::Instant::now();

    match backend.as_str() {
        "postgres" | "cockroachdb" => {
            // Check pg_dump is available.
            let which = std::process::Command::new("which")
                .arg("pg_dump")
                .output();
            if which.map(|o| !o.status.success()).unwrap_or(true) {
                return Err(anyhow::anyhow!(
                    "pg_dump not found on PATH; install PostgreSQL client tools"
                ));
            }

            let out_path = if compress {
                format!("{}.dump.gz", output.trim_end_matches(".dump.gz").trim_end_matches(".dump"))
            } else {
                format!("{}.dump", output.trim_end_matches(".dump"))
            };

            eprintln!("backup: running pg_dump → {}", out_path);

            if compress {
                // pg_dump -Fc | gzip > file
                let dump = std::process::Command::new("sh")
                    .arg("-c")
                    .arg(format!("pg_dump -Fc -n '{}' '{}' | gzip > '{}'", schema, db_url, out_path))
                    .status()
                    .map_err(|e| anyhow::anyhow!("pg_dump failed: {}", e))?;
                if !dump.success() {
                    return Err(anyhow::anyhow!("pg_dump exited with error"));
                }
            } else {
                let dump = std::process::Command::new("pg_dump")
                    .args(["-Fc", "-n", schema, "-f", &out_path, db_url])
                    .status()
                    .map_err(|e| anyhow::anyhow!("pg_dump failed: {}", e))?;
                if !dump.success() {
                    return Err(anyhow::anyhow!("pg_dump exited with error"));
                }
            }

            let size = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
            eprintln!("backup complete: {} ({}) in {:.1}s", out_path, format_bytes(size), start.elapsed().as_secs_f64());
        }

        "sqlite" => {
            // For SQLite: extract the file path from the URL, checkpoint, then copy.
            let db_path = db_url
                .trim_start_matches("sqlite://")
                .trim_start_matches("sqlite:");
            let out_path = format!("{}.db", output.trim_end_matches(".db"));
            eprintln!("backup: copying SQLite database → {}", out_path);

            // Checkpoint WAL.
            let db = get_system_db(db_url, schema).await?;
            sqlx::query("PRAGMA wal_checkpoint(FULL)")
                .execute(db.pool())
                .await
                .ok();

            std::fs::copy(db_path, &out_path)
                .map_err(|e| anyhow::anyhow!("failed to copy SQLite db: {}", e))?;

            let size = std::fs::metadata(&out_path).map(|m| m.len()).unwrap_or(0);
            eprintln!("backup complete: {} ({}) in {:.1}s", out_path, format_bytes(size), start.elapsed().as_secs_f64());
        }

        "rocksdb" => {
            eprintln!("backup: creating RocksDB checkpoint → {}", output);
            rocksdb_backup(db_url, output)?;
            eprintln!("backup complete: {} in {:.1}s", output, start.elapsed().as_secs_f64());
        }

        "foundationdb" => {
            eprintln!("backup: FoundationDB backup must be performed manually using fdbbackup.");
            eprintln!("  fdbbackup start -d file://<backup-dir> -C /etc/foundationdb/fdb.cluster");
            eprintln!("  fdbbackup status -C /etc/foundationdb/fdb.cluster");
        }

        other => {
            return Err(anyhow::anyhow!("unsupported backend for backup: {}", other));
        }
    }

    Ok(())
}

#[cfg(feature = "rocksdb")]
fn rocksdb_backup(db_url: &str, output: &str) -> anyhow::Result<()> {
    let db_path = db_url.trim_start_matches("rocksdb://");
    let opts = rocksdb::Options::default();
    let db = rocksdb::DB::open_for_read_only(&opts, db_path, false)
        .map_err(|e| anyhow::anyhow!("failed to open RocksDB: {}", e))?;
    let backup_opts = rocksdb::backup::BackupEngineOptions::new(output)
        .map_err(|e| anyhow::anyhow!("backup engine options: {}", e))?;
    let env = rocksdb::Env::new()
        .map_err(|e| anyhow::anyhow!("rocksdb env: {}", e))?;
    let mut engine = rocksdb::backup::BackupEngine::open(&backup_opts, &env)
        .map_err(|e| anyhow::anyhow!("failed to open backup engine: {}", e))?;
    engine
        .create_new_backup(&db)
        .map_err(|e| anyhow::anyhow!("backup failed: {}", e))?;
    Ok(())
}

#[cfg(not(feature = "rocksdb"))]
fn rocksdb_backup(_db_url: &str, _output: &str) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("rocksdb feature not enabled; rebuild with --features rocksdb"))
}

// ---------------------------------------------------------------------------
// db restore
// ---------------------------------------------------------------------------

async fn db_restore(db_url: &str, schema: &str, input: &str, yes: bool) -> anyhow::Result<()> {
    use duradx::db::backend::BackendKind;

    if !yes {
        eprintln!("WARNING: This will overwrite all data in schema '{}'. Type 'yes' to confirm: ", schema);
        let mut buf = String::new();
        std::io::stdin()
            .read_line(&mut buf)
            .map_err(|e| anyhow::anyhow!("failed to read input: {}", e))?;
        let t = buf.trim();
        if t != "yes" && t != "y" {
            eprintln!("restore cancelled.");
            return Ok(());
        }
    }

    let backend = BackendKind::from_url(db_url)
        .map(|k| format!("{:?}", k).to_lowercase())
        .unwrap_or_else(|| "unknown".to_string());

    let start = std::time::Instant::now();

    match backend.as_str() {
        "postgres" | "cockroachdb" => {
            // Detect format: .gz → decompress first, .dump → pg_restore, .sql → psql.
            if input.ends_with(".dump.gz") || input.ends_with(".sql.gz") {
                return Err(anyhow::anyhow!(
                    "decompress the backup first: gunzip '{}' then re-run", input
                ));
            }
            let which_restore = std::process::Command::new("which")
                .arg("pg_restore")
                .output();
            if input.ends_with(".dump") {
                if which_restore.map(|o| !o.status.success()).unwrap_or(true) {
                    return Err(anyhow::anyhow!("pg_restore not found on PATH"));
                }
                eprintln!("restore: pg_restore -d <url> {}", input);
                let status = std::process::Command::new("pg_restore")
                    .args(["-d", db_url, input])
                    .status()
                    .map_err(|e| anyhow::anyhow!("pg_restore failed: {}", e))?;
                if !status.success() {
                    return Err(anyhow::anyhow!("pg_restore exited with error"));
                }
            } else {
                // Assume .sql plain text.
                let which_psql = std::process::Command::new("which").arg("psql").output();
                if which_psql.map(|o| !o.status.success()).unwrap_or(true) {
                    return Err(anyhow::anyhow!("psql not found on PATH"));
                }
                eprintln!("restore: psql < {}", input);
                let status = std::process::Command::new("sh")
                    .arg("-c")
                    .arg(format!("psql '{}' < '{}'", db_url, input))
                    .status()
                    .map_err(|e| anyhow::anyhow!("psql failed: {}", e))?;
                if !status.success() {
                    return Err(anyhow::anyhow!("psql exited with error"));
                }
            }
        }

        "sqlite" => {
            let db_path = db_url
                .trim_start_matches("sqlite://")
                .trim_start_matches("sqlite:");
            eprintln!("restore: copying {} → {}", input, db_path);
            std::fs::copy(input, db_path)
                .map_err(|e| anyhow::anyhow!("failed to copy backup: {}", e))?;
        }

        "rocksdb" => {
            rocksdb_restore(db_url, input)?;
        }

        "foundationdb" => {
            eprintln!("restore: FoundationDB restore must be performed manually using fdbrestore.");
            eprintln!("  fdbrestore start -r file://<backup-dir> -C /etc/foundationdb/fdb.cluster");
            return Ok(());
        }

        other => {
            return Err(anyhow::anyhow!("unsupported backend for restore: {}", other));
        }
    }

    eprintln!("restore complete in {:.1}s", start.elapsed().as_secs_f64());
    Ok(())
}

#[cfg(feature = "rocksdb")]
fn rocksdb_restore(db_url: &str, backup_dir: &str) -> anyhow::Result<()> {
    let db_path = db_url.trim_start_matches("rocksdb://");
    let backup_opts = rocksdb::backup::BackupEngineOptions::new(backup_dir)
        .map_err(|e| anyhow::anyhow!("backup engine options: {}", e))?;
    let env = rocksdb::Env::new()
        .map_err(|e| anyhow::anyhow!("rocksdb env: {}", e))?;
    let mut engine = rocksdb::backup::BackupEngine::open(&backup_opts, &env)
        .map_err(|e| anyhow::anyhow!("failed to open backup engine: {}", e))?;
    let restore_opts = rocksdb::backup::RestoreOptions::default();
    engine
        .restore_from_latest_backup(db_path, db_path, &restore_opts)
        .map_err(|e| anyhow::anyhow!("restore failed: {}", e))?;
    Ok(())
}

#[cfg(not(feature = "rocksdb"))]
fn rocksdb_restore(_db_url: &str, _backup_dir: &str) -> anyhow::Result<()> {
    Err(anyhow::anyhow!("rocksdb feature not enabled; rebuild with --features rocksdb"))
}

// ---------------------------------------------------------------------------
// db seed
// ---------------------------------------------------------------------------

async fn db_seed(
    db_url: &str,
    schema: &str,
    file: &str,
    reset: bool,
    strict: bool,
) -> anyhow::Result<()> {
    if reset {
        eprintln!("seed --reset: dropping schema...");
        db_drop(db_url, schema, true).await?;
        eprintln!("seed --reset: running migrations...");
        db_migrate(db_url, schema, false, None, None, None, None).await?;
    }

    let conflict = ConflictStrategy::Skip;
    let code = db_import(db_url, schema, file, conflict, false).await;

    match code {
        Ok(_) => {
            eprintln!("seed complete");
            Ok(())
        }
        Err(e) => {
            if strict {
                Err(e)
            } else {
                eprintln!("seed warning: {}", e);
                Ok(())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// db drop
// ---------------------------------------------------------------------------

async fn db_drop(db_url: &str, schema: &str, yes: bool) -> anyhow::Result<()> {
    if !yes {
        eprintln!(
            "WARNING: This will drop all DuraDX schema objects in '{}'. Type 'yes' to confirm: ",
            schema
        );
        let mut buf = String::new();
        std::io::stdin()
            .read_line(&mut buf)
            .map_err(|e| anyhow::anyhow!("failed to read input: {}", e))?;
        let t = buf.trim();
        if t != "yes" && t != "y" {
            eprintln!("drop cancelled.");
            return Ok(());
        }
    }

    let db = get_system_db(db_url, schema).await?;
    db.reset()
        .await
        .map_err(|e| anyhow::anyhow!("failed to drop schema: {}", e))?;
    eprintln!("drop complete: schema '{}' removed", schema);
    Ok(())
}

// ---------------------------------------------------------------------------
// main
// ---------------------------------------------------------------------------

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();

    let log_level = if cli.verbose {
        tracing::Level::DEBUG
    } else {
        tracing::Level::INFO
    };
    tracing_subscriber::fmt()
        .with_max_level(log_level)
        .with_writer(std::io::stderr)
        .init();

    // Load config file (optional for most commands)
    let config = load_config(cli.config.as_deref());

    match cli.command {
        Commands::Version => run_version()?,

        Commands::Init { name } => {
            let project_name = name.as_deref().unwrap_or("duradx-rust-starter");
            run_init(project_name)?;
        }

        Commands::Start => {
            let cfg = config
                .as_ref()
                .ok_or_else(|| anyhow::anyhow!("duradx-config.yaml not found (required for 'start')"))?;
            run_start(cfg).await?;
        }

        Commands::Postgres { action } => match action {
            PostgresAction::Start => postgres_start().await?,
            PostgresAction::Stop => postgres_stop().await?,
        },

        Commands::Migrate { app_role } => {
            let db_url = resolve_db_url(cli.db_url.as_deref(), config.as_ref())?;
            run_migrate(&db_url, &cli.schema, app_role.as_deref(), config.as_ref()).await?;
        }

        Commands::Reset { yes } => {
            let db_url = resolve_db_url(cli.db_url.as_deref(), config.as_ref())?;
            run_reset(&db_url, &cli.schema, yes).await?;
        }

        Commands::Db { action } => {
            let db_url = resolve_db_url(cli.db_url.as_deref(), config.as_ref())?;
            let schema = &cli.schema;
            match action {
                DbAction::Migrate { dry_run, target, app_migrations, app_role } => {
                    let code = db_migrate(
                        &db_url, schema, dry_run, target,
                        app_migrations.as_deref(), app_role.as_deref(),
                        config.as_ref(),
                    ).await?;
                    std::process::exit(code);
                }
                DbAction::Status { json } => {
                    db_status(&db_url, schema, json).await?;
                }
                DbAction::Export { output, format, table, filter_status, since } => {
                    let fmt = ExportFormat::from_str(&format)?;
                    db_export(&db_url, schema, &output, fmt, table.as_deref(), filter_status.as_deref(), since).await?;
                }
                DbAction::Import { input, conflict, dry_run } => {
                    let strategy = ConflictStrategy::from_str(&conflict)?;
                    let code = db_import(&db_url, schema, &input, strategy, dry_run).await?;
                    std::process::exit(code);
                }
                DbAction::Backup { output, compress } => {
                    db_backup(&db_url, schema, &output, compress).await?;
                }
                DbAction::Restore { input, yes } => {
                    db_restore(&db_url, schema, &input, yes).await?;
                }
                DbAction::Seed { file, reset, strict } => {
                    db_seed(&db_url, schema, &file, reset, strict).await?;
                }
                DbAction::Drop { yes } => {
                    db_drop(&db_url, schema, yes).await?;
                }
                DbAction::Reset { yes } => {
                    db_drop(&db_url, schema, yes).await?;
                    db_migrate(&db_url, schema, false, None, None, None, config.as_ref()).await?;
                }
            }
        }

        Commands::Workflow { action } => {
            let db_url = resolve_db_url(cli.db_url.as_deref(), config.as_ref())?;
            let schema = &cli.schema;

            match action {
                WorkflowAction::List {
                    limit,
                    offset,
                    name,
                    user,
                    status,
                    application_version,
                    start_time,
                    end_time,
                    queue,
                    queues_only,
                    sort_desc,
                } => {
                    workflow_list(
                        &db_url,
                        schema,
                        limit,
                        offset,
                        name,
                        user,
                        status,
                        application_version,
                        start_time,
                        end_time,
                        queue,
                        queues_only,
                        sort_desc,
                    )
                    .await?
                }
                WorkflowAction::Get { workflow_id } => {
                    workflow_get(&db_url, schema, &workflow_id).await?
                }
                WorkflowAction::Steps { workflow_id } => {
                    workflow_steps(&db_url, schema, &workflow_id).await?
                }
                WorkflowAction::Cancel { workflow_id } => {
                    workflow_cancel(&db_url, schema, &workflow_id).await?
                }
                WorkflowAction::Resume { workflow_id } => {
                    workflow_resume(&db_url, schema, &workflow_id).await?
                }
                WorkflowAction::Fork {
                    workflow_id,
                    step,
                    application_version,
                    forked_workflow_id,
                } => {
                    workflow_fork(
                        &db_url,
                        schema,
                        &workflow_id,
                        step,
                        application_version,
                        forked_workflow_id,
                    )
                    .await?
                }
                WorkflowAction::Run { file, input, wait } => {
                    workflow_run(&db_url, schema, &file, input, wait).await?
                }
                WorkflowAction::Validate { file } => {
                    workflow_validate(&file)?
                }
            }
        }
    }

    Ok(())
}