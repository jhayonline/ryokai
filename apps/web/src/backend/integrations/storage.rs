//! Reading objects (site pictures) from the platform's object storage.
//!
//! Storage is inside the cluster and not reachable from a browser, so the web app
//! fetches an object for a visitor it has already authorized and passes it through.
//! Optional configuration: without it pictures are simply not shown, and the
//! project page draws its fallback.

use std::{sync::Arc, time::Duration};

use loco_rs::app::AppContext;
use rusty_s3::{Bucket, Credentials, S3Action as _, UrlStyle};

pub struct Storage {
    bucket: Bucket,
    credentials: Credentials,
    http: reqwest::Client,
}

impl std::fmt::Debug for Storage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Storage").finish_non_exhaustive()
    }
}

impl Storage {
    /// Storage at `endpoint`, path-style. `None` for an endpoint that is not a URL.
    #[must_use]
    pub fn new(
        endpoint: &str,
        bucket: &str,
        region: &str,
        key: &str,
        secret: &str,
    ) -> Option<Self> {
        let endpoint = reqwest::Url::parse(endpoint).ok()?;
        Some(Self {
            bucket: Bucket::new(
                endpoint,
                UrlStyle::Path,
                bucket.to_owned(),
                region.to_owned(),
            )
            .ok()?,
            credentials: Credentials::new(key, secret),
            http: reqwest::Client::builder()
                .timeout(Duration::from_secs(10))
                .build()
                .ok()?,
        })
    }

    /// Reads `RYOKAI_STORAGE_ENDPOINT`, `RYOKAI_STORAGE_BUCKET` (default `ryokai`),
    /// `RYOKAI_STORAGE_REGION` (default `us-east-1`), `RYOKAI_STORAGE_ACCESS_KEY` and
    /// `RYOKAI_STORAGE_SECRET_KEY`. `None` unless all the required ones are set.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        Self::new(
            &var("RYOKAI_STORAGE_ENDPOINT")?,
            &var("RYOKAI_STORAGE_BUCKET").unwrap_or_else(|| "ryokai".to_owned()),
            &var("RYOKAI_STORAGE_REGION").unwrap_or_else(|| "us-east-1".to_owned()),
            &var("RYOKAI_STORAGE_ACCESS_KEY")?,
            &var("RYOKAI_STORAGE_SECRET_KEY")?,
        )
    }

    /// The configured storage, if any.
    #[must_use]
    pub fn from_context(ctx: &AppContext) -> Option<Arc<Self>> {
        ctx.shared_store.get::<Arc<Self>>()
    }

    /// The object's bytes, or `None` when it is missing or storage cannot be read.
    pub async fn get(&self, key: &str) -> Option<Vec<u8>> {
        let url = self
            .bucket
            .get_object(Some(&self.credentials), key)
            .sign(Duration::from_secs(60));
        let response = self.http.get(url).send().await.ok()?;
        if !response.status().is_success() {
            tracing::warn!(status = %response.status(), "storage did not return an object");
            return None;
        }
        response.bytes().await.ok().map(|bytes| bytes.to_vec())
    }
}
