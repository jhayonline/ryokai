//! The GitHub App's identity and secrets, from the environment.

/// Everything needed to act as the GitHub App. Secrets are held here and nowhere
/// else; [`std::fmt::Debug`] prints none of them.
#[derive(Clone)]
pub struct GithubConfig {
    /// `https://api.github.com`, or a fake one in tests.
    pub api_url: String,
    /// `https://github.com`, for the install page and the OAuth code exchange.
    pub web_url: String,
    pub app_id: String,
    /// The app's URL name, as in `github.com/apps/<slug>`, if the operator set one.
    /// Never used to build a link: the slug is asked of GitHub for this app id, and
    /// this value is only compared against GitHub's answer. A wrong slug here would
    /// otherwise send people to install somebody else's app.
    pub app_slug: Option<String>,
    /// PEM, PKCS#1 or PKCS#8.
    pub private_key: String,
    pub webhook_secret: String,
    pub client_id: String,
    pub client_secret: String,
}

impl std::fmt::Debug for GithubConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GithubConfig")
            .field("api_url", &self.api_url)
            .field("app_id", &self.app_id)
            .field("app_slug", &self.app_slug)
            .finish_non_exhaustive()
    }
}

impl GithubConfig {
    /// Reads `GITHUB_*` variables. `None` unless every required one is present and
    /// non-empty: a half-configured app fails in confusing ways at the first call,
    /// and none at all says plainly that GitHub is not set up.
    ///
    /// The private key comes from `GITHUB_APP_PRIVATE_KEY` (PEM text; a literal `\n`
    /// is read as a newline, so it fits on one line in `.env`) or from the file at
    /// `GITHUB_APP_PRIVATE_KEY_PATH`.
    #[must_use]
    pub fn from_env() -> Option<Self> {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        let private_key = var("GITHUB_APP_PRIVATE_KEY")
            .map(|key| key.replace("\\n", "\n"))
            .or_else(|| {
                var("GITHUB_APP_PRIVATE_KEY_PATH")
                    .and_then(|path| std::fs::read_to_string(path).ok())
            })?;
        let config = Self {
            api_url: var("GITHUB_API_URL").unwrap_or_else(|| "https://api.github.com".to_owned()),
            web_url: var("GITHUB_WEB_URL").unwrap_or_else(|| "https://github.com".to_owned()),
            app_id: var("GITHUB_APP_ID")?,
            app_slug: var("GITHUB_APP_SLUG"),
            private_key,
            webhook_secret: var("GITHUB_WEBHOOK_SECRET")?,
            client_id: var("GITHUB_CLIENT_ID")?,
            client_secret: var("GITHUB_CLIENT_SECRET")?,
        };
        if config.has_usable_key() {
            Some(config)
        } else {
            tracing::error!("GITHUB_APP_PRIVATE_KEY is not an RSA private key in PEM form");
            None
        }
    }

    fn has_usable_key(&self) -> bool {
        jsonwebtoken::EncodingKey::from_rsa_pem(self.private_key.as_bytes()).is_ok()
    }

    pub(super) fn trimmed_api(&self) -> &str {
        self.api_url.trim_end_matches('/')
    }

    pub(super) fn trimmed_web(&self) -> &str {
        self.web_url.trim_end_matches('/')
    }
}
