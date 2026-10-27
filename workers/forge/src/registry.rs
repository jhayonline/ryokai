//! Asking the registry what digest a tag resolved to.
//!
//! The build pushes by tag; an artifact is recorded by digest. Resolving it here,
//! against the registry, rather than parsing it out of the build log means the
//! recorded digest is what the registry actually holds — the log is a convenience and
//! its format belongs to someone else.

use anyhow::{Context, Result, bail};

/// Media types a manifest may come back as. Sent together so the registry does not
/// substitute a v1 manifest with a different digest.
const ACCEPT: &str = "application/vnd.oci.image.index.v1+json, \
     application/vnd.oci.image.manifest.v1+json, \
     application/vnd.docker.distribution.manifest.list.v2+json, \
     application/vnd.docker.distribution.manifest.v2+json";

pub struct Registry {
    base: String,
    client: reqwest::Client,
}

impl Registry {
    pub fn new(base: &str) -> Result<Self> {
        Ok(Self {
            base: base.trim_end_matches('/').to_owned(),
            client: reqwest::Client::builder()
                .timeout(std::time::Duration::from_secs(30))
                .build()
                .context("building the registry client")?,
        })
    }

    /// The `sha256:…` digest for a tag.
    pub async fn digest(&self, repository: &str, tag: &str) -> Result<String> {
        let url = format!("{}/v2/{repository}/manifests/{tag}", self.base);

        let response = self
            .client
            .head(&url)
            .header(reqwest::header::ACCEPT, ACCEPT)
            .send()
            .await
            .with_context(|| format!("asking the registry for {repository}:{tag}"))?;

        if !response.status().is_success() {
            bail!(
                "the registry answered {} for {repository}:{tag}",
                response.status()
            );
        }

        // The registry computes this over the exact bytes it stored, which is why it
        // is asked for rather than derived locally.
        let digest = response
            .headers()
            .get("docker-content-digest")
            .and_then(|value| value.to_str().ok())
            .map(str::to_owned);

        match digest {
            Some(digest) if digest.starts_with("sha256:") => Ok(digest),
            Some(other) => bail!("the registry returned an unexpected digest: {other}"),
            None => bail!("the registry did not return a digest for {repository}:{tag}"),
        }
    }
}
