//! Configuration, read once at startup.

use anyhow::{Context, Result, bail};

#[derive(Debug, Clone)]
pub struct Config {
    /// Connects as ryokai_forge, which reads across workspaces and can create
    /// artifacts but not revisions.
    pub database_url: String,

    /// Deployments in other regions belong to other builders.
    pub region: String,

    /// The buildpack builder image, as the cluster can pull it.
    pub builder_image: String,

    /// The builder image's user. Must match it exactly; see `job::BuilderUser`.
    pub builder_user: crate::job::BuilderUser,

    /// Bun's image, for frontends built before the buildpacks run. Published for amd64
    /// and arm64; Debian-based, so it has the shell the step runs in.
    pub bun_image: String,

    /// Where images are pushed, as the build Job sees it. Inside the cluster this is a
    /// service or container name, which is why it differs from `registry_api`.
    pub registry_push_host: String,

    /// Where this process asks the registry for a digest. Differs from the push host
    /// whenever the builder runs somewhere the worker does not — which is every
    /// local development setup.
    pub registry_api: String,

    /// Registries the lifecycle may use over plain HTTP. Empty in production.
    pub insecure_registries: Vec<String>,

    pub poll_seconds: u64,
}

impl Config {
    pub fn from_env() -> Result<Self> {
        Ok(Self {
            database_url: required("RYOKAI_FORGE_DATABASE_URL")?,
            region: optional("RYOKAI_REGION", "accra-1"),
            builder_image: optional(
                "RYOKAI_BUILDER_IMAGE",
                "ryokai-registry:5000/paketo/builder:noble",
            ),
            bun_image: optional("RYOKAI_BUN_IMAGE", "oven/bun:1"),
            // Paketo's Noble builders run as 1001:1001.
            builder_user: crate::job::BuilderUser {
                uid: optional("RYOKAI_BUILDER_UID", "1001")
                    .parse()
                    .context("RYOKAI_BUILDER_UID must be a number")?,
                gid: optional("RYOKAI_BUILDER_GID", "1001")
                    .parse()
                    .context("RYOKAI_BUILDER_GID must be a number")?,
            },
            registry_push_host: optional("RYOKAI_REGISTRY_PUSH_HOST", "ryokai-registry:5000"),
            registry_api: optional("RYOKAI_REGISTRY_API", "http://localhost:5050"),
            insecure_registries: optional("RYOKAI_INSECURE_REGISTRIES", "ryokai-registry:5000")
                .split(',')
                .map(|value| value.trim().to_owned())
                .filter(|value| !value.is_empty())
                .collect(),
            poll_seconds: optional("RYOKAI_POLL_SECONDS", "5")
                .parse()
                .context("RYOKAI_POLL_SECONDS must be a whole number of seconds")?,
        })
    }
}

fn required(name: &str) -> Result<String> {
    match std::env::var(name) {
        Ok(value) if !value.trim().is_empty() => Ok(value),
        _ => bail!("{name} is not set"),
    }
}

fn optional(name: &str, fallback: &str) -> String {
    std::env::var(name)
        .ok()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| fallback.to_owned())
}
