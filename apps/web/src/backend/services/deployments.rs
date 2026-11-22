//! Deployments, revisions and build logs as the console reads them.
//!
//! Every query here is a lookup by key or a bounded, keyset-paged range over an
//! indexed column, so a page stays as quick for a workspace's ten-thousandth
//! deployment as for its first.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};

use super::{Refused, workspaces::role_in};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope, scope::ScopedTx},
};

/// Deployments per page of the list.
pub const PAGE_SIZE: u64 = 30;
/// Build log lines per read. A live build streams through `relay` instead.
pub const LOG_LINES: u64 = 2000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeploymentRow {
    pub id: Uuid,
    pub project_slug: String,
    pub project_name: String,
    pub environment_id: Uuid,
    pub environment_name: String,
    pub status: String,
    pub trigger: String,
    pub branch: String,
    pub commit: String,
    pub message: String,
    pub framework: String,
    pub failure_reason: Option<String>,
    pub queued_at: DateTimeWithTimeZone,
    pub finished_at: Option<DateTimeWithTimeZone>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeploymentDetail {
    pub row: DeploymentRow,
    pub started_at: Option<DateTimeWithTimeZone>,
    pub build_started_at: Option<DateTimeWithTimeZone>,
    pub build_finished_at: Option<DateTimeWithTimeZone>,
    /// The revision this deployment produced or released, once it has one.
    pub revision_version: Option<i32>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeploymentPage {
    pub rows: Vec<DeploymentRow>,
    /// Pass as `before` for the next, older page.
    pub next: Option<Uuid>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogLine {
    pub sequence: i32,
    pub stream: String,
    pub message: String,
    pub at: DateTimeWithTimeZone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RevisionRow {
    pub id: Uuid,
    pub version: i32,
    pub commit: Option<String>,
    pub image_digest: String,
    pub created_at: DateTimeWithTimeZone,
    /// This revision is what the environment is meant to be serving.
    pub serving: bool,
}

const ROW_COLUMNS: &str = "d.id, p.slug AS project_slug, p.name AS project_name,
     e.id AS environment_id, e.name AS environment_name, d.status::text AS status,
     d.trigger::text AS trigger, d.source_branch, d.source_commit, d.source_message,
     d.framework::text AS framework, d.failure_reason, d.queued_at, d.finished_at";

const ROW_FROM: &str = "FROM deployments d
     JOIN environments e ON e.id = d.environment_id
     JOIN projects p ON p.id = e.project_id";

/// Opens a transaction scoped to the workspace, after checking the actor may view
/// environments in it.
async fn viewer(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<ScopedTx, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::EnvironmentView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    Ok(Ok(tx))
}

fn row(result: &sea_orm::QueryResult) -> loco_rs::Result<DeploymentRow> {
    Ok(DeploymentRow {
        id: result.try_get("", "id")?,
        project_slug: result.try_get("", "project_slug")?,
        project_name: result.try_get("", "project_name")?,
        environment_id: result.try_get("", "environment_id")?,
        environment_name: result.try_get("", "environment_name")?,
        status: result.try_get("", "status")?,
        trigger: result.try_get("", "trigger")?,
        branch: result.try_get("", "source_branch")?,
        commit: result.try_get("", "source_commit")?,
        message: result.try_get("", "source_message")?,
        framework: result.try_get("", "framework")?,
        failure_reason: result.try_get("", "failure_reason")?,
        queued_at: result.try_get("", "queued_at")?,
        finished_at: result.try_get("", "finished_at")?,
    })
}

/// The workspace's deployments, newest first, optionally for one project.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn list(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    project_slug: Option<&str>,
    before: Option<Uuid>,
) -> loco_rs::Result<Result<DeploymentPage, Refused>> {
    let tx = match viewer(db, workspace_id, actor).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!(
                "WITH cursor AS (
                     SELECT queued_at, id FROM deployments WHERE id = $3 AND workspace_id = $1
                 )
                 SELECT {ROW_COLUMNS} {ROW_FROM}
                 WHERE d.workspace_id = $1 AND p.deleted_at IS NULL
                   AND ($2::text IS NULL OR p.slug = $2)
                   AND ($3::uuid IS NULL
                        OR (d.queued_at, d.id) < (SELECT queued_at, id FROM cursor))
                 ORDER BY d.queued_at DESC, d.id DESC
                 LIMIT $4"
            ),
            [
                workspace_id.into(),
                project_slug.map(str::to_owned).into(),
                before.into(),
                i64::try_from(PAGE_SIZE + 1).unwrap_or(i64::MAX).into(),
            ],
        ))
        .await?;
    tx.commit().await?;
    let mut rows = rows.iter().map(row).collect::<loco_rs::Result<Vec<_>>>()?;
    let next = if rows.len() > usize::try_from(PAGE_SIZE).unwrap_or(usize::MAX) {
        rows.pop();
        rows.last().map(|row| row.id)
    } else {
        None
    };
    Ok(Ok(DeploymentPage { rows, next }))
}

/// One deployment, with the time each stage began.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn detail(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    deployment_id: Uuid,
) -> loco_rs::Result<Result<DeploymentDetail, Refused>> {
    let tx = match viewer(db, workspace_id, actor).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    let found = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!(
                "SELECT {ROW_COLUMNS}, d.started_at, d.build_started_at, d.build_finished_at,
                        r.version AS revision_version
                 {ROW_FROM}
                 LEFT JOIN revisions r ON r.id = d.revision_id
                 WHERE d.id = $1 AND d.workspace_id = $2"
            ),
            [deployment_id.into(), workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    let Some(found) = found else {
        return Ok(Err(Refused::NotFound));
    };
    Ok(Ok(DeploymentDetail {
        row: row(&found)?,
        started_at: found.try_get("", "started_at")?,
        build_started_at: found.try_get("", "build_started_at")?,
        build_finished_at: found.try_get("", "build_finished_at")?,
        revision_version: found.try_get("", "revision_version")?,
    }))
}

/// The stored build log after `after_sequence`, in order. `forge` redacts secrets
/// before a line is written, so what is stored never contained one.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn log(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    deployment_id: Uuid,
    after_sequence: Option<i32>,
) -> loco_rs::Result<Result<Vec<LogLine>, Refused>> {
    let tx = match viewer(db, workspace_id, actor).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT sequence, stream::text AS stream, message, at
             FROM deployment_log_lines
             WHERE deployment_id = $1 AND workspace_id = $2 AND sequence > $3
             ORDER BY sequence
             LIMIT $4",
            [
                deployment_id.into(),
                workspace_id.into(),
                after_sequence.unwrap_or(-1).into(),
                i64::try_from(LOG_LINES).unwrap_or(i64::MAX).into(),
            ],
        ))
        .await?;
    tx.commit().await?;
    let lines = rows
        .iter()
        .map(|line| {
            Ok(LogLine {
                sequence: line.try_get("", "sequence")?,
                stream: line.try_get("", "stream")?,
                message: line.try_get("", "message")?,
                at: line.try_get("", "at")?,
            })
        })
        .collect::<loco_rs::Result<_>>()?;
    Ok(Ok(lines))
}

/// An environment's revisions, newest first, with the one meant to be serving marked.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn revisions(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<Result<Vec<RevisionRow>, Refused>> {
    let tx = match viewer(db, workspace_id, actor).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT r.id, r.version, a.source_commit, a.image_digest, r.created_at,
                    (e.active_revision_id = r.id) IS TRUE AS serving
             FROM revisions r
             JOIN artifacts a ON a.id = r.artifact_id
             JOIN environments e ON e.id = r.environment_id
             WHERE r.environment_id = $1 AND r.workspace_id = $2
             ORDER BY r.version DESC
             LIMIT 50",
            [environment_id.into(), workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    let revisions = rows
        .iter()
        .map(|revision| {
            Ok(RevisionRow {
                id: revision.try_get("", "id")?,
                version: revision.try_get("", "version")?,
                commit: revision.try_get("", "source_commit")?,
                image_digest: revision.try_get("", "image_digest")?,
                created_at: revision.try_get("", "created_at")?,
                serving: revision.try_get("", "serving")?,
            })
        })
        .collect::<loco_rs::Result<_>>()?;
    Ok(Ok(revisions))
}
