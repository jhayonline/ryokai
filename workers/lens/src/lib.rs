//! `lens`: pictures of live sites.
//!
//! Every second it queues a picture for each production deployment that has just
//! gone live, then works through the queue: sign an upload URL, ask `capture` to take
//! the picture, record the result. A picture never delays a release; this all happens
//! after the deployment is `live`.

pub mod storage;
pub mod store;

use std::time::Duration;

use anyhow::Result;
use serde::Deserialize;

use crate::{
    storage::Storage,
    store::{Claimed, Store, object_key},
};

/// What `capture` answers.
#[derive(Debug, Deserialize)]
struct Answer {
    ok: bool,
    width: Option<i32>,
    height: Option<i32>,
    millis: Option<u64>,
    reason: Option<String>,
}

/// Talks to `capture`.
#[derive(Debug, Clone)]
pub struct Camera {
    http: reqwest::Client,
    endpoint: String,
    sites_port: Option<u16>,
}

impl Camera {
    /// # Errors
    ///
    /// Returns an error if the HTTP client cannot be built.
    pub fn new(endpoint: &str) -> Result<Self> {
        Ok(Self {
            // A little over `capture`'s own 30-second deadline.
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(40))
                .build()?,
            endpoint: endpoint.trim_end_matches('/').to_owned(),
            sites_port: None,
        })
    }

    /// Sites are published on this port rather than 443, as a local cluster's are
    /// (9443). Without it every picture of a local site is of a refused connection.
    #[must_use]
    pub const fn with_sites_port(mut self, port: Option<u16>) -> Self {
        self.sites_port = port;
        self
    }

    /// Where a site with this hostname is loaded from.
    #[must_use]
    pub fn site_url(&self, hostname: &str) -> String {
        match self.sites_port {
            Some(port) if port != 443 => format!("https://{hostname}:{port}/"),
            _ => format!("https://{hostname}/"),
        }
    }
}

/// Takes one claimed picture and records the outcome. Returns whether it succeeded.
///
/// # Errors
///
/// Returns an error only when the outcome cannot be recorded.
pub async fn take(
    store: &Store,
    storage: &Storage,
    camera: &Camera,
    claimed: &Claimed,
) -> Result<bool> {
    if claimed.hostname.is_empty() {
        store
            .failed(claimed.id, "The site has no address yet")
            .await?;
        return Ok(false);
    }
    let key = object_key(claimed.environment_id, claimed.id);
    let request = serde_json::json!({
        "url": camera.site_url(&claimed.hostname),
        "upload_url": storage.upload_url(&key).as_str(),
    });
    let answer = match camera
        .http
        .post(format!("{}/v1/pictures", camera.endpoint))
        .json(&request)
        .send()
        .await
    {
        Ok(response) => response.json::<Answer>().await.ok(),
        Err(error) => {
            tracing::warn!(%error, "capture could not be reached");
            None
        }
    };
    match answer {
        Some(Answer {
            ok: true,
            width: Some(width),
            height: Some(height),
            millis,
            ..
        }) => {
            store.captured(claimed.id, &key, width, height).await?;
            tracing::info!(preview = %claimed.id, ?millis, "pictured");
            Ok(true)
        }
        Some(Answer {
            reason: Some(reason),
            ..
        }) => {
            store.failed(claimed.id, &reason).await?;
            Ok(false)
        }
        _ => {
            store
                .failed(claimed.id, "The picture service is unavailable")
                .await?;
            Ok(false)
        }
    }
}

/// One pass: requeue abandoned pictures, notice new releases, then take everything
/// queued. Returns how many were taken.
///
/// # Errors
///
/// Returns the database error.
pub async fn pass(store: &Store, storage: &Storage, camera: &Camera) -> Result<usize> {
    store.requeue_abandoned().await?;
    store.notice_live().await?;
    let mut taken = 0;
    while let Some(claimed) = store.claim().await? {
        take(store, storage, camera, &claimed).await?;
        taken += 1;
    }
    Ok(taken)
}

#[cfg(test)]
mod tests {
    use super::Camera;

    #[test]
    fn a_site_is_loaded_on_the_port_sites_are_published_on() {
        let camera = Camera::new("http://capture:8090").unwrap_or_else(|_| unreachable!());
        assert_eq!(camera.site_url("a.ryokai.app"), "https://a.ryokai.app/");
        let local = camera.with_sites_port(Some(9443));
        assert_eq!(
            local.site_url("a.ryokai.localhost"),
            "https://a.ryokai.localhost:9443/"
        );
        assert_eq!(
            local.with_sites_port(Some(443)).site_url("a.ryokai.app"),
            "https://a.ryokai.app/"
        );
    }
}
