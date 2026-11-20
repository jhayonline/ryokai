//! Workspace membership as seen by a signed-in user.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};
use serde::Serialize;

use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
    models::enums::MemberRole,
};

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
