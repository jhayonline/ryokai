//! How far a workspace has got. What its apps are doing is in [`super::health`].

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};

use super::{Refused, workspaces::role_in};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
};

/// The getting-started checklist, read in one statement.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Summary {
    /// The getting-started checklist, from what has actually happened.
    pub github_connected: bool,
    pub has_gone_live: bool,
    pub has_variable: bool,
    pub has_teammate: bool,
}

/// How far the workspace has got, for anyone who can see its projects.
///
/// # Errors
///
/// Returns the database error if the query fails.
pub async fn summary(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<Summary, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::ProjectView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT
                 EXISTS (SELECT 1 FROM github_installations
                   WHERE workspace_id = $1 AND removed_at IS NULL) AS github,
                 EXISTS (SELECT 1 FROM deployments
                   WHERE workspace_id = $1 AND status = 'live') AS gone_live,
                 EXISTS (SELECT 1 FROM secret_bundles
                   WHERE workspace_id = $1 AND key_count > 0) AS variable,
                 (SELECT count(*) FROM members
                   WHERE workspace_id = $1 AND accepted_at IS NOT NULL) > 1 AS teammate",
            [workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    let Some(row) = row else {
        return Ok(Ok(Summary::default()));
    };
    Ok(Ok(Summary {
        github_connected: row.try_get("", "github")?,
        has_gone_live: row.try_get("", "gone_live")?,
        has_variable: row.try_get("", "variable")?,
        has_teammate: row.try_get("", "teammate")?,
    }))
}
