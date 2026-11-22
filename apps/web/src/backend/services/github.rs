//! Connecting a workspace to GitHub.
//!
//! Installing the GitHub App happens on github.com. GitHub then sends the person back
//! with the installation id, a one-time OAuth code, and the `state` this module
//! signed. Nothing in that redirect is trusted on its own: the state proves which
//! workspace asked, and GitHub, asked with the code, says which installations that
//! person can actually see. Without the second check anyone could attach someone
//! else's installation to their own workspace and read that person's repositories.

use chrono::{DateTime, Utc};
use hmac::{Hmac, Mac};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};
use serde_json::json;
use sha2::Sha256;

use super::{
    GithubProblem, Refused, RequestContext,
    audit::{self, AuditAction, AuditEntry},
    workspaces::role_in,
};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
    integrations::github::{Github, GithubError},
};

/// How long an installation link stays usable. Installing takes a minute or two;
/// an hour covers a person who stops to ask a colleague for access.
const STATE_TTL_SECONDS: i64 = 60 * 60;

/// What GitHub hands back after an installation.
#[derive(Clone, Debug)]
pub struct Setup {
    pub installation_id: String,
    pub code: String,
    pub state: String,
}

/// A workspace's connection to one GitHub account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installation {
    pub id: Uuid,
    pub installation_id: String,
    pub account_login: String,
    pub account_type: String,
    pub suspended: bool,
}

/// The result of a completed connection: where to send the person next.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connected {
    pub workspace_slug: String,
    pub account_login: String,
}

impl From<GithubError> for GithubProblem {
    fn from(error: GithubError) -> Self {
        match error {
            GithubError::NotConfigured => Self::NotConfigured,
            GithubError::CodeRejected => Self::CodeRejected,
            GithubError::InstallationMissing | GithubError::NotFound => Self::NotVisible,
            GithubError::Unavailable => Self::Unavailable,
            GithubError::Misconfigured => Self::NotConfigured,
        }
    }
}

fn refused(error: GithubError) -> Refused {
    Refused::Github(error.into())
}

type HmacSha256 = Hmac<Sha256>;

/// The state key, derived from the token signing key so there is no extra secret to
/// manage, but distinct from it, so a state can never be mistaken for anything else
/// signed with that key.
fn state_mac(secret: &[u8], workspace_id: Uuid, issued_at: i64) -> HmacSha256 {
    let mut derive = HmacSha256::new_from_slice(secret).expect("HMAC takes any key length");
    derive.update(b"ryokai github install state v1");
    let key = derive.finalize().into_bytes();
    let mut mac = HmacSha256::new_from_slice(&key).expect("HMAC takes any key length");
    mac.update(format!("{workspace_id}.{issued_at}").as_bytes());
    mac
}

/// `<workspace id>.<issued at>.<mac>`, for the installation link.
#[must_use]
pub fn sign_state(secret: &[u8], workspace_id: Uuid, now: DateTime<Utc>) -> String {
    let issued_at = now.timestamp();
    let mac = state_mac(secret, workspace_id, issued_at)
        .finalize()
        .into_bytes();
    format!("{workspace_id}.{issued_at}.{}", hex::encode(mac))
}

/// The workspace a state was issued for, if it is genuine and unexpired.
#[must_use]
pub fn verify_state(secret: &[u8], state: &str, now: DateTime<Utc>) -> Option<Uuid> {
    let mut parts = state.splitn(3, '.');
    let workspace_id = Uuid::parse_str(parts.next()?).ok()?;
    let issued_at: i64 = parts.next()?.parse().ok()?;
    let presented = hex::decode(parts.next()?).ok()?;
    let age = now.timestamp() - issued_at;
    if !(0..=STATE_TTL_SECONDS).contains(&age) {
        return None;
    }
    // `verify_slice` compares in constant time, and a wrong length is a plain `Err`.
    state_mac(secret, workspace_id, issued_at)
        .verify_slice(&presented)
        .ok()
        .map(|()| workspace_id)
}

/// Where to send a person to install the app for this workspace.
///
/// Offered even when something is connected already: a workspace can need a second
/// installation for a second organization. The slug comes from GitHub, never from
/// configuration alone (see [`Github::app_slug`]).
///
/// # Errors
///
/// [`GithubProblem::NotConfigured`] without a GitHub App or with one whose settings
/// contradict GitHub; [`GithubProblem::Unavailable`] when GitHub cannot be asked.
pub async fn install_url(
    github: &Github,
    secret: &[u8],
    workspace_id: Uuid,
    now: DateTime<Utc>,
) -> Result<String, GithubProblem> {
    let config = github.config().ok_or(GithubProblem::NotConfigured)?;
    let slug = github.app_slug().await.map_err(GithubProblem::from)?;
    let state = sign_state(secret, workspace_id, now);
    Ok(format!(
        "{}/apps/{slug}/installations/new?state={state}",
        config.web_url.trim_end_matches('/'),
    ))
}

/// Completes an installation: checks the state, asks GitHub whether this person can
/// see the installation, and records it against the workspace.
///
/// Idempotent: GitHub can send a person back more than once for one installation, and
/// a reinstall revives a removed row rather than adding a second.
///
/// # Errors
///
/// Returns an error for database failures. Everything else is a refusal that writes
/// nothing.
pub async fn connect(
    db: &DatabaseConnection,
    github: &Github,
    secret: &[u8],
    actor: Uuid,
    setup: &Setup,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Connected, Refused>> {
    if !github.is_configured() {
        return Ok(Err(Refused::Github(GithubProblem::NotConfigured)));
    }
    let Some(workspace_id) = verify_state(secret, &setup.state, Utc::now()) else {
        return Ok(Err(Refused::Github(GithubProblem::BadState)));
    };
    // Checked before spending the one-time code, and again in the transaction below.
    if let Err(refused) = allowed(db, workspace_id, actor).await? {
        return Ok(Err(refused));
    }

    // GitHub first, then the transaction: holding a transaction open across a third
    // party's latency is how a slow API becomes a pile of idle connections.
    let user_token = match github.exchange_code(&setup.code).await {
        Ok(token) => token,
        Err(error) => return Ok(Err(refused(error))),
    };
    let visible = match github.user_installations(&user_token).await {
        Ok(visible) => visible,
        Err(error) => return Ok(Err(refused(error))),
    };
    let Some(installation) = visible
        .into_iter()
        .find(|installation| installation.id == setup.installation_id)
    else {
        return Ok(Err(Refused::Github(GithubProblem::NotVisible)));
    };
    github.forget(&installation.id).await;

    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::ProjectCreate) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO github_installations
                 (workspace_id, installation_id, account_login, account_type,
                  connected_by_user_id)
             VALUES ($1, $2, $3, $4, $5)
             ON CONFLICT (workspace_id, installation_id) DO UPDATE SET
                 account_login = EXCLUDED.account_login,
                 account_type = EXCLUDED.account_type,
                 removed_at = NULL,
                 suspended_at = NULL,
                 updated_at = now()
             RETURNING id",
            [
                workspace_id.into(),
                installation.id.clone().into(),
                installation.account_login.clone().into(),
                installation.account_type.clone().into(),
                actor.into(),
            ],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("installation upsert returned no row"))?;
    let row_id: Uuid = row.try_get("", "id")?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::GithubConnected,
            subject_type: "GithubInstallation",
            subject_id: Some(row_id),
            before: None,
            after: Some(json!({
                "installationId": installation.id,
                "account": installation.account_login,
            })),
            request,
        },
    )
    .await?;
    let slug: String = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT slug FROM workspaces WHERE id = $1",
            [workspace_id.into()],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("workspace vanished during a connection"))?
        .try_get("", "slug")?;
    tx.commit().await?;

    Ok(Ok(Connected {
        workspace_slug: slug,
        account_login: installation.account_login,
    }))
}

async fn allowed(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<(), Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let role = role_in(&tx, workspace_id, actor).await?;
    tx.commit().await?;
    Ok(match role {
        None => Err(Refused::NotFound),
        Some(role) => rbac::require(role, Capability::ProjectCreate)
            .map_err(|forbidden| Refused::Forbidden(forbidden.0)),
    })
}

/// The workspace's live installations, oldest first.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn installations(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<Vec<Installation>, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::ProjectView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT id, installation_id, account_login, account_type,
                    suspended_at IS NOT NULL AS suspended
             FROM github_installations
             WHERE workspace_id = $1 AND removed_at IS NULL
             ORDER BY created_at",
            [workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    let installations = rows
        .iter()
        .map(|row| {
            Ok(Installation {
                id: row.try_get("", "id")?,
                installation_id: row.try_get("", "installation_id")?,
                account_login: row.try_get("", "account_login")?,
                account_type: row.try_get("", "account_type")?,
                suspended: row.try_get("", "suspended")?,
            })
        })
        .collect::<loco_rs::Result<_>>()?;
    Ok(Ok(installations))
}

/// A repository the workspace can build, and the installation that can read it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepositoryView {
    pub installation_id: String,
    pub id: String,
    pub full_name: String,
    pub default_branch: String,
    pub private: bool,
    pub pushed_at: Option<String>,
}

/// Every repository the workspace's live installations can see.
///
/// An installation GitHub no longer knows is marked removed and skipped, so an app
/// uninstalled on github.com stops appearing here without needing its webhook.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn repositories(
    db: &DatabaseConnection,
    github: &Github,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<Vec<RepositoryView>, Refused>> {
    if !github.is_configured() {
        return Ok(Err(Refused::Github(GithubProblem::NotConfigured)));
    }
    if let Err(refused) = allowed(db, workspace_id, actor).await? {
        return Ok(Err(refused));
    }
    let installations = match installations(db, workspace_id, actor).await? {
        Ok(installations) => installations,
        Err(refused) => return Ok(Err(refused)),
    };

    let mut found = Vec::new();
    for installation in installations.into_iter().filter(|i| !i.suspended) {
        match github.repositories(&installation.installation_id).await {
            Ok(repositories) => {
                found.extend(repositories.into_iter().map(|repository| RepositoryView {
                    installation_id: installation.installation_id.clone(),
                    id: repository.id,
                    full_name: repository.full_name,
                    default_branch: repository.default_branch,
                    private: repository.private,
                    pushed_at: repository.pushed_at,
                }));
            }
            Err(GithubError::InstallationMissing) => {
                mark_removed(db, workspace_id, actor, &installation.installation_id).await?;
            }
            Err(error) => return Ok(Err(refused(error))),
        }
    }
    found.sort_by(|a, b| {
        b.pushed_at
            .cmp(&a.pushed_at)
            .then(a.full_name.cmp(&b.full_name))
    });
    Ok(Ok(found))
}

/// The installation, if it belongs to this workspace and can be used.
///
/// # Errors
///
/// Returns the database error if the query fails.
pub async fn live_installation(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    installation_id: &str,
) -> loco_rs::Result<bool> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT 1 AS live FROM github_installations
             WHERE workspace_id = $1 AND installation_id = $2
               AND removed_at IS NULL AND suspended_at IS NULL",
            [workspace_id.into(), installation_id.into()],
        ))
        .await?;
    tx.commit().await?;
    Ok(row.is_some())
}

async fn mark_removed(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    installation_id: &str,
) -> loco_rs::Result<()> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE github_installations SET removed_at = now()
             WHERE workspace_id = $1 AND installation_id = $2 AND removed_at IS NULL",
            [workspace_id.into(), installation_id.into()],
        ))
        .await?;
    tx.commit().await?;
    tracing::info!(%workspace_id, installation_id, "GitHub no longer knows an installation");
    Ok(())
}

/// Whether a webhook delivery was written or had been already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Recorded {
    New,
    /// GitHub redelivered something already stored. Not an error: answering one
    /// with a 500 makes GitHub redeliver it again, indefinitely.
    Duplicate,
}

/// Appends a verified delivery to `git_events`, for the builder to match against
/// environments.
///
/// That matching is a read across every workspace, which this tier's role must never
/// be able to do, so recording is all that happens here. The role can insert into
/// `git_events` and nothing else, not even read it, which rules out `ON CONFLICT`
/// (it reads the arbiter index). A duplicate delivery id is caught instead, inside a
/// savepoint so the failed statement does not abort the transaction.
///
/// # Errors
///
/// Returns the database error for anything other than a duplicate.
pub async fn record_event(
    db: &DatabaseConnection,
    delivery_id: &str,
    event: &crate::backend::integrations::github::webhook::GitEvent,
) -> loco_rs::Result<Recorded> {
    use sea_orm::{SqlErr, TransactionTrait};

    let tx = scope::begin(db, Scope::none()).await?;
    let savepoint = tx.conn().begin().await?;
    let inserted = savepoint
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO git_events
                 (provider, event_name, delivery_id, installation_id, repository_id,
                  full_name, branch, commit_sha, commit_message, pull_request_number,
                  action, from_fork)
             VALUES ('github', $1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11)",
            [
                event.event_name.clone().into(),
                delivery_id.into(),
                event.installation_id.clone().into(),
                event.repository_id.clone().into(),
                event.full_name.clone().into(),
                event.branch.clone().into(),
                event.commit.clone().into(),
                event.message.clone().into(),
                event.pull_request_number.into(),
                event.action.clone().into(),
                event.from_fork.into(),
            ],
        ))
        .await;
    let recorded = match inserted {
        Ok(_) => {
            savepoint.commit().await?;
            Recorded::New
        }
        Err(error) if matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
            savepoint.rollback().await?;
            Recorded::Duplicate
        }
        Err(error) => return Err(error.into()),
    };
    tx.commit().await?;
    Ok(recorded)
}
