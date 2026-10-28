//! The log service.
//!
//! Serves live build output and live runtime logs over server-sent events. It is a
//! separate process because long-lived streaming connections are the one workload the
//! Next.js tier handles badly — and because the component holding the open sockets
//! should not also hold the authorisation rules.

mod config;
mod store;
mod streams;
mod token;

use anyhow::{Context, Result};
use axum::extract::{Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::sse::{KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use config::Config;
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;
use store::Store;
use token::{Rejection, Scope};
use tokio::signal::unix::{Signal, SignalKind, signal};
use uuid::Uuid;

#[derive(Clone)]
struct Services {
    config: Arc<Config>,
    store: Store,
    kube: kube::Client,
}

#[derive(Deserialize)]
struct StreamQuery {
    token: String,
    /// Lines of history to send before following. Runtime logs only.
    #[serde(default)]
    tail: Option<i64>,
}

#[tokio::main]
async fn main() -> Result<()> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("a TLS backend was already installed"))?;

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ryokai_relay=info,warn".into()),
        )
        .init();

    let config = Config::from_env().context("reading configuration")?;
    let store = Store::connect(&config.database_url)?;
    let kube = kube::Client::try_default()
        .await
        .context("connecting to the Kubernetes API")?;

    let listen = config.listen.clone();
    let services = Services {
        config: Arc::new(config),
        store,
        kube,
    };

    let app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/v1/builds/{deployment_id}/log", get(build_log))
        .route("/v1/environments/{environment_id}/log", get(runtime_log))
        .with_state(services);

    let listener = tokio::net::TcpListener::bind(&listen)
        .await
        .with_context(|| format!("binding {listen}"))?;

    tracing::info!(%listen, "relay listening");

    // Registered here, where a failure can be reported, rather than inside the
    // shutdown future where the only option would be to panic.
    let interrupt = signal(SignalKind::interrupt()).context("listening for SIGINT")?;
    let terminate = signal(SignalKind::terminate()).context("listening for SIGTERM")?;

    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown(interrupt, terminate))
        .await
        .context("serving")?;

    tracing::info!("stopping");
    Ok(())
}

async fn shutdown(mut interrupt: Signal, mut terminate: Signal) {
    tokio::select! {
        _ = interrupt.recv() => {}
        _ = terminate.recv() => {}
    }
}

/// Liveness only, and deliberately not a database check: a log service that reports
/// itself dead because Postgres blinked gets restarted, dropping every open stream.
async fn healthz() -> Json<serde_json::Value> {
    Json(serde_json::json!({ "status": "ok" }))
}

/// Readiness, which does check the database — a process that cannot read log lines has
/// no business receiving new streams.
async fn readyz(State(services): State<Services>) -> Response {
    if services.store.reachable().await {
        return Json(serde_json::json!({ "status": "ready" })).into_response();
    }

    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({ "status": "database unreachable" })),
    )
        .into_response()
}

async fn build_log(
    State(services): State<Services>,
    Path(deployment_id): Path<Uuid>,
    Query(query): Query<StreamQuery>,
) -> Response {
    if let Err(rejection) = authorise(&services, &query.token, Scope::Build, deployment_id) {
        return refusal(rejection, &services);
    }

    let stream = streams::build_log(services.store.clone(), deployment_id);

    with_cors(
        Sse::new(stream)
            .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
            .into_response(),
        &services,
    )
}

async fn runtime_log(
    State(services): State<Services>,
    Path(environment_id): Path<Uuid>,
    Query(query): Query<StreamQuery>,
) -> Response {
    if let Err(rejection) = authorise(&services, &query.token, Scope::Environment, environment_id) {
        return refusal(rejection, &services);
    }

    // Bounded: a request for a million lines of history is a request to read a
    // million lines out of the kubelet.
    let tail = query.tail.unwrap_or(200).clamp(1, 2_000);

    let stream = streams::runtime_log(
        services.store.clone(),
        services.kube.clone(),
        environment_id,
        tail,
    )
    .await;

    with_cors(
        Sse::new(stream)
            // Keep-alives matter more here than for builds: a quiet application sends
            // nothing, and proxies close connections that look idle.
            .keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
            .into_response(),
        &services,
    )
}

fn authorise(
    services: &Services,
    token: &str,
    scope: Scope,
    subject: Uuid,
) -> Result<(), Rejection> {
    let now = chrono::Utc::now().timestamp();
    token::verify(token, &services.config.token_key, scope, subject, now).map(|_| ())
}

/// One status for every refusal, with the reason only in the logs.
///
/// Distinguishing "expired" from "wrong resource" in the response would tell anyone
/// holding a stale URL which part of it to change.
fn refusal(rejection: Rejection, services: &Services) -> Response {
    tracing::debug!(?rejection, "refused a stream");

    with_cors(
        (
            StatusCode::FORBIDDEN,
            Json(serde_json::json!({ "error": { "code": "forbidden" } })),
        )
            .into_response(),
        services,
    )
}

/// Allows exactly the dashboard's origin.
///
/// No credentials and no wildcard: the token is in the URL, so nothing here depends on
/// a cookie, and a wildcard would let any page open a customer's log stream if it ever
/// learned a URL.
fn with_cors(mut response: Response, services: &Services) -> Response {
    if let Ok(origin) = HeaderValue::from_str(&services.config.app_origin) {
        response
            .headers_mut()
            .insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    }
    response
        .headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));

    response
}
