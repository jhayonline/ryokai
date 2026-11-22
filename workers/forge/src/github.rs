//! Read access to a customer's repository, as the Ryokai GitHub App.
//!
//! For each build, forge mints an installation token that can read one repository
//! and nothing else, and lives an hour at most. The token never goes into a clone
//! URL: git would write that URL into `.git/config` inside the checkout, and the
//! checkout is handed to the build, which runs the customer's code. It is passed as
//! an `http.extraHeader` instead, which git uses for the request and does not store.

use std::fmt;

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};

/// GitHub rejects an app JWT that lives longer than ten minutes.
const APP_JWT_TTL_SECONDS: i64 = 9 * 60;

/// The GitHub App, as forge uses it. Read from the same variables as the web app,
/// so one secret serves both.
pub struct App {
    app_id: String,
    key: EncodingKey,
    api_url: String,
    http: reqwest::Client,
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("app_id", &self.app_id)
            .finish_non_exhaustive()
    }
}

/// Credentials for one clone. Debug output never shows them.
#[derive(Clone, PartialEq, Eq)]
pub struct GitAuth(String);

impl fmt::Debug for GitAuth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("GitAuth(..)")
    }
}

impl GitAuth {
    /// Basic credentials as GitHub accepts an installation token over HTTPS.
    #[must_use]
    pub fn installation_token(token: &str) -> Self {
        let basic =
            base64::engine::general_purpose::STANDARD.encode(format!("x-access-token:{token}"));
        Self(basic)
    }

    /// The arguments that go before `clone`: one config setting, scoped to
    /// github.com, that adds the header to git's requests without saving it anywhere.
    #[must_use]
    pub fn git_args(&self) -> [String; 2] {
        [
            "-c".to_owned(),
            format!(
                "http.https://github.com/.extraheader=AUTHORIZATION: basic {}",
                self.0
            ),
        ]
    }
}

#[derive(Serialize)]
struct Claims<'a> {
    iat: i64,
    exp: i64,
    iss: &'a str,
}

#[derive(Serialize)]
struct TokenRequest<'a> {
    repositories: [&'a str; 1],
    permissions: Permissions,
}

#[derive(Serialize)]
struct Permissions {
    contents: &'static str,
}

#[derive(Deserialize)]
struct Minted {
    token: String,
}

impl App {
    /// `Ok(None)` when the app is not configured, in which case forge can still
    /// build public repositories.
    ///
    /// # Errors
    ///
    /// When the app is configured but its private key cannot be read.
    pub fn from_env() -> Result<Option<Self>> {
        let var = |name: &str| {
            std::env::var(name)
                .ok()
                .filter(|value| !value.trim().is_empty())
        };
        let Some(app_id) = var("GITHUB_APP_ID") else {
            return Ok(None);
        };
        let pem = match (
            var("GITHUB_APP_PRIVATE_KEY"),
            var("GITHUB_APP_PRIVATE_KEY_PATH"),
        ) {
            (Some(text), _) => text.replace("\\n", "\n"),
            (None, Some(path)) => std::fs::read_to_string(&path)
                .with_context(|| format!("reading the GitHub App private key at {path}"))?,
            (None, None) => bail!(
                "GITHUB_APP_ID is set but neither GITHUB_APP_PRIVATE_KEY nor GITHUB_APP_PRIVATE_KEY_PATH is"
            ),
        };
        let api_url = var("GITHUB_API_URL").unwrap_or_else(|| "https://api.github.com".to_owned());
        Self::new(app_id, &pem, api_url).map(Some)
    }

    /// # Errors
    ///
    /// When `pem` is not an RSA private key.
    pub fn new(app_id: String, pem: &str, api_url: String) -> Result<Self> {
        let key = EncodingKey::from_rsa_pem(pem.as_bytes())
            .context("the GitHub App private key is not an RSA key")?;
        let http = reqwest::Client::builder()
            .user_agent("ryokai-forge")
            .timeout(std::time::Duration::from_secs(15))
            .build()?;
        Ok(Self {
            app_id,
            key,
            api_url: api_url.trim_end_matches('/').to_owned(),
            http,
        })
    }

    /// A token that can read `repository_full_name` and nothing else.
    ///
    /// # Errors
    ///
    /// When GitHub refuses, which usually means the app was uninstalled or no longer
    /// has access to the repository.
    pub async fn read_access(
        &self,
        installation_id: &str,
        repository_full_name: &str,
    ) -> Result<GitAuth> {
        let now = chrono::Utc::now().timestamp();
        let jwt = jsonwebtoken::encode(
            &Header::new(Algorithm::RS256),
            // Backdated a minute for clock skew between here and GitHub.
            &Claims {
                iat: now - 60,
                exp: now + APP_JWT_TTL_SECONDS,
                iss: &self.app_id,
            },
            &self.key,
        )?;
        let name = repository_full_name
            .rsplit('/')
            .next()
            .unwrap_or(repository_full_name);
        let response = self
            .http
            .post(format!(
                "{}/app/installations/{installation_id}/access_tokens",
                self.api_url
            ))
            .bearer_auth(jwt)
            .header("accept", "application/vnd.github+json")
            .header("x-github-api-version", "2022-11-28")
            .json(&TokenRequest {
                repositories: [name],
                permissions: Permissions { contents: "read" },
            })
            .send()
            .await
            .context("asking GitHub for repository access")?;
        let status = response.status();
        if !status.is_success() {
            bail!("GitHub refused repository access ({status})");
        }
        let minted: Minted = response
            .json()
            .await
            .context("reading GitHub's token response")?;
        Ok(GitAuth::installation_token(&minted.token))
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    const KEY: &str = include_str!("../testdata/app-key.pem");

    /// A one-request HTTP server that answers `status` and `body`, and hands back
    /// what it was sent.
    async fn answer_once(
        status: &str,
        body: &'static str,
    ) -> (String, tokio::task::JoinHandle<String>) {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let status = status.to_owned();
        let received = tokio::spawn(async move {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut request = Vec::new();
            let mut buffer = [0u8; 8192];
            loop {
                let read = socket.read(&mut buffer).await.unwrap();
                request.extend_from_slice(&buffer[..read]);
                let text = String::from_utf8_lossy(&request);
                if let Some(end) = text.find("\r\n\r\n") {
                    let length = text[..end]
                        .lines()
                        .find_map(|line| {
                            line.to_ascii_lowercase()
                                .strip_prefix("content-length: ")
                                .map(str::to_owned)
                        })
                        .and_then(|n| n.trim().parse::<usize>().ok())
                        .unwrap_or(0);
                    if request.len() >= end + 4 + length {
                        break;
                    }
                }
            }
            let reply = format!(
                "HTTP/1.1 {status}\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            socket.write_all(reply.as_bytes()).await.unwrap();
            String::from_utf8_lossy(&request).into_owned()
        });
        (address, received)
    }

    #[tokio::test]
    async fn a_token_is_asked_for_one_repository_read_only() {
        let (api, received) = answer_once(
            "201 Created",
            r#"{"token":"ghs_abc123","expires_at":"2030-01-01T00:00:00Z"}"#,
        )
        .await;
        let app = App::new("42".to_owned(), KEY, api).unwrap();
        let auth = app
            .read_access("184565605", "jhayonline/portfolio")
            .await
            .unwrap();

        let request = received.await.unwrap();
        assert!(request.starts_with("POST /app/installations/184565605/access_tokens "));
        assert!(
            request
                .to_ascii_lowercase()
                .contains("authorization: bearer ey")
        );
        assert!(
            request
                .ends_with(r#"{"repositories":["portfolio"],"permissions":{"contents":"read"}}"#),
            "{request}"
        );
        assert_eq!(auth, GitAuth::installation_token("ghs_abc123"));
    }

    #[tokio::test]
    async fn a_refusal_is_an_error() {
        let (api, _received) = answer_once("404 Not Found", r#"{"message":"Not Found"}"#).await;
        let app = App::new("42".to_owned(), KEY, api).unwrap();
        let error = app.read_access("1", "ama/web").await.unwrap_err();
        assert!(error.to_string().contains("404"), "{error}");
    }

    #[test]
    fn the_token_goes_in_a_header_and_never_shows_in_debug_output() {
        let auth = GitAuth::installation_token("ghs_abc123");
        let [flag, setting] = auth.git_args();
        assert_eq!(flag, "-c");
        // base64("x-access-token:ghs_abc123")
        assert_eq!(
            setting,
            "http.https://github.com/.extraheader=AUTHORIZATION: basic eC1hY2Nlc3MtdG9rZW46Z2hzX2FiYzEyMw=="
        );
        assert!(!format!("{auth:?}").contains("eC1h"));
        assert!(!format!("{auth:?}").contains("ghs_"));
    }
}

/// Against real GitHub, when `FORGE_LIVE_INSTALLATION` and `FORGE_LIVE_REPOSITORY`
/// (and the app's `GITHUB_*` variables) are set: mints a token and clones the
/// repository exactly as a build does. Skipped otherwise.
#[cfg(test)]
mod live {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    #[tokio::test]
    async fn a_private_repository_can_be_read() {
        let (Ok(installation), Ok(repository)) = (
            std::env::var("FORGE_LIVE_INSTALLATION"),
            std::env::var("FORGE_LIVE_REPOSITORY"),
        ) else {
            eprintln!("skipped: set FORGE_LIVE_INSTALLATION and FORGE_LIVE_REPOSITORY to run");
            return;
        };
        let branch = std::env::var("FORGE_LIVE_BRANCH").unwrap_or_else(|_| "main".to_owned());
        let app = super::App::from_env()
            .unwrap()
            .expect("GITHUB_APP_ID is set");
        let auth = app.read_access(&installation, &repository).await.unwrap();

        let url = format!("https://github.com/{repository}.git");
        let checkout = crate::source::Checkout::fetch(&url, Some(&auth), &branch, "")
            .await
            .unwrap();
        eprintln!(
            "cloned {repository} at {} — {}",
            checkout.commit, checkout.subject
        );
        assert_eq!(checkout.commit.len(), 40);
        checkout.discard().await;

        // And without the token, the same repository cannot be read.
        assert!(
            crate::source::Checkout::fetch(&url, None, &branch, "")
                .await
                .is_err()
        );
    }
}
