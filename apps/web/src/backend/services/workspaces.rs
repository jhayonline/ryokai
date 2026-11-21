//! Workspaces as seen by a signed-in user: listing, access, creation and renaming.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};
use serde::Serialize;
use serde_json::json;

use super::{
    RequestContext,
    accounts::execute,
    audit::{self, AuditAction, AuditEntry},
    slug,
};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope, scope::ScopedTx},
    models::enums::MemberRole,
};

/// A workspace that has just been created, with its creator as owner.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewWorkspace {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct WorkspaceSummary {
    pub id: Uuid,
    pub slug: String,
    pub name: String,
    pub role: MemberRole,
}

/// A user's standing in one workspace, resolved for a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkspaceAccess {
    pub workspace: WorkspaceSummary,
    pub capabilities: Vec<Capability>,
}

impl WorkspaceAccess {
    #[must_use]
    pub fn can(&self, capability: Capability) -> bool {
        rbac::can(self.workspace.role, capability)
    }
}

const SELECT: &str = "SELECT w.id, w.slug, w.name, m.role
     FROM workspaces w JOIN members m ON m.workspace_id = w.id
     WHERE m.user_id = $1 AND m.accepted_at IS NOT NULL AND w.deleted_at IS NULL";

/// The workspaces a user has joined, oldest first. Pending invitations are excluded.
///
/// # Errors
///
/// Returns the database error if the query fails.
pub async fn list_for(
    db: &DatabaseConnection,
    user_id: Uuid,
) -> loco_rs::Result<Vec<WorkspaceSummary>> {
    let tx = scope::begin(db, Scope::user(user_id)).await?;
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!("{SELECT} ORDER BY w.created_at, w.slug"),
            [user_id.into()],
        ))
        .await?;
    tx.commit().await?;
    rows.iter().map(summary).collect()
}

/// The user's access to the workspace at `slug`.
///
/// `None` both when the workspace does not exist and when it belongs to someone
/// else. Slugs appear in URLs people share, and answering the two cases differently
/// would turn the address bar into a directory of who uses Ryokai.
///
/// # Errors
///
/// Returns the database error if the query fails.
pub async fn access(
    db: &DatabaseConnection,
    user_id: Uuid,
    slug: &str,
) -> loco_rs::Result<Option<WorkspaceAccess>> {
    let tx = scope::begin(db, Scope::user(user_id)).await?;
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!("{SELECT} AND w.slug = $2"),
            [user_id.into(), slug.into()],
        ))
        .await?;
    tx.commit().await?;
    row.as_ref().map(summary).transpose().map(|workspace| {
        workspace.map(|workspace| WorkspaceAccess {
            capabilities: rbac::capabilities_of(workspace.role),
            workspace,
        })
    })
}

fn summary(row: &sea_orm::QueryResult) -> loco_rs::Result<WorkspaceSummary> {
    Ok(WorkspaceSummary {
        id: row.try_get("", "id")?,
        slug: row.try_get("", "slug")?,
        name: row.try_get("", "name")?,
        role: row.try_get("", "role")?,
    })
}

/// Builds a workspace inside the caller's transaction: the workspace, its owner's
/// accepted membership, its wallet and the `workspace.created` entry.
///
/// Sign-up and the console's "new workspace" both come through here, so a workspace
/// is never missing a wallet or an owner depending on where it was made. The name
/// must already be trimmed and validated. The transaction is left scoped to the new
/// workspace.
///
/// # Errors
///
/// Returns the database error if an insert fails, or an error if every slug
/// candidate is taken.
pub async fn create(
    tx: &ScopedTx,
    owner: Uuid,
    name: &str,
    request: Option<RequestContext>,
) -> loco_rs::Result<NewWorkspace> {
    // The id is generated here rather than by the database so the scope can name it
    // before the row exists. Under row-level security, `INSERT ... RETURNING` needs
    // the new row to be visible, and a workspace inserted outside its own scope is
    // visible through no policy.
    let id = Uuid::new_v4();
    tx.rescope(Scope::workspace(id, owner)).await?;
    let slug = insert_workspace(tx.conn(), id, name).await?;

    execute(
        tx.conn(),
        "INSERT INTO members (workspace_id, user_id, role, accepted_at)
         VALUES ($1, $2, 'owner', now())",
        vec![id.into(), owner.into()],
    )
    .await?;
    execute(
        tx.conn(),
        "INSERT INTO wallets (workspace_id) VALUES ($1)",
        vec![id.into()],
    )
    .await?;
    audit::record(
        tx,
        AuditEntry {
            workspace_id: id,
            actor_user_id: Some(owner),
            action: AuditAction::WorkspaceCreated,
            subject_type: "Workspace",
            subject_id: Some(id),
            before: None,
            after: Some(json!({ "name": name, "slug": slug })),
            request,
        },
    )
    .await?;

    Ok(NewWorkspace {
        id,
        slug,
        name: name.to_owned(),
    })
}

async fn insert_workspace<C: ConnectionTrait>(
    conn: &C,
    id: Uuid,
    name: &str,
) -> loco_rs::Result<String> {
    for candidate in slug::candidates(name) {
        let inserted = conn
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "INSERT INTO workspaces (id, name, slug) VALUES ($1, $2, $3)
                 ON CONFLICT (slug) DO NOTHING RETURNING slug",
                [id.into(), name.into(), candidate.into()],
            ))
            .await?;
        if let Some(row) = inserted {
            return Ok(row.try_get("", "slug")?);
        }
    }
    Err(loco_rs::Error::string(
        "could not find an available workspace slug",
    ))
}
