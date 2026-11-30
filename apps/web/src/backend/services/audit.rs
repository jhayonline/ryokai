//! Audit log writes, and the paged read behind the audit log page.
//!
//! [`record`] takes the transaction making the change, not a connection, and that is
//! the whole point: the entry commits with the change or not at all. An audit log
//! written on a separate connection drifts, with entries for changes that rolled
//! back and changes whose entry failed after the commit. An audit log that is
//! sometimes wrong is worse than none, because it is still believed.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};
use serde_json::Value;

use super::{Refused, RequestContext, workspaces::role_in};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope, scope::ScopedTx},
};

/// Dotted and past tense, as the `audit_log_entries_action_check` constraint requires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditAction {
    WorkspaceCreated,
    WorkspaceUpdated,
    WorkspaceLogoChanged,
    MemberInvited,
    MemberRoleChanged,
    MemberRemoved,
    PasswordChanged,
    PasswordReset,
    EmailVerified,
    SessionRevoked,
    GithubConnected,
    ProjectConnected,
    DeploymentQueued,
    EnvironmentRolledBack,
    EnvironmentUpdated,
    SecretUpdated,
    SecretRevealed,
    DatastoreCreated,
    DatastoreRemoved,
    DomainAdded,
    DomainRemoved,
    DomainMadePrimary,
    DatastoreRestored,
    TopUpStarted,
}

impl AuditAction {
    pub const ALL: [Self; 24] = [
        Self::WorkspaceCreated,
        Self::WorkspaceUpdated,
        Self::WorkspaceLogoChanged,
        Self::MemberInvited,
        Self::MemberRoleChanged,
        Self::MemberRemoved,
        Self::PasswordChanged,
        Self::PasswordReset,
        Self::EmailVerified,
        Self::SessionRevoked,
        Self::GithubConnected,
        Self::ProjectConnected,
        Self::DeploymentQueued,
        Self::EnvironmentRolledBack,
        Self::EnvironmentUpdated,
        Self::SecretUpdated,
        Self::SecretRevealed,
        Self::DatastoreCreated,
        Self::DatastoreRemoved,
        Self::DomainAdded,
        Self::DomainRemoved,
        Self::DomainMadePrimary,
        Self::DatastoreRestored,
        Self::TopUpStarted,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorkspaceCreated => "workspace.created",
            Self::WorkspaceUpdated => "workspace.updated",
            Self::WorkspaceLogoChanged => "workspace.logo_changed",
            Self::MemberInvited => "member.invited",
            Self::MemberRoleChanged => "member.role_changed",
            Self::MemberRemoved => "member.removed",
            Self::PasswordChanged => "password.changed",
            Self::PasswordReset => "password.reset",
            Self::EmailVerified => "email.verified",
            Self::SessionRevoked => "session.revoked",
            Self::GithubConnected => "github.connected",
            Self::ProjectConnected => "project.connected",
            Self::DeploymentQueued => "deployment.queued",
            Self::EnvironmentRolledBack => "environment.rolled_back",
            Self::EnvironmentUpdated => "environment.updated",
            Self::SecretUpdated => "secret.updated",
            Self::SecretRevealed => "secret.revealed",
            Self::DatastoreCreated => "datastore.created",
            Self::DatastoreRemoved => "datastore.removed",
            Self::DomainAdded => "domain.added",
            Self::DomainRemoved => "domain.removed",
            Self::DomainMadePrimary => "domain.made_primary",
            Self::DatastoreRestored => "datastore.restored",
            Self::TopUpStarted => "wallet.top_up_started",
        }
    }
}

#[derive(Clone, Debug)]
pub struct AuditEntry {
    pub workspace_id: Uuid,
    /// `None` when the platform itself acted: a scheduled job, a provider webhook.
    pub actor_user_id: Option<Uuid>,
    pub action: AuditAction,
    pub subject_type: &'static str,
    pub subject_id: Option<Uuid>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub request: Option<RequestContext>,
}

/// A security event about a user rather than about one workspace.
#[derive(Clone, Debug)]
pub struct UserEvent {
    pub action: AuditAction,
    pub request: Option<RequestContext>,
}

/// Keys whose values never reach the audit log, whatever the shape of the object.
const REDACTED_KEYS: [&str; 15] = [
    "password",
    "password_hash",
    "passwordHash",
    "token",
    "token_hash",
    "tokenHash",
    "secret",
    "value",
    "api_key",
    "apiKey",
    "access_token",
    "accessToken",
    "refresh_token",
    "refreshToken",
    "private_key",
];

/// Replaces sensitive values with a marker, recursively.
///
/// The audit log records that a secret changed, never what it changed to. Redacting
/// here rather than at each call site means a new caller cannot leak a value by
/// forgetting.
#[must_use]
pub fn redact(value: Value) -> Value {
    match value {
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(key, nested)| {
                    let nested = if REDACTED_KEYS.contains(&key.as_str()) {
                        Value::String("[redacted]".to_owned())
                    } else {
                        redact(nested)
                    };
                    (key, nested)
                })
                .collect(),
        ),
        Value::Array(items) => Value::Array(items.into_iter().map(redact).collect()),
        other => other,
    }
}

/// Writes an entry inside the transaction making the change.
///
/// The transaction must be scoped to `entry.workspace_id`; the row-level security
/// policy refuses an entry for any other workspace.
///
/// # Errors
///
/// Returns the database error if the insert fails.
pub async fn record(tx: &ScopedTx, entry: AuditEntry) -> loco_rs::Result<()> {
    let request = entry.request.unwrap_or_default();
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO audit_log_entries
                 (workspace_id, actor_user_id, action, subject_type, subject_id,
                  before, after, ip_address, user_agent)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            [
                entry.workspace_id.into(),
                entry.actor_user_id.into(),
                entry.action.as_str().into(),
                entry.subject_type.into(),
                entry.subject_id.into(),
                entry.before.map(redact).into(),
                entry.after.map(redact).into(),
                request.ip_address.into(),
                request.user_agent.into(),
            ],
        ))
        .await?;
    Ok(())
}

/// Records a user's security event in every workspace they belong to, pending
/// invitations included.
///
/// A password change is not about one workspace, but it matters to all of them: a
/// maintainer reviewing their workspace's log should see that a member's
/// credentials changed. The scope is re-established for each entry because the
/// insert policy checks it. The transaction is left scoped to the user alone.
/// Returns the number of entries written.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn record_across_user_workspaces(
    tx: &ScopedTx,
    user_id: Uuid,
    event: UserEvent,
) -> loco_rs::Result<usize> {
    tx.rescope(Scope::user(user_id)).await?;
    let workspaces: Vec<Uuid> = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT workspace_id FROM members WHERE user_id = $1 ORDER BY workspace_id",
            [user_id.into()],
        ))
        .await?
        .into_iter()
        .map(|row| row.try_get("", "workspace_id"))
        .collect::<Result<_, _>>()?;

    for workspace_id in &workspaces {
        tx.rescope(Scope::workspace(*workspace_id, user_id)).await?;
        record(
            tx,
            AuditEntry {
                workspace_id: *workspace_id,
                actor_user_id: Some(user_id),
                action: event.action,
                subject_type: "User",
                subject_id: Some(user_id),
                before: None,
                after: None,
                request: event.request.clone(),
            },
        )
        .await?;
    }
    tx.rescope(Scope::user(user_id)).await?;
    Ok(workspaces.len())
}

/// Entries per page of the audit log.
pub const PAGE_SIZE: u64 = 50;

/// One entry as the audit log page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct AuditRow {
    pub id: Uuid,
    pub action: String,
    pub subject_type: String,
    pub subject_id: Option<Uuid>,
    pub before: Option<Value>,
    pub after: Option<Value>,
    pub created_at: DateTimeWithTimeZone,
    /// `None` when the platform acted, or the actor's account is gone.
    pub actor_name: Option<String>,
    pub actor_email: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AuditPage {
    /// Newest first.
    pub entries: Vec<AuditRow>,
    /// Pass as `before` for the next, older page. `None` on the last page.
    pub next: Option<Uuid>,
}

/// A page of the workspace's audit log, newest first.
///
/// Paged by keyset on `(created_at, id)` rather than by offset: the table only
/// grows, so an offset would get slower with every entry and would shift under a
/// reader whenever something new is recorded. `before` is the id of the last entry
/// already shown; one from another workspace, or unknown, gives an empty page.
///
/// `before`/`after` pass through [`redact`] again on the way out, so an entry written
/// before a key was added to the redaction list cannot show what it would now hide.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn page(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    before: Option<Uuid>,
) -> loco_rs::Result<Result<AuditPage, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::AuditRead) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }

    // The cursor is looked up rather than trusted from the client, so a page cannot
    // be steered by a forged timestamp, and an id from elsewhere matches nothing.
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "WITH cursor AS (
                 SELECT created_at, id FROM audit_log_entries
                 WHERE id = $2 AND workspace_id = $1
             )
             SELECT a.id, a.action, a.subject_type, a.subject_id, a.before, a.after,
                    a.created_at, u.name AS actor_name, u.email AS actor_email
             FROM audit_log_entries a
             LEFT JOIN users u ON u.id = a.actor_user_id
             WHERE a.workspace_id = $1
               AND ($2::uuid IS NULL
                    OR (a.created_at, a.id) < (SELECT created_at, id FROM cursor))
             ORDER BY a.created_at DESC, a.id DESC
             LIMIT $3",
            [
                workspace_id.into(),
                before.into(),
                i64::try_from(PAGE_SIZE + 1).unwrap_or(i64::MAX).into(),
            ],
        ))
        .await?;
    tx.commit().await?;

    let mut entries = rows
        .iter()
        .map(|row| {
            Ok(AuditRow {
                id: row.try_get("", "id")?,
                action: row.try_get("", "action")?,
                subject_type: row.try_get("", "subject_type")?,
                subject_id: row.try_get("", "subject_id")?,
                before: row.try_get::<Option<Value>>("", "before")?.map(redact),
                after: row.try_get::<Option<Value>>("", "after")?.map(redact),
                created_at: row.try_get("", "created_at")?,
                actor_name: row.try_get("", "actor_name")?,
                actor_email: row.try_get("", "actor_email")?,
            })
        })
        .collect::<loco_rs::Result<Vec<_>>>()?;
    let next = if entries.len() > usize::try_from(PAGE_SIZE).unwrap_or(usize::MAX) {
        entries.pop();
        entries.last().map(|entry| entry.id)
    } else {
        None
    };
    Ok(Ok(AuditPage { entries, next }))
}
