//! Signed upload URLs for pictures.
//!
//! `capture` holds no storage key. `lens` signs one `PUT` of one object, for two
//! minutes, with the content type fixed to `image/webp`, and hands only that URL over.

use std::time::Duration;

use anyhow::{Context as _, Result};
use rusty_s3::{Bucket, Credentials, S3Action as _, UrlStyle};
use url::Url;

/// Long enough to load a slow site and upload; short enough to be worthless later.
pub const UPLOAD_TTL: Duration = Duration::from_secs(120);

pub struct Storage {
    bucket: Bucket,
    credentials: Credentials,
}

impl std::fmt::Debug for Storage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Storage").finish_non_exhaustive()
    }
}

impl Storage {
    /// # Errors
    ///
    /// Returns an error for an endpoint that is not a URL.
    pub fn new(
        endpoint: &str,
        bucket: &str,
        region: &str,
        key: &str,
        secret: &str,
    ) -> Result<Self> {
        let endpoint = Url::parse(endpoint).context("the storage endpoint is not a URL")?;
        Ok(Self {
            bucket: Bucket::new(
                endpoint,
                UrlStyle::Path,
                bucket.to_owned(),
                region.to_owned(),
            )
            .context("the storage bucket name is not usable")?,
            credentials: Credentials::new(key, secret),
        })
    }

    /// A URL that allows one `PUT` of `key` as `image/webp`, for [`UPLOAD_TTL`].
    #[must_use]
    pub fn upload_url(&self, key: &str) -> Url {
        let mut action = self.bucket.put_object(Some(&self.credentials), key);
        action.headers_mut().insert("content-type", "image/webp");
        action.sign(UPLOAD_TTL)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn an_upload_url_is_for_one_object_for_two_minutes() {
        let storage = Storage::new(
            "http://object-storage:8333",
            "ryokai",
            "us-east-1",
            "key",
            "secret",
        )
        .unwrap();
        let url = storage.upload_url("previews/a/b.webp");
        assert_eq!(url.path(), "/ryokai/previews/a/b.webp");
        let query: std::collections::HashMap<_, _> = url.query_pairs().collect();
        assert_eq!(query["X-Amz-Expires"], "120");
        assert!(query["X-Amz-SignedHeaders"].contains("content-type"));
        assert!(!url.as_str().contains("secret"));
    }
}
