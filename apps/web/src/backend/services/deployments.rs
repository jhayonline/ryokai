//! Deployments, revisions and build logs as the console reads them.
//!
//! Every query here is a lookup by key or a bounded, keyset-paged range over an
//! indexed column, so a page stays as quick for a workspace's ten-thousandth
//! deployment as for its first.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};

use serde::Deserialize;
use serde_json::json;

use super::{
    Refused, RequestContext,
    audit::{self, AuditAction, AuditEntry},
    workspaces::role_in,
};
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
    /// What it failed at, if it failed since that has been recorded.
    pub failure_kind: Option<String>,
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
    pub repository: Option<String>,
    /// The built image's digest, once the build has published one.
    pub image_digest: Option<String>,
    /// Whether it is for a pull request's preview.
    pub is_preview: bool,
    /// Whether it was stopped for breaking what is live, and may be released anyway.
    pub can_release_anyway: bool,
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
    /// Whether the environment is set to this revision. Not whether it is serving:
    /// what was serving before keeps doing so until this one is ready.
    pub current: bool,
    pub state: RevisionState,
    /// Whether the environment's variables have changed since this was released, so
    /// that a rollback to it has to choose between them. See [`Variables`].
    pub variables_changed: bool,
    /// When its code was built. Its number and `created_at` do not say how new the code
    /// is: a rollback with newer variables gives old code a new revision.
    pub built_at: DateTimeWithTimeZone,
    /// The message of the commit it was built from, or empty.
    pub message: String,
    /// The newest attempt to release it that was not cancelled.
    pub last: Option<LastRelease>,
    /// Whether that was stopped for breaking the code the environment is still set to.
    pub blocked: bool,
}

/// How an attempt to release a revision went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LastRelease {
    pub deployment_id: Uuid,
    pub status: String,
    pub failure_kind: Option<String>,
}

/// What a rollback is asked to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rollback {
    pub revision_id: Uuid,
    pub variables: Variables,
    pub replacing: Replacing,
}

/// What the environment must still be set to for a rollback to go ahead.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Replacing {
    /// Whatever it is set to now.
    #[default]
    Anything,
    /// What the person was shown when they confirmed, or nothing.
    Shown(Option<Uuid>),
}

/// Which variables a rollback runs an earlier revision's code with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Variables {
    /// The environment's current ones. The default, because the revision's own can hold
    /// a password that has since been replaced, or a key that was replaced because it
    /// leaked and may still work.
    #[default]
    Current,
    /// The ones it was released with, for when a change to them is what went wrong.
    Original,
}

/// The id of environment `e`'s newest variables, or null if it has never had any.
const NEWEST_VARIABLES: &str = "(SELECT b.id FROM secret_bundles b
       WHERE b.environment_id = e.id ORDER BY b.version DESC LIMIT 1)";

/// What a revision is doing, whatever the environment is set to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RevisionState {
    /// Answering requests, or asleep and the one that would.
    Serving,
    /// Being checked, or switched to and being started.
    Starting,
    /// The last thing asked for, and it did not start. It may be tried again.
    NotStarted,
    /// None of these.
    Idle,
}

impl RevisionState {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Serving => "serving",
            Self::Starting => "starting",
            Self::NotStarted => "not_started",
            Self::Idle => "idle",
        }
    }

    fn read(row: &sea_orm::QueryResult) -> Result<Self, sea_orm::DbErr> {
        let state: String = row.try_get("", "state")?;
        Ok(match state.as_str() {
            "serving" => Self::Serving,
            "starting" => Self::Starting,
            "not_started" => Self::NotStarted,
            _ => Self::Idle,
        })
    }
}

/// A [`RevisionState`], for revision `r` of environment `e`.
///
/// From the pods the controller last saw ready, because two can be serving at once
/// while the environment switches. Not a check's, which get no traffic. Without any,
/// the latest attempt to release the current one says how that went; one that went live
/// is asleep. Any other is starting if it is being checked, and did not start if it was
/// the environment's latest release, a rollback, and failed.
const REVISION_STATE: &str = "CASE
       WHEN (e.active_revision_id = r.id AND e.status = 'running')
         OR EXISTS (SELECT 1 FROM replicas p
                     WHERE p.environment_id = e.id AND p.revision_id = r.id
                       AND p.process_type = 'web' AND p.phase = 'ready'
                       AND p.checking_deployment_id IS NULL
                       AND p.stopped_at IS NULL) THEN 'serving'
       WHEN EXISTS (SELECT 1 FROM deployments c
                     WHERE c.id = e.checking_deployment_id AND c.revision_id = r.id
                       AND c.status = 'releasing') THEN 'starting'
       WHEN e.active_revision_id IS DISTINCT FROM r.id THEN
            CASE WHEN r.id = (SELECT CASE WHEN d.status = 'failed' AND d.trigger = 'rollback'
                                          THEN d.revision_id END
                                FROM deployments d
                               WHERE d.environment_id = e.id AND d.revision_id IS NOT NULL
                               ORDER BY d.queued_at DESC, d.id DESC
                               LIMIT 1)
                 THEN 'not_started' ELSE 'idle' END
       ELSE CASE (SELECT d.status::text FROM deployments d
                   WHERE d.environment_id = e.id AND d.revision_id = r.id
                   ORDER BY d.queued_at DESC, d.id DESC
                   LIMIT 1)
            WHEN 'releasing' THEN 'starting'
            WHEN 'failed' THEN 'not_started'
            ELSE 'serving' END
     END AS state";

/// `status` is the deployment's own, except that a live deployment with a newer live
/// one in the same environment (a later deploy, or a rollback) reads `superseded`.
/// Only the newest is serving; calling the rest live would say every old build is up.
const ROW_COLUMNS: &str = "d.id, p.slug AS project_slug, p.name AS project_name,
     e.id AS environment_id, e.name AS environment_name,
     CASE WHEN d.status = 'live' AND EXISTS (
            SELECT 1 FROM deployments newer
             WHERE newer.environment_id = d.environment_id AND newer.status = 'live'
               AND (newer.queued_at, newer.id) > (d.queued_at, d.id))
          THEN 'superseded' ELSE d.status::text END AS status,
     d.trigger::text AS trigger, d.source_branch, d.source_commit, d.source_message,
     d.framework::text AS framework, d.failure_reason,
     d.failure_kind::text AS failure_kind, d.queued_at, d.finished_at";

const ROW_FROM: &str = "FROM deployments d
     JOIN environments e ON e.id = d.environment_id
     JOIN projects p ON p.id = e.project_id";

/// Whether deployment `d` of environment `e` was stopped for breaking what was live, and
/// that is still what it would replace: the same code, though perhaps with newer
/// variables.
const STILL_BREAKS: &str = "(d.status = 'failed' AND d.breaks_previous
     AND EXISTS (SELECT 1 FROM revisions live
                   JOIN revisions broken ON broken.artifact_id = live.artifact_id
                  WHERE live.id = e.active_revision_id
                    AND broken.id = d.previous_revision_id))";

/// Whether deployment `d` of environment `e`, which [`STILL_BREAKS`] what is live, may be
/// released anyway: nobody has deployed anything since, and nothing is being checked.
const NOTHING_SINCE: &str = "(NOT EXISTS (SELECT 1 FROM deployments newer
                      WHERE newer.environment_id = d.environment_id
                        AND newer.trigger <> 'rollback' AND newer.status <> 'cancelled'
                        AND (newer.queued_at, newer.id) > (d.queued_at, d.id))
     AND NOT EXISTS (SELECT 1 FROM deployments c
                      WHERE c.environment_id = d.environment_id
                        AND c.status = 'releasing'))";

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
        failure_kind: result.try_get("", "failure_kind")?,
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
                        r.version AS revision_version, g.repository_full_name, a.image_digest,
                        e.kind = 'preview' AS is_preview,
                        ({STILL_BREAKS} AND {NOTHING_SINCE}) AS can_release_anyway
                 {ROW_FROM}
                 LEFT JOIN revisions r ON r.id = d.revision_id
                 LEFT JOIN git_sources g ON g.project_id = p.id
                 LEFT JOIN artifacts a ON a.id = d.artifact_id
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
        repository: found.try_get("", "repository_full_name")?,
        image_digest: found.try_get("", "image_digest")?,
        is_preview: found.try_get("", "is_preview")?,
        can_release_anyway: found.try_get("", "can_release_anyway")?,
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

/// An environment's revisions, newest first, with what each is doing.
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
            format!(
                // The current one is always listed, however many are newer.
                "SELECT r.id, r.version, a.source_commit, a.image_digest, r.created_at,
                        (e.active_revision_id = r.id) IS TRUE AS current,
                        r.secret_bundle_id IS DISTINCT FROM {NEWEST_VARIABLES}
                            AS variables_changed,
                        a.created_at AS built_at,
                        coalesce((SELECT built.source_message FROM deployments built
                                   WHERE built.artifact_id = a.id
                                     AND built.environment_id = e.id
                                     AND built.source_message <> ''
                                   ORDER BY built.queued_at LIMIT 1), '') AS message,
                        last.id AS last_id, last.status AS last_status,
                        last.failure_kind AS last_failure_kind,
                        coalesce(last.still_breaks, false) AS blocked,
                        {REVISION_STATE}
                 FROM revisions r
                 JOIN artifacts a ON a.id = r.artifact_id
                 JOIN environments e ON e.id = r.environment_id
                 LEFT JOIN LATERAL (
                     SELECT d.id, d.status::text AS status,
                            d.failure_kind::text AS failure_kind,
                            {STILL_BREAKS} AS still_breaks
                     FROM deployments d
                     WHERE d.environment_id = e.id AND d.revision_id = r.id
                       AND d.status <> 'cancelled'
                     ORDER BY d.queued_at DESC, d.id DESC
                     LIMIT 1
                 ) last ON true
                 WHERE r.environment_id = $1 AND r.workspace_id = $2
                   AND (r.id = e.active_revision_id
                        OR r.id IN (SELECT newest.id FROM revisions newest
                                     WHERE newest.environment_id = $1
                                     ORDER BY newest.version DESC LIMIT 50))
                 ORDER BY r.version DESC"
            ),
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
                current: revision.try_get("", "current")?,
                state: RevisionState::read(revision)?,
                variables_changed: revision.try_get("", "variables_changed")?,
                built_at: revision.try_get("", "built_at")?,
                message: revision.try_get("", "message")?,
                last: match revision.try_get::<Option<Uuid>>("", "last_id")? {
                    Some(deployment_id) => Some(LastRelease {
                        deployment_id,
                        status: revision.try_get("", "last_status")?,
                        failure_kind: revision.try_get("", "last_failure_kind")?,
                    }),
                    None => None,
                },
                blocked: revision.try_get("", "blocked")?,
            })
        })
        .collect::<loco_rs::Result<_>>()?;
    Ok(Ok(revisions))
}

/// A deployment that has just been queued or released.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Queued {
    pub deployment_id: Uuid,
    /// Deployments still in flight for the environment that this one cancelled.
    pub superseded: u64,
    /// For a rollback, the number of the revision being started. Not the one asked for
    /// when that one's code is run with newer variables.
    pub revision: Option<i32>,
    /// For a rollback, whether it was switched to at once, without a check first.
    pub at_once: bool,
}

/// What a new deploy cancels. A deployment already `releasing` is left to finish: it
/// is moments from serving, and the new one will replace it.
const IN_FLIGHT: &str = "status IN ('queued', 'detecting', 'building', 'publishing')";

/// What a rollback cancels: also a deployment built but not yet switched to, being
/// checked or not, which would otherwise be released over the rollback. One that has
/// been switched to has already moved the environment, and the rollback moves it back.
const UNRELEASED: &str = "(status IN ('queued', 'detecting', 'building', 'publishing')
      OR (status = 'releasing' AND switched_at IS NULL))";

/// Opens a workspace-scoped transaction for someone allowed to deploy, with the
/// environment's row locked so two deploys of it serialize.
async fn deployer(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<Result<(ScopedTx, sea_orm::QueryResult), Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::EnvironmentDeploy) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let environment = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT branch, root_directory, active_revision_id FROM environments
             WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL
             FOR UPDATE",
            [environment_id.into(), workspace_id.into()],
        ))
        .await?;
    Ok(environment.map(|row| (tx, row)).ok_or(Refused::NotFound))
}

/// Cancels the environment's deployments that match `which`. Call with its row locked
/// (see [`deployer`]): the release step takes the same lock before it releases one.
async fn cancel(tx: &ScopedTx, environment_id: Uuid, which: &'static str) -> loco_rs::Result<u64> {
    Ok(tx
        .conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!(
                "UPDATE deployments
                 SET status = 'cancelled', failure_reason = NULL,
                     started_at = coalesce(started_at, now()),
                     finished_at = coalesce(finished_at, now())
                 WHERE environment_id = $1 AND {which}"
            ),
            [environment_id.into()],
        ))
        .await?
        .rows_affected())
}

/// Queues a deployment of the environment's branch.
///
/// Anything still in flight for the environment is cancelled rather than queued
/// behind: deploying twice in a row means the second is the one wanted, and finishing
/// the first spends build minutes on something nobody will use.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn deploy(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    head: Option<Head>,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Queued, Refused>> {
    let (tx, environment) = match deployer(db, workspace_id, actor, environment_id).await? {
        Ok(found) => found,
        Err(refused) => return Ok(Err(refused)),
    };
    let branch: String = environment.try_get("", "branch")?;
    let root: String = environment.try_get("", "root_directory")?;
    let superseded = cancel(&tx, environment_id, IN_FLIGHT).await?;
    let deployment_id: Uuid = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO deployments
                 (workspace_id, environment_id, trigger, source_branch, root_directory,
                  source_commit, source_message)
             VALUES ($1, $2, 'manual', $3, $4, $5, $6)
             RETURNING id",
            [
                workspace_id.into(),
                environment_id.into(),
                branch.clone().into(),
                root.into(),
                head.as_ref()
                    .map_or_else(String::new, |head| head.sha.clone())
                    .into(),
                head.map_or_else(String::new, |head| head.message).into(),
            ],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("deployment insert returned no row"))?
        .try_get("", "id")?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::DeploymentQueued,
            subject_type: "Deployment",
            subject_id: Some(deployment_id),
            before: None,
            after: Some(json!({ "environmentId": environment_id, "branch": branch, "superseded": superseded })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(Queued {
        deployment_id,
        superseded,
        revision: None,
        at_once: false,
    }))
}

/// A revision that may be released again.
struct Release {
    id: Uuid,
    version: i32,
    artifact_id: Uuid,
    runtime_profile_id: Uuid,
    /// The page its check must answer. Its own, not the environment's: its code may
    /// not have a newer one, and then it could never be rolled back to.
    release_check_path: String,
    /// The variables it was released with, and the environment's newest.
    variables: Option<Uuid>,
    newest: Option<Uuid>,
    state: RevisionState,
    /// Whether it is the one being checked, even if pods of it are also serving.
    checking: bool,
}

/// Reads a revision of this environment. Call with the environment's row locked:
/// saving variables takes the same lock, so the newest cannot change underneath.
async fn release(
    tx: &ScopedTx,
    environment_id: Uuid,
    revision_id: Uuid,
) -> loco_rs::Result<Option<Release>> {
    let Some(row) = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!(
                "SELECT r.id, r.version, r.artifact_id, r.runtime_profile_id,
                        r.release_check_path, r.secret_bundle_id AS variables, {NEWEST_VARIABLES} AS newest,
                        EXISTS (SELECT 1 FROM deployments c
                                 WHERE c.id = e.checking_deployment_id
                                   AND c.revision_id = r.id
                                   AND c.status = 'releasing') AS checking,
                        {REVISION_STATE}
                 FROM revisions r
                 JOIN environments e ON e.id = r.environment_id
                 WHERE r.id = $1 AND r.environment_id = $2"
            ),
            [revision_id.into(), environment_id.into()],
        ))
        .await?
    else {
        return Ok(None);
    };
    Ok(Some(Release {
        id: row.try_get("", "id")?,
        version: row.try_get("", "version")?,
        artifact_id: row.try_get("", "artifact_id")?,
        runtime_profile_id: row.try_get("", "runtime_profile_id")?,
        release_check_path: row.try_get("", "release_check_path")?,
        variables: row.try_get("", "variables")?,
        newest: row.try_get("", "newest")?,
        state: RevisionState::read(&row)?,
        checking: row.try_get("", "checking")?,
    }))
}

/// Why a revision may not be released again, if it may not. One being checked may not
/// be, and the one the environment is set to may be only if it did not start.
fn not_again(current: Option<Uuid>, revision: &Release) -> Option<Refused> {
    if revision.checking {
        return Some(Refused::StillStarting);
    }
    if current != Some(revision.id) {
        return None;
    }
    match revision.state {
        RevisionState::NotStarted => None,
        RevisionState::Starting => Some(Refused::StillStarting),
        RevisionState::Serving | RevisionState::Idle => Some(Refused::AlreadyServing),
    }
}

/// The revision with this one's code and shape and the environment's newest variables.
///
/// An existing one if there is one, so that asking twice does not make two. Otherwise
/// the next number, which is safe to take while the environment is locked: the release
/// step takes the same lock before it numbers one.
async fn with_newest_variables(
    tx: &ScopedTx,
    workspace_id: Uuid,
    environment_id: Uuid,
    revision: &Release,
) -> loco_rs::Result<Uuid> {
    let existing = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT id FROM revisions
             WHERE environment_id = $1 AND artifact_id = $2 AND runtime_profile_id = $3
               AND secret_bundle_id IS NOT DISTINCT FROM $4
               AND release_check_path = $5
             ORDER BY version DESC
             LIMIT 1",
            [
                environment_id.into(),
                revision.artifact_id.into(),
                revision.runtime_profile_id.into(),
                revision.newest.into(),
                revision.release_check_path.clone().into(),
            ],
        ))
        .await?;
    if let Some(existing) = existing {
        return Ok(existing.try_get("", "id")?);
    }

    Ok(tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO revisions
                 (workspace_id, environment_id, artifact_id, runtime_profile_id,
                  secret_bundle_id, release_check_path, version)
             SELECT $1, $2, $3, $4, $5, $6, coalesce(max(version), 0) + 1
             FROM revisions WHERE environment_id = $2
             RETURNING id",
            [
                workspace_id.into(),
                environment_id.into(),
                revision.artifact_id.into(),
                revision.runtime_profile_id.into(),
                revision.newest.into(),
                revision.release_check_path.clone().into(),
            ],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("revision insert returned no row"))?
        .try_get("", "id")?)
}

/// Puts an earlier revision back into service, without a build.
///
/// A revision already names an image, variables and a shape, so going back to it is a
/// pointer move, or, with the current variables, a new revision of the same image and
/// shape (see [`Variables`]). That is why revisions are immutable and kept: a rollback in
/// an incident must not depend on a builder being available, or on the repository
/// still containing the commit. A `rollback` deployment records it beside the deploys,
/// and the release step confirms it as it confirms any other.
///
/// It is checked before the environment is switched to it (see `Environment`'s
/// `checking_deployment_id`), so one that does not start leaves the site as it was, and
/// may be tried again. If the environment is already set to it, that asks for its pods
/// to be replaced: Kubernetes waits longer and longer between attempts to start the old
/// ones. Whatever is serving keeps doing so.
///
/// Someone who confirmed it was shown what it would replace. If that has changed since,
/// nothing is done (see [`Replacing`]).
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn roll_back(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    rollback: Rollback,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Queued, Refused>> {
    let Rollback {
        revision_id,
        variables,
        replacing,
    } = rollback;
    let (tx, environment) = match deployer(db, workspace_id, actor, environment_id).await? {
        Ok(found) => found,
        Err(refused) => return Ok(Err(refused)),
    };
    // Scoped to this environment, so a revision of another one cannot be promoted
    // into it by someone who knows its id.
    let Some(asked) = release(&tx, environment_id, revision_id).await? else {
        return Ok(Err(Refused::NotFound));
    };
    let current: Option<Uuid> = environment.try_get("", "active_revision_id")?;
    if let Replacing::Shown(shown) = replacing
        && shown != current
    {
        return Ok(Err(Refused::MovedOn));
    }
    if let Some(refused) = not_again(current, &asked) {
        return Ok(Err(refused));
    }

    // Revisions never change, so its code with other variables is another revision.
    let revision = if variables == Variables::Current && asked.variables != asked.newest {
        let id = with_newest_variables(&tx, workspace_id, environment_id, &asked).await?;
        let Some(revision) = release(&tx, environment_id, id).await? else {
            return Err(loco_rs::Error::string("the revision to release is missing"));
        };
        if let Some(refused) = not_again(current, &revision) {
            return Ok(Err(refused));
        }
        revision
    } else {
        asked
    };
    // The environment may already be set to it, if it passed its check and then did not
    // start, or predates checks. Then there is nothing to switch to, only pods to
    // replace.
    let retry = current == Some(revision.id);
    // Otherwise it is checked first, and what is running stays until it passes. Unless
    // nothing is.
    let at_once = retry || current.is_none();
    let branch: String = environment.try_get("", "branch")?;
    let superseded = cancel(&tx, environment_id, UNRELEASED).await?;
    let deployment_id: Uuid = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            // The framework is the build's. The meter reads it to know that a revision
            // is a static site, which is free, and this may be a new revision's only
            // deployment.
            "INSERT INTO deployments
                 (workspace_id, environment_id, trigger, status, source_branch, artifact_id,
                  runtime_profile_id, revision_id, started_at, switched_at, framework)
             VALUES ($1, $2, 'rollback', 'releasing', $3, $4, $5, $6, now(),
                     CASE WHEN $7 THEN now() END,
                     coalesce((SELECT built.framework FROM deployments built
                                WHERE built.artifact_id = $4 AND built.framework <> 'unknown'
                                ORDER BY built.queued_at LIMIT 1),
                              'unknown'))
             RETURNING id",
            [
                workspace_id.into(),
                environment_id.into(),
                branch.into(),
                revision.artifact_id.into(),
                revision.runtime_profile_id.into(),
                revision.id.into(),
                at_once.into(),
            ],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("deployment insert returned no row"))?
        .try_get("", "id")?;
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            // Only the treasury lifts a suspension.
            "UPDATE environments
             SET active_revision_id = CASE WHEN $4 THEN $2 ELSE active_revision_id END,
                 checking_deployment_id = CASE WHEN $4 THEN NULL ELSE $5::uuid END,
                 status = CASE WHEN $4 AND status <> 'suspended' THEN 'deploying'
                               ELSE status END,
                 restart_requested_at = CASE WHEN $3 THEN now() ELSE restart_requested_at END
             WHERE id = $1",
            [
                environment_id.into(),
                revision.id.into(),
                retry.into(),
                at_once.into(),
                deployment_id.into(),
            ],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::EnvironmentRolledBack,
            subject_type: "Environment",
            subject_id: Some(environment_id),
            before: Some(json!({ "revisionId": current })),
            after: Some(json!({
                "revisionId": revision.id,
                "version": revision.version,
                "retry": retry,
                "askedForRevisionId": revision_id,
                "variables": match variables {
                    Variables::Current => "current",
                    Variables::Original => "original",
                },
            })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(Queued {
        deployment_id,
        superseded,
        revision: Some(revision.version),
        at_once,
    }))
}

/// Releases a build that was stopped because what is live did not work on the data it
/// changed. That is what the customer accepts, so it is not tried again, and this
/// records who accepted it. It applies to this release only.
///
/// It is still checked, on a new copy of the data, before the environment is switched
/// to it, and it gets the environment's newest variables, as a new deploy would.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn release_anyway(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    stopped: Uuid,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Queued, Refused>> {
    let environment_id = match detail(db, workspace_id, actor, stopped).await? {
        Ok(found) => found.row.environment_id,
        Err(refused) => return Ok(Err(refused)),
    };
    let (tx, _) = match deployer(db, workspace_id, actor, environment_id).await? {
        Ok(found) => found,
        Err(refused) => return Ok(Err(refused)),
    };
    // Asked again now the environment is locked: something may have just changed.
    let Some(row) = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!(
                "SELECT d.revision_id {ROW_FROM}
                 WHERE d.id = $1 AND d.environment_id = $2
                   AND {STILL_BREAKS} AND {NOTHING_SINCE}"
            ),
            [stopped.into(), environment_id.into()],
        ))
        .await?
    else {
        return Ok(Err(Refused::OutOfDate));
    };
    let Some(built) = release(&tx, environment_id, row.try_get("", "revision_id")?).await? else {
        return Ok(Err(Refused::NotFound));
    };
    let revision_id = if built.variables == built.newest {
        built.id
    } else {
        with_newest_variables(&tx, workspace_id, environment_id, &built).await?
    };

    let deployment_id: Uuid = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO deployments
                 (workspace_id, environment_id, trigger, status, source_branch,
                  source_commit, source_message, builder, framework, root_directory,
                  artifact_id, runtime_profile_id, revision_id, started_at,
                  released_anyway_by_user_id)
             SELECT d.workspace_id, d.environment_id, 'manual', 'releasing', d.source_branch,
                    d.source_commit, d.source_message, d.builder, d.framework,
                    d.root_directory, $2, $3, $4, now(), $5
             FROM deployments d WHERE d.id = $1
             RETURNING id",
            [
                stopped.into(),
                built.artifact_id.into(),
                built.runtime_profile_id.into(),
                revision_id.into(),
                actor.into(),
            ],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("deployment insert returned no row"))?
        .try_get("", "id")?;
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE environments SET checking_deployment_id = $2 WHERE id = $1",
            [environment_id.into(), deployment_id.into()],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::DeploymentQueued,
            subject_type: "Deployment",
            subject_id: Some(deployment_id),
            before: None,
            after: Some(json!({
                "environmentId": environment_id,
                "releasedAnyway": true,
                "stoppedDeploymentId": stopped,
            })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(Queued {
        deployment_id,
        superseded: 0,
        revision: None,
        at_once: false,
    }))
}

/// The commit a deploy is expected to build: the head of the branch, read from GitHub
/// before the deploy is queued so the build shows what it is building at once.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Head {
    /// 40 lowercase hex characters, as the `deployments_commit_shape` check requires.
    pub sha: String,
    /// The first line of the commit message.
    pub message: String,
}

impl Head {
    /// `None` for anything that is not a full commit hash.
    #[must_use]
    pub fn new(sha: String, message: String) -> Option<Self> {
        (sha.len() == 40
            && sha
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        .then_some(Self { sha, message })
    }
}

/// Where an environment's code comes from, for reading its branch's head commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Source {
    pub installation_id: String,
    pub repository_full_name: String,
    pub branch: String,
}

/// The environment's repository and branch, if it has one, for someone who may view it.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn source(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<Option<Source>> {
    let tx = match viewer(db, workspace_id, actor).await? {
        Ok(tx) => tx,
        Err(_) => return Ok(None),
    };
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT g.installation_id, g.repository_full_name, e.branch
             FROM environments e JOIN git_sources g ON g.project_id = e.project_id
             WHERE e.id = $1 AND e.workspace_id = $2 AND e.deleted_at IS NULL",
            [environment_id.into(), workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    row.map(|row| {
        Ok(Source {
            installation_id: row.try_get("", "installation_id")?,
            repository_full_name: row.try_get("", "repository_full_name")?,
            branch: row.try_get("", "branch")?,
        })
    })
    .transpose()
}
