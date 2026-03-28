use crate::error::{DuradxError, Result};
use crate::security::ApiAuth;
use sqlx::PgPool;
use std::env;

const DEFAULT_ADMIN_SERVER_PORT: u16 = 3001;
const DEFAULT_SYSTEM_DB_SCHEMA: &str = "duradx";
const DEFAULT_MAX_RECOVERY_ATTEMPTS: i32 = 50;

/// Configuration for initializing a duradx context.
///
/// `database_url` (or `system_db_pool`) and `app_name` are required.
#[derive(Clone)]
pub struct Config {
    /// Application name for identification (required).
    pub app_name: String,

    /// PostgreSQL connection string. Either this or `system_db_pool` is required.
    pub database_url: String,

    /// Custom system database pool. Takes precedence over `database_url` if both are provided.
    pub system_db_pool: Option<PgPool>,

    /// Database schema name (default: "duradx").
    pub database_schema: String,

    /// Enable the admin HTTP server (default: false).
    pub admin_server: bool,

    /// Port for the admin HTTP server (default: 3001).
    pub admin_server_port: u16,

    /// DuraDX Conductor service URL (optional).
    pub conductor_url: Option<String>,

    /// DuraDX Conductor API key (optional).
    pub conductor_api_key: Option<String>,

    /// Application version. If empty, computed from binary hash.
    /// Overridden by `DURADX__APPVERSION` env var.
    pub application_version: Option<String>,

    /// Executor ID. Overridden by `DURADX__VMID` env var. Defaults to "local".
    pub executor_id: Option<String>,

    /// Enable the patching system for Patch and DeprecatePatch (default: false).
    pub enable_patching: bool,

    /// Maximum recovery attempts before a workflow is moved to DLQ status (default: 50).
    pub max_recovery_attempts: i32,

    /// API authentication mode (default: ApiAuth::None).
    pub api_auth: ApiAuth,

    /// Total number of shards for workflow sharding (optional).
    /// When set, workflows are distributed across this many shards.
    pub shard_count: Option<usize>,

    /// Which shard this instance owns (optional, 0-based).
    /// Must be less than `shard_count` when both are set.
    pub shard_id: Option<usize>,
}

impl Config {
    /// Create a new Config with required fields and defaults for everything else.
    pub fn new(app_name: impl Into<String>, database_url: impl Into<String>) -> Self {
        Self {
            app_name: app_name.into(),
            database_url: database_url.into(),
            system_db_pool: None,
            database_schema: DEFAULT_SYSTEM_DB_SCHEMA.to_string(),
            admin_server: false,
            admin_server_port: DEFAULT_ADMIN_SERVER_PORT,
            conductor_url: None,
            conductor_api_key: None,
            application_version: None,
            executor_id: None,
            enable_patching: false,
            max_recovery_attempts: DEFAULT_MAX_RECOVERY_ATTEMPTS,
            api_auth: ApiAuth::None,
            shard_count: None,
            shard_id: None,
        }
    }

    /// Validate and finalize the config, applying env var overrides and defaults.
    /// Returns a new ProcessedConfig with all fields resolved.
    pub fn process(self) -> Result<ProcessedConfig> {
        if self.database_url.is_empty() && self.system_db_pool.is_none() {
            return Err(DuradxError::Initialization(
                "either database_url or system_db_pool must be provided".to_string(),
            ));
        }
        if self.app_name.is_empty() {
            return Err(DuradxError::Initialization(
                "missing required config field: app_name".to_string(),
            ));
        }

        let database_schema = if self.database_schema.is_empty() {
            DEFAULT_SYSTEM_DB_SCHEMA.to_string()
        } else {
            self.database_schema
        };

        let admin_server_port = if self.admin_server_port == 0 {
            DEFAULT_ADMIN_SERVER_PORT
        } else {
            self.admin_server_port
        };

        // Resolve application version: env var > config > patching marker > binary hash
        let application_version = if let Ok(env_ver) = env::var("DURADX__APPVERSION") {
            if !env_ver.is_empty() {
                env_ver
            } else {
                resolve_app_version(&self.application_version, self.enable_patching)
            }
        } else {
            resolve_app_version(&self.application_version, self.enable_patching)
        };

        // Resolve executor ID: env var > config > "local"
        let executor_id = if let Ok(env_id) = env::var("DURADX__VMID") {
            if !env_id.is_empty() {
                env_id
            } else {
                resolve_executor_id(&self.executor_id)
            }
        } else {
            resolve_executor_id(&self.executor_id)
        };

        let max_recovery_attempts = if self.max_recovery_attempts <= 0 {
            DEFAULT_MAX_RECOVERY_ATTEMPTS
        } else {
            self.max_recovery_attempts
        };

        Ok(ProcessedConfig {
            app_name: self.app_name,
            database_url: self.database_url,
            system_db_pool: self.system_db_pool,
            database_schema,
            admin_server: self.admin_server,
            admin_server_port,
            conductor_url: self.conductor_url,
            conductor_api_key: self.conductor_api_key,
            application_version,
            executor_id,
            enable_patching: self.enable_patching,
            max_recovery_attempts,
            api_auth: self.api_auth,
        })
    }
}

/// Validated and finalized configuration. All fields are resolved with defaults applied.
#[derive(Debug, Clone)]
pub struct ProcessedConfig {
    pub app_name: String,
    pub database_url: String,
    pub system_db_pool: Option<PgPool>,
    pub database_schema: String,
    pub admin_server: bool,
    pub admin_server_port: u16,
    pub conductor_url: Option<String>,
    pub conductor_api_key: Option<String>,
    pub application_version: String,
    pub executor_id: String,
    pub enable_patching: bool,
    pub max_recovery_attempts: i32,
    pub api_auth: ApiAuth,
}

fn resolve_app_version(configured: &Option<String>, enable_patching: bool) -> String {
    if let Some(ver) = configured {
        if !ver.is_empty() {
            return ver.clone();
        }
    }
    if enable_patching {
        return "PATCHING_ENABLED".to_string();
    }
    compute_application_version()
}

fn resolve_executor_id(configured: &Option<String>) -> String {
    match configured {
        Some(id) if !id.is_empty() => id.clone(),
        _ => "local".to_string(),
    }
}

/// Compute application version from the current executable's SHA-256 hash.
/// Falls back to "unknown" if the binary cannot be read.
fn compute_application_version() -> String {
    use sha2::{Digest, Sha256};
    use std::io::Read;

    let exe_path = match env::current_exe() {
        Ok(p) => p,
        Err(_) => return "unknown".to_string(),
    };

    let mut file = match std::fs::File::open(&exe_path) {
        Ok(f) => f,
        Err(_) => return "unknown".to_string(),
    };

    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    loop {
        match file.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => hasher.update(&buf[..n]),
            Err(_) => return "unknown".to_string(),
        }
    }

    let hash = hasher.finalize();
    hex::encode(hash)
}

/// Tiny hex encoder to avoid pulling in a separate crate.
mod hex {
    pub fn encode(bytes: impl AsRef<[u8]>) -> String {
        bytes
            .as_ref()
            .iter()
            .fold(String::with_capacity(bytes.as_ref().len() * 2), |mut s, b| {
                use std::fmt::Write;
                let _ = write!(s, "{b:02x}");
                s
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_config_defaults() {
        let config = Config::new("test-app", "postgres://localhost/test");
        assert_eq!(config.database_schema, "duradx");
        assert_eq!(config.admin_server_port, 3001);
        assert!(!config.admin_server);
        assert!(!config.enable_patching);
        assert_eq!(config.max_recovery_attempts, 50);
    }

    #[test]
    fn test_config_missing_app_name() {
        let config = Config::new("", "postgres://localhost/test");
        let result = config.process();
        assert!(result.is_err());
        match result.unwrap_err() {
            DuradxError::Initialization(msg) => {
                assert!(msg.contains("app_name"));
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn test_config_missing_database() {
        let mut config = Config::new("test-app", "");
        config.system_db_pool = None;
        let result = config.process();
        assert!(result.is_err());
        match result.unwrap_err() {
            DuradxError::Initialization(msg) => {
                assert!(msg.contains("database_url"));
            }
            other => panic!("unexpected error: {other}"),
        }
    }

    #[test]
    fn test_process_config_defaults() {
        let config = Config::new("test-app", "postgres://localhost/test");
        let processed = config.process().unwrap();
        assert_eq!(processed.database_schema, "duradx");
        assert_eq!(processed.admin_server_port, 3001);
        assert_eq!(processed.executor_id, "local");
        assert!(!processed.application_version.is_empty());
        assert_eq!(processed.max_recovery_attempts, 50);
    }

    #[test]
    fn test_process_config_explicit_version() {
        let mut config = Config::new("test-app", "postgres://localhost/test");
        config.application_version = Some("v1.2.3".to_string());
        let processed = config.process().unwrap();
        assert_eq!(processed.application_version, "v1.2.3");
    }

    #[test]
    fn test_process_config_patching_enabled() {
        let mut config = Config::new("test-app", "postgres://localhost/test");
        config.enable_patching = true;
        let processed = config.process().unwrap();
        assert_eq!(processed.application_version, "PATCHING_ENABLED");
    }

    #[test]
    fn test_hex_encode() {
        assert_eq!(hex::encode([0xde, 0xad, 0xbe, 0xef]), "deadbeef");
        assert_eq!(hex::encode([0x00, 0xff]), "00ff");
    }
}