//! Site pictures as the project page shows them, and asking for a new one.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};

use super::{Refused, workspaces::role_in};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
};

/// What the project page knows about an environment's picture.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct PreviewState {
    /// The newest captured picture: its id (for cache busting) and storage key.
    pub latest: Option<Captured>,
    /// A picture newer than `latest` is queued or being taken.
    pub pending: bool,
    /// Why the newest attempt failed, when it did and nothing newer is pending.
    pub failure: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Captured {
    pub id: Uuid,
    pub object_key: String,
    pub captured_at: DateTimeWithTimeZone,
}

/// The newest picture of an environment, and whether another is on its way. Reads
/// two rows through the partial indexes on `site_previews`.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn state(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<Result<PreviewState, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::EnvironmentView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let latest = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT id, object_key, captured_at FROM site_previews
             WHERE environment_id = $1 AND workspace_id = $2 AND status = 'captured'
             ORDER BY captured_at DESC LIMIT 1",
            [environment_id.into(), workspace_id.into()],
        ))
        .await?
        .map(|row| -> loco_rs::Result<Captured> {
            Ok(Captured {
                id: row.try_get("", "id")?,
                object_key: row.try_get("", "object_key")?,
                captured_at: row.try_get("", "captured_at")?,
            })
        })
        .transpose()?;
    let newest = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT status::text AS status, failure_reason FROM site_previews
             WHERE environment_id = $1 AND workspace_id = $2
             ORDER BY requested_at DESC LIMIT 1",
            [environment_id.into(), workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    let (pending, failure) = match newest {
        Some(row) => {
            let status: String = row.try_get("", "status")?;
            (
                matches!(status.as_str(), "queued" | "capturing"),
                if status == "failed" {
                    row.try_get("", "failure_reason")?
                } else {
                    None
                },
            )
        }
        None => (false, None),
    };
    Ok(Ok(PreviewState {
        latest,
        pending,
        failure,
    }))
}

/// Asks for a new picture. `Ok(false)` when one was asked for under a minute ago,
/// which keeps a held-down button from queueing a browser's worth of work.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn request(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<Result<bool, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::EnvironmentDeploy) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let inserted = tx
        .conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO site_previews (workspace_id, environment_id)
             SELECT $1, e.id FROM environments e
             WHERE e.id = $2 AND e.workspace_id = $1 AND e.deleted_at IS NULL
               AND NOT EXISTS (
                   SELECT 1 FROM site_previews p
                   WHERE p.environment_id = e.id AND p.requested_at > now() - interval '1 minute'
               )",
            [workspace_id.into(), environment_id.into()],
        ))
        .await?
        .rows_affected();
    tx.commit().await?;
    Ok(Ok(inserted == 1))
}
