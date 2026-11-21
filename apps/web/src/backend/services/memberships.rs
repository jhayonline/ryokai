//! Workspace membership: who is in a workspace, at what role, and how that changes.
//!
//! The rules here are the ones no database constraint can express, because they span
//! rows: a workspace always keeps an accepted owner, and nobody grants or takes away
//! authority above their own.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};
use serde_json::json;

use super::{
    Refused, RequestContext,
    accounts::{FieldError, email_is_plausible, insert_user, normalise_email},
    audit::{self, AuditAction, AuditEntry},
    verification::retire_and_insert,
    workspaces::role_in,
};
use crate::backend::{
    auth::{
        rbac::{self, Capability},
        tokens::{self, INVITATION_TTL_SECONDS},
    },
    db::{Scope, scope, scope::ScopedTx},
    models::enums::MemberRole,
};

/// One row of a workspace's team.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    pub id: Uuid,
    pub user_id: Uuid,
    pub name: String,
    pub email: String,
    pub role: MemberRole,
    /// `None` while an invitation is outstanding.
    pub accepted_at: Option<DateTimeWithTimeZone>,
    pub created_at: DateTimeWithTimeZone,
}

/// A membership that has just ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Removed {
    pub user_id: Uuid,
    /// The actor left, rather than removed someone else.
    pub was_self: bool,
}

/// Everyone in the workspace, owners first, pending invitations included.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn list(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<Vec<Member>, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::MemberView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT m.id, m.user_id, u.name, u.email, m.role, m.accepted_at, m.created_at
             FROM members m JOIN users u ON u.id = m.user_id
             WHERE m.workspace_id = $1
             ORDER BY m.role DESC, m.created_at, u.email",
            [workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    let members = rows
        .iter()
        .map(|row| {
            Ok(Member {
                id: row.try_get("", "id")?,
                user_id: row.try_get("", "user_id")?,
                name: row.try_get("", "name")?,
                email: row.try_get("", "email")?,
                role: row.try_get("", "role")?,
                accepted_at: row.try_get("", "accepted_at")?,
                created_at: row.try_get("", "created_at")?,
            })
        })
        .collect::<loco_rs::Result<_>>()?;
    Ok(Ok(members))
}

/// Gives a member a new role.
///
/// # Errors
///
/// Returns the database error if a query fails. A refused change writes nothing.
pub async fn change_role(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    member_id: Uuid,
    role: MemberRole,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<(), Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    lock_owners(&tx, workspace_id).await?;

    let Some(actor_role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(actor_role, Capability::MemberChangeRole) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    if role > actor_role {
        return Ok(Err(Refused::CannotGrant(role)));
    }
    let Some(target) = load(&tx, workspace_id, member_id).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if target.user_id == actor {
        return Ok(Err(Refused::OwnRole));
    }
    // Demoting someone above you would let a maintainer strip an owner's authority.
    if target.role > actor_role {
        return Ok(Err(Refused::OutranksYou(target.role)));
    }
    if target.role == role {
        return Ok(Ok(()));
    }
    if target.role == MemberRole::Owner
        && !another_owner_remains(&tx, workspace_id, target.user_id).await?
    {
        return Ok(Err(Refused::LastOwner));
    }

    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE members SET role = $2::member_role WHERE id = $1",
            [member_id.into(), role.as_str().into()],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::MemberRoleChanged,
            subject_type: "Member",
            subject_id: Some(member_id),
            before: Some(json!({ "role": target.role.as_str() })),
            after: Some(json!({ "role": role.as_str() })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(()))
}

/// Removes a member, or lets the actor leave.
///
/// Leaving needs no capability. Removing someone else needs `member.remove` and
/// authority over their role. Either way the workspace must keep an accepted owner.
/// The removed person's sessions stay live: access is checked against an accepted
/// membership on every request, so this workspace is closed to them from their next
/// one, and their other workspaces are not disturbed.
///
/// # Errors
///
/// Returns the database error if a query fails. A refused removal writes nothing.
pub async fn remove(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    member_id: Uuid,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Removed, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    lock_owners(&tx, workspace_id).await?;

    let Some(actor_role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    let Some(target) = load(&tx, workspace_id, member_id).await? else {
        return Ok(Err(Refused::NotFound));
    };
    let was_self = target.user_id == actor;
    if !was_self {
        if let Err(forbidden) = rbac::require(actor_role, Capability::MemberRemove) {
            return Ok(Err(Refused::Forbidden(forbidden.0)));
        }
        if target.role > actor_role {
            return Ok(Err(Refused::OutranksYou(target.role)));
        }
    }
    if target.role == MemberRole::Owner
        && !another_owner_remains(&tx, workspace_id, target.user_id).await?
    {
        return Ok(Err(Refused::LastOwner));
    }

    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "DELETE FROM members WHERE id = $1",
            [member_id.into()],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::MemberRemoved,
            subject_type: "Member",
            subject_id: Some(member_id),
            before: Some(json!({ "userId": target.user_id, "role": target.role.as_str() })),
            after: None,
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(Removed {
        user_id: target.user_id,
        was_self,
    }))
}

/// Someone who has just been invited.
pub struct Invited {
    pub member_id: Uuid,
    pub user_id: Uuid,
    pub email: String,
    pub name: String,
    pub role: MemberRole,
    /// The invitee cannot sign in yet. They were sent `setup_token` and join when
    /// they use it to set a password.
    pub needs_setup: bool,
    /// Present exactly when `needs_setup` is. Sent by email, never stored in
    /// plaintext.
    pub setup_token: Option<String>,
    pub workspace_name: String,
    pub workspace_slug: String,
}

impl std::fmt::Debug for Invited {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Invited")
            .field("member_id", &self.member_id)
            .field("user_id", &self.user_id)
            .field("role", &self.role)
            .field("needs_setup", &self.needs_setup)
            .finish_non_exhaustive()
    }
}

/// Invites someone to a workspace by email.
///
/// Someone who can already sign in is added at once: the workspace simply appears in
/// their list. Anyone else (a new address, or someone invited before who never set a
/// password) gets a pending membership and a set-a-password token. Until they use it
/// they hold nothing, because every access check requires an accepted membership. A
/// mistyped address therefore creates an inert row, not access for a stranger.
///
/// # Errors
///
/// Returns the database error if a query fails. A refused invitation writes nothing.
pub async fn invite(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    email: &str,
    role: MemberRole,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Invited, Refused>> {
    let email = normalise_email(email);
    if !email_is_plausible(&email) {
        return Ok(Err(Refused::Invalid(vec![FieldError {
            field: "email",
            message: "Enter an email address, like ama@example.com.".to_owned(),
        }])));
    }

    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(actor_role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(actor_role, Capability::MemberInvite) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    if role > actor_role {
        return Ok(Err(Refused::CannotGrant(role)));
    }

    let invitee = find_or_create_user(&tx, &email).await?;
    let member = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO members (workspace_id, user_id, role, invited_by_user_id, accepted_at)
             VALUES ($1, $2, $3::member_role, $4, CASE WHEN $5 THEN NULL ELSE now() END)
             ON CONFLICT (workspace_id, user_id) DO NOTHING
             RETURNING id",
            [
                workspace_id.into(),
                invitee.id.into(),
                role.as_str().into(),
                actor.into(),
                invitee.needs_setup.into(),
            ],
        ))
        .await?;
    let Some(member) = member else {
        return Ok(Err(Refused::AlreadyMember));
    };
    let member_id: Uuid = member.try_get("", "id")?;

    let setup_token = if invitee.needs_setup {
        let token = tokens::new_opaque();
        retire_and_insert(
            tx.conn(),
            "password_reset_tokens",
            invitee.id,
            &token.hash,
            INVITATION_TTL_SECONDS,
        )
        .await?;
        Some(token.token)
    } else {
        None
    };

    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::MemberInvited,
            subject_type: "Member",
            subject_id: Some(member_id),
            before: None,
            after: Some(json!({
                "email": email,
                "role": role.as_str(),
                "newAccount": invitee.needs_setup,
            })),
            request,
        },
    )
    .await?;

    let workspace = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT name, slug FROM workspaces WHERE id = $1",
            [workspace_id.into()],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("workspace vanished during an invitation"))?;
    tx.commit().await?;

    Ok(Ok(Invited {
        member_id,
        user_id: invitee.id,
        email,
        name: invitee.name,
        role,
        needs_setup: invitee.needs_setup,
        setup_token,
        workspace_name: workspace.try_get("", "name")?,
        workspace_slug: workspace.try_get("", "slug")?,
    }))
}

struct Invitee {
    id: Uuid,
    name: String,
    /// No credentials yet, so they cannot sign in.
    needs_setup: bool,
}

async fn find_or_create_user(tx: &ScopedTx, email: &str) -> loco_rs::Result<Invitee> {
    let find = || async {
        tx.conn()
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT u.id, u.name, c.user_id IS NULL AS needs_setup
                 FROM users u LEFT JOIN user_credentials c ON c.user_id = u.id
                 WHERE u.email = $1 AND u.deleted_at IS NULL",
                [email.into()],
            ))
            .await
    };
    if let Some(row) = find().await? {
        return Ok(Invitee {
            id: row.try_get("", "id")?,
            name: row.try_get("", "name")?,
            needs_setup: row.try_get("", "needs_setup")?,
        });
    }

    // The name is a placeholder until they set up their account. The local part of
    // the address reads better in a member list than an empty string.
    let name = email.split('@').next().unwrap_or(email);
    if let Some(id) = insert_user(tx.conn(), email, name).await? {
        return Ok(Invitee {
            id,
            name: name.to_owned(),
            needs_setup: true,
        });
    }
    // Someone signed up with this address between the lookup and the insert.
    let row = find()
        .await?
        .ok_or_else(|| loco_rs::Error::string("user vanished after a unique violation"))?;
    Ok(Invitee {
        id: row.try_get("", "id")?,
        name: row.try_get("", "name")?,
        needs_setup: row.try_get("", "needs_setup")?,
    })
}

struct Target {
    user_id: Uuid,
    role: MemberRole,
}

async fn load(
    tx: &ScopedTx,
    workspace_id: Uuid,
    member_id: Uuid,
) -> loco_rs::Result<Option<Target>> {
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT user_id, role FROM members WHERE id = $1 AND workspace_id = $2",
            [member_id.into(), workspace_id.into()],
        ))
        .await?;
    row.map(|row| {
        Ok(Target {
            user_id: row.try_get("", "user_id")?,
            role: row.try_get("", "role")?,
        })
    })
    .transpose()
}

/// Serializes every change that could affect who owns the workspace.
///
/// Without it, two owners demoting each other at the same moment each see the other
/// as the remaining owner, both commit, and the workspace is left with none. Taking
/// the lock before reading the actor's role also means a change waits for, and then
/// sees, any concurrent change to the actor's own standing.
async fn lock_owners(tx: &ScopedTx, workspace_id: Uuid) -> loco_rs::Result<()> {
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT id FROM members WHERE workspace_id = $1 AND role = 'owner' FOR UPDATE",
            [workspace_id.into()],
        ))
        .await?;
    Ok(())
}

/// The invariant no constraint expresses: a workspace never loses its last accepted
/// owner. A pending invitation does not count, because nobody may ever accept it.
async fn another_owner_remains(
    tx: &ScopedTx,
    workspace_id: Uuid,
    excluding: Uuid,
) -> loco_rs::Result<bool> {
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT EXISTS (
                 SELECT 1 FROM members
                 WHERE workspace_id = $1 AND role = 'owner'
                   AND accepted_at IS NOT NULL AND user_id <> $2
             ) AS remains",
            [workspace_id.into(), excluding.into()],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("EXISTS returned no row"))?;
    Ok(row.try_get("", "remains")?)
}

/// Accepts every invitation still outstanding for a user. Returns how many.
///
/// An invited person has no password until they set one through a reset link, so
/// completing that reset is what proves they control the invited address. Their
/// invitations are accepted at that moment.
///
/// Reading the pending rows needs only the user's scope (`members_own`). Updating one
/// needs that workspace's scope (`members_in_scope`), so the scope is set per row. The
/// transaction is left scoped to the user alone.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn accept_pending(tx: &ScopedTx, user_id: Uuid) -> loco_rs::Result<u64> {
    tx.rescope(Scope::user(user_id)).await?;
    let pending: Vec<Uuid> = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT workspace_id FROM members
             WHERE user_id = $1 AND accepted_at IS NULL
             ORDER BY workspace_id",
            [user_id.into()],
        ))
        .await?
        .into_iter()
        .map(|row| row.try_get("", "workspace_id"))
        .collect::<Result<_, _>>()?;

    let mut accepted = 0;
    for workspace_id in pending {
        tx.rescope(Scope::workspace(workspace_id, user_id)).await?;
        accepted += tx
            .conn()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "UPDATE members SET accepted_at = now()
                 WHERE workspace_id = $1 AND user_id = $2 AND accepted_at IS NULL",
                [workspace_id.into(), user_id.into()],
            ))
            .await?
            .rows_affected();
    }
    tx.rescope(Scope::user(user_id)).await?;
    Ok(accepted)
}
