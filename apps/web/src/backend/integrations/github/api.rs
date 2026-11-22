//! The GitHub REST calls Ryokai makes.

use serde::Deserialize;

use super::{Github, GithubError, app::log_failure};

/// GitHub's largest page size. Fewer pages means fewer requests against a rate limit.
const PER_PAGE: usize = 100;

/// A repository as an installation sees it.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub struct Repository {
    /// GitHub's numeric id, as text. Stable across renames, unlike the name.
    #[serde(deserialize_with = "number_as_text")]
    pub id: String,
    pub full_name: String,
    pub default_branch: String,
    pub private: bool,
    pub pushed_at: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    /// The first line only.
    pub message: String,
}

/// An installation the signed-in GitHub user can access.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserInstallation {
    pub id: String,
    pub account_login: String,
    /// `User` or `Organization`.
    pub account_type: String,
}

#[derive(Deserialize)]
struct RepositoryPage {
    repositories: Vec<Repository>,
}

#[derive(Deserialize)]
struct Branch {
    name: String,
}

#[derive(Deserialize)]
struct CommitBody {
    sha: String,
    commit: CommitDetail,
}

#[derive(Deserialize)]
struct CommitDetail {
    message: String,
}

#[derive(Deserialize)]
struct InstallationPage {
    installations: Vec<InstallationBody>,
}

#[derive(Deserialize)]
struct InstallationBody {
    #[serde(deserialize_with = "number_as_text")]
    id: String,
    account: Account,
}

#[derive(Deserialize)]
struct Account {
    login: String,
    #[serde(rename = "type")]
    kind: String,
}

#[derive(Deserialize)]
struct OauthAnswer {
    access_token: Option<String>,
}

fn number_as_text<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<String, D::Error> {
    let value = serde_json::Value::deserialize(deserializer)?;
    match value {
        serde_json::Value::Number(number) => Ok(number.to_string()),
        serde_json::Value::String(text) => Ok(text),
        _ => Err(serde::de::Error::custom("expected a numeric id")),
    }
}

/// How a request authenticates.
enum Auth<'a> {
    Installation(&'a str),
    User(&'a str),
}

impl Github {
    async fn get<T: serde::de::DeserializeOwned>(
        &self,
        auth: Auth<'_>,
        path: &str,
    ) -> Result<T, GithubError> {
        let config = self.configured()?;
        let token = match auth {
            Auth::Installation(installation) => self.installation_token(installation).await?,
            Auth::User(token) => token.to_owned(),
        };
        let response = self
            .http
            .get(format!("{}{path}", config.trimmed_api()))
            .bearer_auth(token)
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2022-11-28")
            .send()
            .await
            .map_err(|error| {
                tracing::warn!(%error, "could not reach GitHub");
                GithubError::Unavailable
            })?;
        let status = response.status();
        // A read GitHub cannot resolve is 404 for a missing repository, but 422
        // ("No commit found for SHA: ...") for a branch or commit that is not there.
        // For a GET, both mean the thing named does not exist.
        if status == reqwest::StatusCode::NOT_FOUND
            || status == reqwest::StatusCode::UNPROCESSABLE_ENTITY
        {
            return Err(GithubError::NotFound);
        }
        if !status.is_success() {
            log_failure("request", status, response).await;
            return Err(GithubError::Unavailable);
        }
        response.json().await.map_err(|error| {
            tracing::warn!(%error, "GitHub answered with an unexpected body");
            GithubError::Unavailable
        })
    }

    /// Every repository an installation can see.
    ///
    /// # Errors
    ///
    /// As [`Github::installation_token`], or [`GithubError::Unavailable`].
    pub async fn repositories(
        &self,
        installation_id: &str,
    ) -> Result<Vec<Repository>, GithubError> {
        let mut found = Vec::new();
        for page in 1.. {
            let batch: RepositoryPage = self
                .get(
                    Auth::Installation(installation_id),
                    &format!("/installation/repositories?per_page={PER_PAGE}&page={page}"),
                )
                .await?;
            let last = batch.repositories.len() < PER_PAGE;
            found.extend(batch.repositories);
            if last {
                break;
            }
        }
        Ok(found)
    }

    /// One repository, looked up through the installation.
    ///
    /// An installation token can only see its own repositories, so a successful answer
    /// is itself the proof that the repository belongs to the installation.
    ///
    /// # Errors
    ///
    /// [`GithubError::NotFound`] when the installation cannot see it.
    pub async fn repository(
        &self,
        installation_id: &str,
        repository_id: &str,
    ) -> Result<Repository, GithubError> {
        if repository_id.is_empty() || !repository_id.chars().all(|c| c.is_ascii_digit()) {
            return Err(GithubError::NotFound);
        }
        self.get(
            Auth::Installation(installation_id),
            &format!("/repositories/{repository_id}"),
        )
        .await
    }

    /// The repository's branch names, up to the first hundred.
    ///
    /// # Errors
    ///
    /// As [`Github::repository`].
    pub async fn branches(
        &self,
        installation_id: &str,
        full_name: &str,
    ) -> Result<Vec<String>, GithubError> {
        let branches: Vec<Branch> = self
            .get(
                Auth::Installation(installation_id),
                &format!("/repos/{full_name}/branches?per_page={PER_PAGE}"),
            )
            .await?;
        Ok(branches.into_iter().map(|branch| branch.name).collect())
    }

    /// The commit at the head of a branch.
    ///
    /// # Errors
    ///
    /// [`GithubError::NotFound`] for an unknown branch.
    pub async fn head_commit(
        &self,
        installation_id: &str,
        full_name: &str,
        branch: &str,
    ) -> Result<Commit, GithubError> {
        let encoded: String = branch
            .bytes()
            .map(|byte| match byte {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                    (byte as char).to_string()
                }
                other => format!("%{other:02X}"),
            })
            .collect();
        let body: CommitBody = self
            .get(
                Auth::Installation(installation_id),
                &format!("/repos/{full_name}/commits/{encoded}"),
            )
            .await?;
        Ok(Commit {
            sha: body.sha,
            message: body.commit.message.lines().next().unwrap_or("").to_owned(),
        })
    }

    /// Exchanges the code GitHub hands back after an installation for a user token.
    ///
    /// # Errors
    ///
    /// [`GithubError::CodeRejected`] for a bad code, [`GithubError::Unavailable`] when
    /// GitHub cannot be reached.
    pub async fn exchange_code(&self, code: &str) -> Result<String, GithubError> {
        let config = self.configured()?;
        let response = self
            .http
            .post(format!("{}/login/oauth/access_token", config.trimmed_web()))
            .header("Accept", "application/json")
            .form(&[
                ("client_id", config.client_id.as_str()),
                ("client_secret", config.client_secret.as_str()),
                ("code", code),
            ])
            .send()
            .await
            .map_err(|error| {
                tracing::warn!(%error, "could not reach GitHub for the code exchange");
                GithubError::Unavailable
            })?;
        if !response.status().is_success() {
            log_failure("code exchange", response.status(), response).await;
            return Err(GithubError::Unavailable);
        }
        // GitHub answers a bad code with 200 and an `error` field.
        let answer: OauthAnswer = response
            .json()
            .await
            .map_err(|_| GithubError::Unavailable)?;
        answer
            .access_token
            .filter(|token| !token.is_empty())
            .ok_or(GithubError::CodeRejected)
    }

    /// The installations a user token can see.
    ///
    /// # Errors
    ///
    /// [`GithubError::Unavailable`] when GitHub cannot be reached.
    pub async fn user_installations(
        &self,
        user_token: &str,
    ) -> Result<Vec<UserInstallation>, GithubError> {
        let mut found = Vec::new();
        for page in 1.. {
            let batch: InstallationPage = self
                .get(
                    Auth::User(user_token),
                    &format!("/user/installations?per_page={PER_PAGE}&page={page}"),
                )
                .await?;
            let last = batch.installations.len() < PER_PAGE;
            found.extend(
                batch
                    .installations
                    .into_iter()
                    .map(|body| UserInstallation {
                        id: body.id,
                        account_login: body.account.login,
                        account_type: body.account.kind,
                    }),
            );
            if last {
                break;
            }
        }
        Ok(found)
    }
}
