//! `POST /api/webhooks/payments`.
//!
//! Verifies the provider's signature against the raw bytes and appends the delivery
//! for the treasury, and nothing else. It credits nothing: the role it writes with
//! cannot touch a balance or the ledger, so even a check that was somehow wrong here
//! could not create money (docs/PAYMENTS.md).

use axum::{
    body::Bytes,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use loco_rs::{app::AppContext, controller::Routes};

use super::error::{ApiError, Result};
use crate::backend::{integrations::payments, services::billing};

pub fn routes() -> Routes {
    Routes::new().add("/api/webhooks/payments", axum::routing::post(receive))
}

async fn receive(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<Response> {
    let Some(provider) = payments::Provider::from_env() else {
        return Err(ApiError::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "payments_not_configured",
        ));
    };
    let signature = headers
        .get(provider.signature_header())
        .and_then(|value| value.to_str().ok());
    if !provider.verify(&body, signature) {
        // A forged or altered delivery, or a misconfigured secret. Both are worth
        // knowing about, and neither gets past this line.
        tracing::warn!(
            provider = provider.name(),
            "rejected a payment webhook with an invalid signature"
        );
        return Err(ApiError::new(StatusCode::FORBIDDEN, "invalid_signature"));
    }
    // Signed but not about a charge (a transfer, a dispute): accepted so the provider
    // stops retrying, and not recorded.
    let Some(delivery) = payments::parse(&body) else {
        return Ok(StatusCode::OK.into_response());
    };
    let fresh = billing::record_delivery(&ctx.db, provider.name(), &delivery).await?;
    tracing::info!(
        reference = %delivery.reference,
        status = %delivery.status,
        duplicate = !fresh,
        "payment delivery recorded"
    );
    Ok(StatusCode::OK.into_response())
}
