//! `POST /api/webhooks/github`.
//!
//! Verifies the signature and writes the event down, and nothing else. GitHub is a
//! cross-site caller by definition; it sends no `Origin` and no session cookie, so the
//! same-origin check lets it through, and the signature is what authenticates it.

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use loco_rs::{app::AppContext, controller::Routes};

use super::error::{ApiError, Result};
use crate::backend::{
    integrations::github::{Github, webhook},
    services::github as github_service,
};

pub fn routes() -> Routes {
    Routes::new().add("/api/webhooks/github", axum::routing::post(receive))
}

async fn receive(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response> {
    let github = Github::from_context(&ctx);
    let Some(config) = github.config() else {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "github_not_configured",
        ));
    };
    let header = |name: &str| headers.get(name).and_then(|value| value.to_str().ok());

    if !webhook::signature_is_valid(&config.webhook_secret, &body, header("x-hub-signature-256")) {
        // A stream of these means a misconfigured secret or someone probing the
        // endpoint, and both are worth knowing about.
        tracing::warn!("rejected a GitHub webhook with an invalid signature");
        return Err(ApiError::new(StatusCode::FORBIDDEN, "invalid_signature"));
    }
    let delivery_id = header("x-github-delivery").unwrap_or_default();
    if delivery_id.is_empty() || delivery_id.len() > 100 {
        return Err(ApiError::new(
            StatusCode::BAD_REQUEST,
            "missing_delivery_id",
        ));
    }
    let payload: serde_json::Value = serde_json::from_slice(&body)
        .map_err(|_| ApiError::new(StatusCode::BAD_REQUEST, "invalid_json"))?;

    if let Some(event) = webhook::parse(header("x-github-event").unwrap_or_default(), &payload) {
        github_service::record_event(&ctx.db, delivery_id, &event).await?;
    }
    Ok(StatusCode::NO_CONTENT.into_response())
}
