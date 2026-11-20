//! Audit log writes.
//!
//! [`record`] takes the transaction making the change, not a connection, and that is
//! the whole point: the entry commits with the change or not at all. An audit log
//! written on a separate connection drifts, with entries for changes that rolled
//! back and changes whose entry failed after the commit. An audit log that is
//! sometimes wrong is worse than none, because it is still believed.

use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use serde_json::Value;

use super::RequestContext;
use crate::backend::db::{Scope, scope::ScopedTx};

/// Dotted and past tense, as the `audit_log_entries_action_check` constraint requires.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuditAction {
    WorkspaceCreated,
    WorkspaceUpdated,
    MemberInvited,
    MemberRoleChanged,
    MemberRemoved,
    PasswordChanged,
    PasswordReset,
    EmailVerified,
    SessionRevoked,
}

impl AuditAction {
    pub const ALL: [Self; 9] = [
        Self::WorkspaceCreated,
        Self::WorkspaceUpdated,
        Self::MemberInvited,
        Self::MemberRoleChanged,
        Self::MemberRemoved,
        Self::PasswordChanged,
        Self::PasswordReset,
        Self::EmailVerified,
        Self::SessionRevoked,
    ];

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorkspaceCreated => "workspace.created",
            Self::WorkspaceUpdated => "workspace.updated",
            Self::MemberInvited => "member.invited",
            Self::MemberRoleChanged => "member.role_changed",
            Self::MemberRemoved => "member.removed",
            Self::PasswordChanged => "password.changed",
            Self::PasswordReset => "password.reset",
            Self::EmailVerified => "email.verified",
            Self::SessionRevoked => "session.revoked",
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
