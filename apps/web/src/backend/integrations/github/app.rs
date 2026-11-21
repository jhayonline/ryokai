//! The app JWT and installation tokens.

use chrono::{DateTime, Duration, Utc};
use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};

use super::{Github, GithubConfig, GithubError};

/// GitHub rejects an app JWT that lives longer than ten minutes; nine leaves room for
/// clock skew.
const APP_JWT_TTL_SECONDS: i64 = 9 * 60;

/// Installation tokens last an hour. Renewed this early, so one is never used as it
/// expires.
const RENEW_BEFORE_SECONDS: i64 = 5 * 60;

#[derive(Clone, Debug)]
pub(super) struct CachedToken {
    token: String,
    expires_at: DateTime<Utc>,
}

#[derive(Serialize, Deserialize)]
pub struct AppClaims {
    pub iat: i64,
    pub exp: i64,
    pub iss: String,
}

/// A JWT identifying the app itself, for minting installation tokens.
///
/// # Errors
///
/// Returns [`GithubError::NotConfigured`] if the private key cannot be read, which
/// [`GithubConfig::from_env`] has already ruled out.
pub fn app_jwt(config: &GithubConfig, now: DateTime<Utc>) -> Result<String, GithubError> {
    let key = EncodingKey::from_rsa_pem(config.private_key.as_bytes())
        .map_err(|_| GithubError::NotConfigured)?;
    let issued_at = now.timestamp();
    let claims = AppClaims {
        // Backdated a minute: GitHub rejects a token issued in its future, and a
        // second of clock skew between here and there is ordinary.
        iat: issued_at - 60,
        exp: issued_at + APP_JWT_TTL_SECONDS,
        iss: config.app_id.clone(),
    };
    jsonwebtoken::encode(&Header::new(Algorithm::RS256), &claims, &key)
        .map_err(|_| GithubError::NotConfigured)
}

#[derive(Deserialize)]
struct MintedToken {
    token: String,
    expires_at: DateTime<Utc>,
}

impl Github {
    /// A token for one installation, minted or reused.
    ///
    /// Minting costs a round trip and is rate limited, so a page listing repositories
    /// must not mint one per request.
    ///
    /// # Errors
    ///
    /// [`GithubError::InstallationMissing`] when GitHub has no such installation,
    /// [`GithubError::Unavailable`] for anything else that goes wrong.
    pub async fn installation_token(&self, installation_id: &str) -> Result<String, GithubError> {
        self.installation_token_at(installation_id, Utc::now())
            .await
    }

    /// [`Github::installation_token`] with the clock passed in, for tests.
    ///
    /// # Errors
    ///
    /// As [`Github::installation_token`].
    pub async fn installation_token_at(
        &self,
        installation_id: &str,
        now: DateTime<Utc>,
    ) -> Result<String, GithubError> {
        let config = self.configured()?;
        if !installation_id.chars().all(|c| c.is_ascii_digit()) || installation_id.is_empty() {
            return Err(GithubError::InstallationMissing);
        }
        if let Some(cached) = self.tokens.lock().await.get(installation_id)
            && cached.expires_at - Duration::seconds(RENEW_BEFORE_SECONDS) > now
        {
            return Ok(cached.token.clone());
        }

        let response = self
            .http
            .post(format!(
                "{}/app/installations/{installation_id}/access_tokens",
                config.trimmed_api()
            ))
            .bearer_auth(app_jwt(config, now)?)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(|error| {
                tracing::warn!(%error, "could not reach GitHub to mint a token");
                GithubError::Unavailable
            })?;
        let status = response.status();
        if status == reqwest::StatusCode::NOT_FOUND {
            self.forget(installation_id).await;
            return Err(GithubError::InstallationMissing);
        }
        if !status.is_success() {
            log_failure("token mint", status, response).await;
            return Err(GithubError::Unavailable);
        }
        let minted: MintedToken = response
            .json()
            .await
            .map_err(|_| GithubError::Unavailable)?;
        self.tokens.lock().await.insert(
            installation_id.to_owned(),
            CachedToken {
                token: minted.token.clone(),
                expires_at: minted.expires_at,
            },
        );
        Ok(minted.token)
    }

    /// Drops a cached token, for when an installation changed.
    pub async fn forget(&self, installation_id: &str) {
        self.tokens.lock().await.remove(installation_id);
    }
}

/// GitHub's error bodies can name the app and other detail that belongs in our logs
/// rather than in anything a customer sees. Truncated, and logged only here.
pub(super) async fn log_failure(
    what: &str,
    status: reqwest::StatusCode,
    response: reqwest::Response,
) {
    let body = response.text().await.unwrap_or_default();
    let body: String = body.chars().take(300).collect();
    tracing::warn!(%status, %body, "GitHub {what} failed");
}
