//! The landing page's price form. An ordinary form, so that it works while the app is
//! still downloading: the answer is a place on the page that says what happened.

use axum::{
    Form,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Redirect, Response},
};
use loco_rs::prelude::*;
use serde::Deserialize;

use crate::backend::{
    auth::extract::request_context,
    integrations::rate_limit::{Policy, RateLimiter},
    services::price_alerts,
};

const SAVED: &str = "/#price-alerts-saved";
const INVALID: &str = "/#price-alerts-invalid";
const FAILED: &str = "/#price-alerts-failed";

pub fn routes() -> Routes {
    Routes::new().add("/api/price-alerts", axum::routing::post(add))
}

#[derive(Deserialize)]
struct PriceAlert {
    #[serde(default)]
    name: String,
    #[serde(default)]
    email: String,
}

async fn add(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Form(body): Form<PriceAlert>,
) -> Response {
    Redirect::to(answer(&ctx, &headers, &body).await).into_response()
}

async fn answer(ctx: &AppContext, headers: &HeaderMap, body: &PriceAlert) -> &'static str {
    let Some(email) = price_alerts::address(&body.email) else {
        return INVALID;
    };
    let visitor = request_context(headers).ip_address.unwrap_or_default();
    let allowed = RateLimiter::from_context(ctx)
        .consume(Policy::PriceAlert, &visitor)
        .await
        .allowed;
    if !allowed {
        return FAILED;
    }
    match price_alerts::add(&ctx.db, &email, &body.name).await {
        Ok(()) => SAVED,
        Err(error) => {
            tracing::error!(%error, "a price alert could not be saved");
            FAILED
        }
    }
}
