//! Talking to GitHub as a GitHub App.
//!
//! Three credentials, three lifetimes, and the distinction matters. The app's private
//! key never leaves this process. It signs a JWT good for minutes, used only to ask
//! GitHub for an installation token. That token lasts an hour, is scoped to one
//! installation, and is the only thing that reads a repository. A user token, from
//! the OAuth step of installing, is used once to confirm who installed what, and is
//! never stored.
//!
//! A GitHub App rather than a personal OAuth token because the difference is the
//! customer's: access is per repository and under their control, it survives the
//! person who connected it leaving the workspace, and nothing long-lived is stored.

mod api;
mod app;
mod config;
pub mod webhook;

use std::{collections::HashMap, sync::Arc, time::Duration};

use loco_rs::app::AppContext;
use tokio::sync::Mutex;

pub use api::{Commit, Repository, UserInstallation};
pub use config::GithubConfig;

/// Why a call to GitHub did not produce an answer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GithubError {
    /// No GitHub App is configured for this deployment of Ryokai.
    NotConfigured,
    /// The installation is gone: uninstalled on GitHub, or never existed.
    InstallationMissing,
    /// The repository or branch is not visible through this installation.
    NotFound,
    /// GitHub refused the installation's OAuth code: expired, reused or forged.
    CodeRejected,
    /// GitHub could not be reached, or answered with an error of its own.
    Unavailable,
    /// The configuration contradicts GitHub, such as a `GITHUB_APP_SLUG` that is not
    /// the slug of the configured app id. Logged in detail; shown as "not set up".
    Misconfigured,
}

impl std::fmt::Display for GithubError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotConfigured => "GitHub is not configured",
            Self::InstallationMissing => "the GitHub installation no longer exists",
            Self::NotFound => "not found on GitHub",
            Self::CodeRejected => "GitHub rejected the authorization code",
            Self::Unavailable => "GitHub could not be reached",
            Self::Misconfigured => "the GitHub App configuration does not match GitHub",
        })
    }
}

impl std::error::Error for GithubError {}

/// The process's GitHub client: configuration, an HTTP client and the cache of
/// installation tokens. One per process, in the application's shared store.
pub struct Github {
    config: Option<GithubConfig>,
    http: reqwest::Client,
    /// Installation id to token. Per process and lost on restart, which is correct:
    /// a token is not worth persisting, and one that outlived the process would
    /// outlive its usefulness.
    tokens: Mutex<HashMap<String, app::CachedToken>>,
    /// The app's slug as GitHub reports it, once asked.
    slug: Mutex<Option<String>>,
}

impl Github {
    /// # Panics
    ///
    /// Panics if the TLS backend cannot initialize, which is a build problem rather
    /// than a runtime one.
    #[must_use]
    pub fn new(config: Option<GithubConfig>) -> Self {
        Self {
            config,
            http: reqwest::Client::builder()
                // GitHub rejects requests without a User-Agent.
                .user_agent("ryokai")
                .timeout(Duration::from_secs(15))
                .build()
                .expect("the HTTP client should build"),
            tokens: Mutex::new(HashMap::new()),
            slug: Mutex::new(None),
        }
    }

    /// The client stored at boot. Absent only in code paths that never booted the
    /// application, where an unconfigured client is the honest answer.
    #[must_use]
    pub fn from_context(ctx: &AppContext) -> Arc<Self> {
        ctx.shared_store
            .get::<Arc<Self>>()
            .unwrap_or_else(|| Arc::new(Self::new(None)))
    }

    #[must_use]
    pub const fn is_configured(&self) -> bool {
        self.config.is_some()
    }

    #[must_use]
    pub const fn config(&self) -> Option<&GithubConfig> {
        self.config.as_ref()
    }

    fn configured(&self) -> Result<&GithubConfig, GithubError> {
        self.config.as_ref().ok_or(GithubError::NotConfigured)
    }
}
