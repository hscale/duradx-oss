//! Axum middleware for API bearer-token authentication.

use axum::extract::Request;
use axum::http::StatusCode;
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Extension;

use super::ApiAuth;

/// Axum middleware that enforces bearer-token authentication.
///
/// When the configured [`ApiAuth`] is `BearerToken`, the middleware extracts
/// the `Authorization: Bearer <token>` header and compares against the
/// configured token. Returns 401 Unauthorized if the token is missing or
/// does not match.
///
/// When `ApiAuth::None`, all requests pass through without authentication.
///
/// # Usage
///
/// ```ignore
/// use axum::middleware;
/// use axum::Extension;
///
/// let app = Router::new()
///     .route("/api", get(handler))
///     .layer(middleware::from_fn(auth_middleware))
///     .layer(Extension(ApiAuth::BearerToken("secret".into())));
/// ```
pub async fn auth_middleware(
    Extension(api_auth): Extension<ApiAuth>,
    request: Request,
    next: Next,
) -> Response {
    match &api_auth {
        ApiAuth::None => next.run(request).await,
        ApiAuth::BearerToken(expected_token) => {
            let auth_header = request
                .headers()
                .get(axum::http::header::AUTHORIZATION)
                .and_then(|v| v.to_str().ok());

            match auth_header.and_then(|v| v.strip_prefix("Bearer ")) {
                Some(token) => {
                    if token == expected_token.as_str() {
                        next.run(request).await
                    } else {
                        (StatusCode::UNAUTHORIZED, "Invalid bearer token").into_response()
                    }
                }
                _ => (StatusCode::UNAUTHORIZED, "Missing or invalid Authorization header").into_response(),
            }
        }
    }
}
