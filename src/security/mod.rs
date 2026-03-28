pub mod auth;
pub mod rbac;

/// API authentication configuration.
#[derive(Debug, Clone)]
pub enum ApiAuth {
    /// No authentication (default).
    None,
    /// Bearer token authentication.
    BearerToken(String),
}
