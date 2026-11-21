//! Projects as the console lists them.
//!
//! Read-only for now. Creating a project needs the GitHub App (phase 3); what is here
//! is what the empty project list on a new workspace needs.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};

use super::{Refused, workspaces::role_in};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectSummary {
    pub id: Uuid,
    pub name: String,
    pub slug: String,
    pub created_at: DateTimeWithTimeZone,
}

/// The workspace's live projects, by name. Soft-deleted projects are left out.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn list(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<Vec<ProjectSummary>, Refused>> {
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
            "SELECT id, name, slug, created_at FROM projects
             WHERE workspace_id = $1 AND deleted_at IS NULL
             ORDER BY lower(name), slug",
            [workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    let projects = rows
        .iter()
        .map(|row| {
            Ok(ProjectSummary {
                id: row.try_get("", "id")?,
                name: row.try_get("", "name")?,
                slug: row.try_get("", "slug")?,
                created_at: row.try_get("", "created_at")?,
            })
        })
        .collect::<loco_rs::Result<_>>()?;
    Ok(Ok(projects))
}
