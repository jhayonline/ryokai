//! `capture`: takes pictures of live sites for `lens`.
//!
//! The library holds the service; `main.rs` only reads settings and serves it.
//!
//! `POST /v1/pictures` with `{"url": …, "upload_url": …}` loads the site in a fresh
//! browser context, uploads a WebP of its first screen to `upload_url`, and answers
//! with the picture's size, or with a reason a person can read.
//!
//! Configuration:
//! - `CAPTURE_LISTEN` (default `0.0.0.0:8090`)
//! - `CAPTURE_STORAGE_ORIGIN`: the only origin pictures may be uploaded to
//! - `CAPTURE_CHROME` (optional): the Chromium executable
//! - `CAPTURE_MAX_PICTURES` (default 200): pictures before the process exits to be
//!   restarted fresh
//! - `CAPTURE_CONCURRENCY` (default 2)
//! - `CAPTURE_ALLOW_PRIVATE` (tests only): picture localhost

pub mod browser;
pub mod guard;

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use anyhow::{Context as _, Result};
use axum::{Json, Router, extract::State, http::StatusCode, routing::post};
use serde::{Deserialize, Serialize};
use tokio::sync::{Notify, Semaphore};

use crate::browser::Warm;

/// Everything about one picture must finish inside this, upload included.
const DEADLINE: Duration = Duration::from_secs(30);

#[derive(Debug, Deserialize)]
struct PictureRequest {
    url: String,
    upload_url: String,
}

#[derive(Debug, Serialize)]
struct PictureAnswer {
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    width: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    height: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    bytes: Option<usize>,
    millis: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    reason: Option<String>,
}

/// The service's shared state.
pub struct Service {
    browser: Warm,
    http: reqwest::Client,
    storage_origin: String,
    allow_private: bool,
    permits: Semaphore,
    taken: AtomicU64,
    max_pictures: u64,
    retire: Notify,
}

impl std::fmt::Debug for Service {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Service").finish_non_exhaustive()
    }
}

fn refused(started: Instant, reason: String) -> (StatusCode, Json<PictureAnswer>) {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(PictureAnswer {
            ok: false,
            width: None,
            height: None,
            bytes: None,
            millis: elapsed(started),
            reason: Some(reason),
        }),
    )
}

#[allow(clippy::cast_possible_truncation)]
fn elapsed(started: Instant) -> u64 {
    started.elapsed().as_millis() as u64
}

async fn picture(
    State(service): State<Arc<Service>>,
    Json(request): Json<PictureRequest>,
) -> (StatusCode, Json<PictureAnswer>) {
    let started = Instant::now();
    let site = match guard::check_site(&request.url, service.allow_private).await {
        Ok(site) => site,
        Err(refusal) => return refused(started, refusal.reason().to_owned()),
    };
    let upload = match guard::check_upload(&request.upload_url, &service.storage_origin) {
        Ok(upload) => upload,
        Err(refusal) => return refused(started, refusal.reason().to_owned()),
    };
    let Ok(_permit) = service.permits.acquire().await else {
        return refused(started, "The picture service is shutting down".to_owned());
    };

    let work = async {
        let picture = service.browser.picture(&site).await.map_err(|failure| {
            if let browser::Failure::Browser(error) = &failure {
                tracing::warn!(error = %error, "browser failure");
            }
            failure.reason()
        })?;
        let response = service
            .http
            .put(upload)
            .header("content-type", "image/webp")
            .body(picture.webp.clone())
            .send()
            .await
            .map_err(|_| "The picture could not be stored".to_owned())?;
        if !response.status().is_success() {
            tracing::warn!(status = %response.status(), "storage refused the upload");
            return Err("The picture could not be stored".to_owned());
        }
        Ok::<_, String>(picture)
    };
    let outcome = match tokio::time::timeout(DEADLINE, work).await {
        Ok(outcome) => outcome,
        Err(_) => Err("It took longer than 30 seconds to load".to_owned()),
    };

    if service.taken.fetch_add(1, Ordering::SeqCst) + 1 >= service.max_pictures {
        service.retire.notify_one();
    }
    match outcome {
        Ok(picture) => (
            StatusCode::OK,
            Json(PictureAnswer {
                ok: true,
                width: Some(picture.width),
                height: Some(picture.height),
                bytes: Some(picture.webp.len()),
                millis: elapsed(started),
                reason: None,
            }),
        ),
        Err(reason) => refused(started, reason),
    }
}

fn setting(name: &str, default: &str) -> String {
    std::env::var(name).unwrap_or_else(|_| default.to_owned())
}

/// Settings for [`router`].
#[derive(Debug, Clone)]
pub struct Settings {
    pub storage_origin: String,
    pub chrome: Option<String>,
    pub allow_private: bool,
    pub concurrency: usize,
    pub max_pictures: u64,
}

impl Settings {
    /// Reads the `CAPTURE_*` variables.
    ///
    /// # Errors
    ///
    /// Returns an error when `CAPTURE_STORAGE_ORIGIN` is missing.
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            storage_origin: std::env::var("CAPTURE_STORAGE_ORIGIN")
                .context("CAPTURE_STORAGE_ORIGIN is required")?,
            chrome: std::env::var("CAPTURE_CHROME").ok(),
            allow_private: std::env::var("CAPTURE_ALLOW_PRIVATE").is_ok_and(|value| value == "1"),
            concurrency: setting("CAPTURE_CONCURRENCY", "2").parse().unwrap_or(2),
            max_pictures: setting("CAPTURE_MAX_PICTURES", "200")
                .parse()
                .unwrap_or(200),
        })
    }
}

/// Starts the browser and builds the HTTP routes, with the state needed to retire.
///
/// # Errors
///
/// Returns an error if Chromium cannot be started.
pub async fn router(settings: Settings) -> Result<(Router, Arc<Service>)> {
    let service = Arc::new(Service {
        browser: Warm::launch(settings.chrome.as_deref()).await?,
        http: reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .build()?,
        storage_origin: settings.storage_origin,
        allow_private: settings.allow_private,
        permits: Semaphore::new(settings.concurrency),
        taken: AtomicU64::new(0),
        max_pictures: settings.max_pictures,
        retire: Notify::new(),
    });
    let app = Router::new()
        .route("/v1/pictures", post(picture))
        .route("/healthz", axum::routing::get(|| async { "ok" }))
        .with_state(Arc::clone(&service));
    Ok((app, service))
}

impl Service {
    /// Resolves once the service has taken its budget of pictures.
    pub async fn retired(&self) {
        self.retire.notified().await;
    }
}
