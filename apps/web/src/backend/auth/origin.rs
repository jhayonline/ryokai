//! Cross-site request forgery protection.
//!
//! A state-changing request is refused when it comes from another origin. Browsers
//! send `Origin` on every cross-origin `POST`, so a mismatch is refused outright,
//! with or without cookies; that also stops login CSRF, where a page signs a victim
//! into an attacker's account. A request that carries session cookies but no
//! `Origin` must prove itself with a same-origin `Referer`. A request with neither
//! cookies nor `Origin` is a non-browser client and has no ambient authority to
//! abuse.

use axum::{
    extract::{Request, State},
    http::{Method, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};
use loco_rs::app::AppContext;
use serde_json::json;

use super::cookies::{ACCESS, REFRESH};

/// Middleware applied to the whole router.
pub async fn require_same_origin(
    State(ctx): State<AppContext>,
    request: Request,
    next: Next,
) -> Response {
    if is_allowed(&ctx.config.server.host, &request) {
        next.run(request).await
    } else {
        (
            StatusCode::FORBIDDEN,
            axum::Json(json!({ "error": "cross_origin" })),
        )
            .into_response()
    }
}

fn is_allowed(host: &str, request: &Request) -> bool {
    if matches!(
        *request.method(),
        Method::GET | Method::HEAD | Method::OPTIONS
    ) {
        return true;
    }
    let expected = host.trim_end_matches('/');
    let headers = request.headers();

    if let Some(origin) = headers.get(header::ORIGIN) {
        return origin.to_str().is_ok_and(|origin| origin == expected);
    }
    if !carries_session(request) {
        return true;
    }
    headers
        .get(header::REFERER)
        .and_then(|referer| referer.to_str().ok())
        .is_some_and(|referer| {
            referer == expected
                || referer
                    .strip_prefix(expected)
                    .is_some_and(|rest| rest.starts_with('/') || rest.starts_with('?'))
        })
}

fn carries_session(request: &Request) -> bool {
    request
        .headers()
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .any(|(name, _)| name == ACCESS || name == REFRESH)
}
