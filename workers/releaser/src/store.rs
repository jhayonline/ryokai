//! Everything the release step does, which is all writes to Postgres.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use tokio_postgres::{Client, NoTls, Transaction};
use uuid::Uuid;

#[derive(Debug)]
pub struct Store {
    client: Client,
}

/// A deployment whose image is built and which has nothing bound to it yet.
#[derive(Debug, Clone)]
pub struct Promotable {
    pub deployment_id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    pub artifact_id: Uuid,
    pub runtime_profile_id: Uuid,
}

/// A deployment whose revision is live-or-not-yet, and when it was promoted.
#[derive(Debug, Clone)]
pub struct Awaiting {
    pub deployment_id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    pub revision_id: Uuid,
    pub revision_version: i32,
    /// Whether the customer chose this revision, rather than a build producing it.
    pub is_rollback: bool,
    pub promoted_at: DateTime<Utc>,
    pub environment_status: String,
    pub active_revision_id: Option<Uuid>,
}

/// A revision's variables, beside those of the environment's other revisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Variables {
    /// Newer ones have been saved.
    Old,
    /// The newest, and another revision has different ones to go back to.
    Changed,
    /// The only ones any revision has had.
    NeverChanged,
}

/// Where an environment went when a deploy did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returned {
    /// Nowhere: there was nothing to go back to, so it is stopped.
    Stopped,
    /// To this revision, as it was.
    To(i32),
    /// To revision `version`: the code of revision `code`, with newer variables.
    WithNewestVariables { code: i32, version: i32 },
}

impl std::fmt::Display for Returned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stopped => f.write_str(
                "There was no earlier revision to fall back to, so the environment is stopped.",
            ),
            Self::To(version) => write!(f, "Rolled back to revision {version}."),
            Self::WithNewestVariables { code, version } => write!(
                f,
                "Rolling back to revision {code}'s code with your current variables, as \
                 revision {version}."
            ),
        }
    }
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let (client, connection) = tokio_postgres::connect(database_url, NoTls)
            .await
            .context("connecting to Postgres as the releaser")?;

        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::warn!(%error, "database connection ended");
            }
        });

        Ok(Self { client })
    }

    pub fn is_usable(&self) -> bool {
        !self.client.is_closed()
    }

    /// Deployments with an image and a shape, and no revision yet.
    pub async fn promotable(&self, region: &str) -> Result<Vec<Promotable>> {
        let rows = self
            .client
            .query(
                "SELECT d.id, d.workspace_id, d.environment_id,
                        d.artifact_id, d.runtime_profile_id
                 FROM deployments d
                 JOIN environments e ON e.id = d.environment_id
                 WHERE d.status = 'releasing'
                   AND d.revision_id IS NULL
                   AND d.artifact_id IS NOT NULL
                   AND d.runtime_profile_id IS NOT NULL
                   AND e.region = $1
                   AND e.deleted_at IS NULL
                 ORDER BY d.queued_at
                 LIMIT 20",
                &[&region],
            )
            .await
            .context("loading promotable deployments")?;

        Ok(rows
            .iter()
            .map(|row| Promotable {
                deployment_id: row.get("id"),
                workspace_id: row.get("workspace_id"),
                environment_id: row.get("environment_id"),
                artifact_id: row.get("artifact_id"),
                runtime_profile_id: row.get("runtime_profile_id"),
            })
            .collect())
    }

    /// Binds the artifact, the shape and the environment's current secrets into a
    /// revision, and points the environment at it.
    ///
    /// One transaction: an environment pointed at a revision that does not exist, or a
    /// revision nothing points at, are both states somebody would have to be talked
    /// through repairing.
    ///
    /// Returns nothing if the deployment is no longer waiting to be released: a
    /// rollback cancels it. The environment is locked first, then the deployment, as
    /// the web tier does. So either the rollback is seen here, or it waits for this
    /// release and then replaces it, and the two cannot deadlock.
    pub async fn promote(&mut self, work: &Promotable) -> Result<Option<(Uuid, i32)>> {
        let transaction = self
            .client
            .transaction()
            .await
            .context("opening the release transaction")?;

        let environment = transaction
            .query_opt(
                "SELECT 1 FROM environments
                 WHERE id = $1 AND deleted_at IS NULL
                 FOR UPDATE",
                &[&work.environment_id],
            )
            .await
            .context("locking the environment")?;

        // A statement of its own, after the lock, so it sees what was committed while
        // this waited.
        let deployment = transaction
            .query_opt(
                "SELECT 1 FROM deployments
                 WHERE id = $1 AND status = 'releasing' AND revision_id IS NULL
                 FOR UPDATE",
                &[&work.deployment_id],
            )
            .await
            .context("checking the deployment is still to be released")?;

        if environment.is_none() || deployment.is_none() {
            return Ok(None);
        }

        // Per environment, so a developer can say "revision 7" and mean something.
        let version: i32 = transaction
            .query_one(
                "SELECT coalesce(max(version), 0) + 1 AS next
                 FROM revisions WHERE environment_id = $1",
                &[&work.environment_id],
            )
            .await
            .context("working out the next revision number")?
            .get("next");

        // The current set, whatever it is now — not the set that existed when the
        // build started. A deploy is meant to pick up a secret changed while it ran.
        let secret_bundle: Option<Uuid> = transaction
            .query_opt(
                "SELECT id FROM secret_bundles
                 WHERE environment_id = $1
                 ORDER BY version DESC
                 LIMIT 1",
                &[&work.environment_id],
            )
            .await
            .context("finding the environment's secrets")?
            .map(|row| row.get("id"));

        let revision_id: Uuid = transaction
            .query_one(
                "INSERT INTO revisions
                     (workspace_id, environment_id, artifact_id, runtime_profile_id,
                      secret_bundle_id, version)
                 VALUES ($1, $2, $3, $4, $5, $6)
                 RETURNING id",
                &[
                    &work.workspace_id,
                    &work.environment_id,
                    &work.artifact_id,
                    &work.runtime_profile_id,
                    &secret_bundle,
                    &version,
                ],
            )
            .await
            .context("creating the revision")?
            .get("id");

        transaction
            .execute(
                "UPDATE deployments SET revision_id = $2, updated_at = now() WHERE id = $1",
                &[&work.deployment_id, &revision_id],
            )
            .await
            .context("attaching the revision to the deployment")?;

        // The line that makes it production. Everything up to here was preparation.
        transaction
            .execute(
                "UPDATE environments
                 SET active_revision_id = $2,
                     -- Only the treasury lifts a suspension.
                     status = CASE WHEN status = 'suspended' THEN status ELSE 'deploying' END,
                     updated_at = now()
                 WHERE id = $1",
                &[&work.environment_id, &revision_id],
            )
            .await
            .context("pointing the environment at the revision")?;

        transaction
            .commit()
            .await
            .context("committing the release")?;

        Ok(Some((revision_id, version)))
    }

    /// Deployments that have been promoted and are waiting to serve.
    ///
    /// Timed from whichever came last, the revision or the deployment. A build's
    /// revision is made once it is ready to start. A rollback's was made long before,
    /// and timed from that it would be out of time before it began, and be taken back
    /// to a revision older still.
    pub async fn awaiting(&self, region: &str) -> Result<Vec<Awaiting>> {
        let rows = self
            .client
            .query(
                "SELECT d.id, d.workspace_id, d.environment_id, d.revision_id,
                        r.version,
                        d.trigger = 'rollback' AS is_rollback,
                        greatest(r.created_at, d.started_at) AS promoted_at,
                        e.status::text AS environment_status,
                        e.active_revision_id
                 FROM deployments d
                 JOIN environments e ON e.id = d.environment_id
                 JOIN revisions    r ON r.id = d.revision_id
                 WHERE d.status = 'releasing'
                   AND d.revision_id IS NOT NULL
                   AND e.region = $1
                   AND e.deleted_at IS NULL
                 ORDER BY promoted_at
                 LIMIT 20",
                &[&region],
            )
            .await
            .context("loading deployments awaiting readiness")?;

        Ok(rows
            .iter()
            .map(|row| Awaiting {
                deployment_id: row.get("id"),
                workspace_id: row.get("workspace_id"),
                environment_id: row.get("environment_id"),
                revision_id: row.get("revision_id"),
                revision_version: row.get("version"),
                is_rollback: row.get("is_rollback"),
                promoted_at: row.get("promoted_at"),
                environment_status: row.get("environment_status"),
                active_revision_id: row.get("active_revision_id"),
            })
            .collect())
    }

    pub async fn mark_live(&self, deployment_id: Uuid) -> Result<()> {
        self.client
            .execute(
                "UPDATE deployments
                 SET status = 'live', finished_at = coalesce(finished_at, now()),
                     updated_at = now()
                 WHERE id = $1",
                &[&deployment_id],
            )
            .await
            .context("marking the deployment live")?;
        Ok(())
    }

    /// What Kubernetes said about the pods of a revision that would not serve.
    ///
    /// The single most useful thing to put in a failure message, and the reason the
    /// controller records it at all.
    pub async fn failure_detail(&self, revision_id: Uuid) -> Result<Option<String>> {
        let row = self
            .client
            .query_opt(
                "SELECT detail FROM replicas
                 WHERE revision_id = $1 AND detail IS NOT NULL
                 ORDER BY last_seen_at DESC
                 LIMIT 1",
                &[&revision_id],
            )
            .await
            .context("reading why the pods were not ready")?;

        Ok(row.and_then(|row| row.get("detail")))
    }

    /// The newest other revision with a web pod ready, if there is one: what visitors
    /// are getting while this one has not started.
    pub async fn still_serving(&self, work: &Awaiting) -> Result<Option<i32>> {
        let row = self
            .client
            .query_one(
                "SELECT max(r.version) AS version
                 FROM replicas p
                 JOIN revisions r ON r.id = p.revision_id
                 WHERE p.environment_id = $1
                   AND p.revision_id <> $2
                   AND p.process_type = 'web'
                   AND p.phase = 'ready'
                   AND p.stopped_at IS NULL",
                &[&work.environment_id, &work.revision_id],
            )
            .await
            .context("finding what is still serving")?;

        Ok(row.get("version"))
    }

    /// How a revision's variables compare with the environment's others.
    pub async fn variables(&self, work: &Awaiting) -> Result<Variables> {
        let row = self
            .client
            .query_one(
                "SELECT r.secret_bundle_id IS DISTINCT FROM (
                            SELECT b.id FROM secret_bundles b
                            WHERE b.environment_id = r.environment_id
                            ORDER BY b.version DESC LIMIT 1
                        ) AS old,
                        EXISTS (
                            SELECT 1 FROM revisions other
                            WHERE other.environment_id = r.environment_id
                              AND other.secret_bundle_id IS DISTINCT FROM r.secret_bundle_id
                        ) AS changed
                 FROM revisions r WHERE r.id = $1",
                &[&work.revision_id],
            )
            .await
            .context("comparing the revision's variables with the others")?;

        Ok(if row.get("old") {
            Variables::Old
        } else if row.get("changed") {
            Variables::Changed
        } else {
            Variables::NeverChanged
        })
    }

    /// Fails a deployment and leaves the environment alone, because where it points is
    /// somebody's decision: whatever replaced this deployment, or, for a rollback that
    /// did not start, the customer who chose it.
    pub async fn fail_in_place(&self, deployment_id: Uuid, reason: &str) -> Result<()> {
        let reason = truncate(reason, 400);
        self.client
            .execute(
                "UPDATE deployments
                 SET status = 'failed', failure_reason = $2,
                     finished_at = coalesce(finished_at, now()), updated_at = now()
                 WHERE id = $1 AND status = 'releasing'",
                &[&deployment_id, &reason],
            )
            .await
            .context("failing a deployment in place")?;
        Ok(())
    }

    /// Takes the environment back from a deploy that did not start, and fails it.
    ///
    /// Back to the code last in use (see [`last_in_use`]), but never to variables the
    /// customer has replaced since: they can hold a password that no longer works, or a
    /// leaked key that still does. If they have been replaced, it is the same code with
    /// the newest ones. That is a new revision, so it gets a deployment, for the next
    /// passes to watch. The deployment is a rollback: if it does not start either, it
    /// stays there, and the customer decides what to try.
    ///
    /// One transaction, with the environment locked throughout. Saving variables takes
    /// the same lock, so the newest cannot change while this chooses. Returns nothing,
    /// having changed nothing, if the environment no longer points at this deployment's
    /// revision: `work` was read earlier, and a customer may have moved it since.
    pub async fn take_back(
        &mut self,
        work: &Awaiting,
        cause: &str,
    ) -> Result<Option<(Returned, String)>> {
        let transaction = self
            .client
            .transaction()
            .await
            .context("opening the rollback transaction")?;

        let environment = transaction
            .query_one(
                "SELECT active_revision_id, branch FROM environments
                 WHERE id = $1 FOR UPDATE",
                &[&work.environment_id],
            )
            .await
            .context("locking the environment")?;
        if environment.get::<_, Option<Uuid>>("active_revision_id") != Some(work.revision_id) {
            return Ok(None);
        }

        let (target, returned) = match last_in_use(&transaction, work).await? {
            None => (None, Returned::Stopped),
            Some(last) if !last.variables_replaced => (Some(last.id), Returned::To(last.version)),
            Some(last) => {
                let (id, version) = with_newest_variables(&transaction, work, &last).await?;
                let message = format!(
                    "Revision {}'s code with the current variables, after revision {} did not start",
                    last.version, work.revision_version
                );
                record_return(&transaction, work, id, environment.get("branch"), &message).await?;
                let returned = Returned::WithNewestVariables {
                    code: last.version,
                    version,
                };
                (Some(id), returned)
            }
        };

        // Null when there is nothing to go back to — a first deploy that never
        // served. The controller stops the workload rather than leaving it to
        // crash-loop, and nothing is deleted.
        transaction
            .execute(
                // The CASE is cast explicitly: its branches are text literals, and
                // assigning text to an enum column is an error rather than an
                // implicit conversion.
                "UPDATE environments
                 SET active_revision_id = $2,
                     status = (CASE WHEN status = 'suspended' THEN 'suspended'
                                    WHEN $2::uuid IS NULL THEN 'failed'
                                    ELSE 'deploying' END)
                              ::environment_status,
                     updated_at = now()
                 WHERE id = $1",
                &[&work.environment_id, &target],
            )
            .await
            .context("returning the environment to an earlier revision")?;

        // Where it went before the cause. Kubernetes' pull errors repeat the whole
        // image reference three times and run past nine hundred characters, so the
        // end is what gets cut.
        let reason = truncate(
            &format!(
                "Revision {} did not start. {returned} Cause: {cause}",
                work.revision_version
            ),
            400,
        );

        transaction
            .execute(
                "UPDATE deployments
                 SET status = 'failed', failure_reason = $2,
                     finished_at = coalesce(finished_at, now()), updated_at = now()
                 WHERE id = $1",
                &[&work.deployment_id, &reason],
            )
            .await
            .context("failing the deployment")?;

        transaction
            .commit()
            .await
            .context("committing the rollback")?;

        Ok(Some((returned, reason)))
    }

    /// Appends to the deployment's log, continuing its sequence.
    ///
    /// Read-then-write rather than a counter held in this process: the builder wrote
    /// the earlier lines, this is a different process, and two writers each keeping
    /// their own count would collide on the unique sequence.
    pub async fn log(
        &self,
        work_workspace: Uuid,
        deployment_id: Uuid,
        message: &str,
    ) -> Result<()> {
        self.client
            .execute(
                "INSERT INTO deployment_log_lines
                     (workspace_id, deployment_id, sequence, stream, message)
                 SELECT $1, $2,
                        coalesce(max(sequence), -1) + 1,
                        'platform', $3
                 FROM deployment_log_lines WHERE deployment_id = $2",
                &[&work_workspace, &deployment_id, &message],
            )
            .await
            .context("appending a release log line")?;
        Ok(())
    }
}

/// The revision an environment goes back to when a deploy does not start.
struct LastInUse {
    id: Uuid,
    version: i32,
    /// Whether the customer has replaced its variables since.
    variables_replaced: bool,
}

/// The latest revision, by when each took its place, that either went live or was
/// chosen in a rollback.
///
/// Not the next number down, which may never have served, or may be the one the
/// customer rolled back to get away from. A rollback counts even if it has not started,
/// for the same reason: what came before it is what the customer left.
///
/// A rollback's variables may be old because the customer asked for them over newer
/// ones. So they count as replaced only by any saved after it; a build's, which were
/// the newest when it was released, by any at all.
async fn last_in_use(transaction: &Transaction<'_>, work: &Awaiting) -> Result<Option<LastInUse>> {
    let row = transaction
        .query_opt(
            "SELECT r.id, r.version,
                    newest.id IS NOT NULL
                    AND newest.id IS DISTINCT FROM r.secret_bundle_id
                    AND (d.trigger <> 'rollback'
                         OR newest.created_at > greatest(r.created_at, d.started_at))
                        AS variables_replaced
             FROM deployments d
             JOIN revisions r ON r.id = d.revision_id
             LEFT JOIN LATERAL (
                 SELECT b.id, b.created_at FROM secret_bundles b
                 WHERE b.environment_id = d.environment_id
                 ORDER BY b.version DESC LIMIT 1
             ) AS newest ON true
             WHERE d.environment_id = $1
               AND d.revision_id <> $2
               AND (d.status = 'live' OR d.trigger = 'rollback')
             ORDER BY greatest(r.created_at, d.started_at) DESC
             LIMIT 1",
            &[&work.environment_id, &work.revision_id],
        )
        .await
        .context("finding the revision to return to")?;

    Ok(row.map(|row| LastInUse {
        id: row.get("id"),
        version: row.get("version"),
        variables_replaced: row.get("variables_replaced"),
    }))
}

/// The revision with this one's code and shape and the environment's newest variables:
/// an existing one if there is one, or else a new one. Returns its id and number. The
/// environment must be locked, which is what makes the next number safe to take.
async fn with_newest_variables(
    transaction: &Transaction<'_>,
    work: &Awaiting,
    last: &LastInUse,
) -> Result<(Uuid, i32)> {
    let row = transaction
        .query_one(
            "WITH wanted AS (
                 SELECT r.workspace_id, r.environment_id, r.artifact_id,
                        r.runtime_profile_id,
                        (SELECT b.id FROM secret_bundles b
                          WHERE b.environment_id = r.environment_id
                          ORDER BY b.version DESC LIMIT 1) AS secret_bundle_id
                 FROM revisions r WHERE r.id = $1
             ), existing AS (
                 SELECT r.id, r.version
                 FROM revisions r
                 JOIN wanted w USING (environment_id, artifact_id, runtime_profile_id,
                                      secret_bundle_id)
                 WHERE r.id <> $2
                 ORDER BY r.version DESC LIMIT 1
             ), created AS (
                 INSERT INTO revisions
                     (workspace_id, environment_id, artifact_id, runtime_profile_id,
                      secret_bundle_id, version)
                 SELECT w.workspace_id, w.environment_id, w.artifact_id,
                        w.runtime_profile_id, w.secret_bundle_id,
                        (SELECT max(r.version) + 1 FROM revisions r
                          WHERE r.environment_id = w.environment_id)
                 FROM wanted w
                 WHERE NOT EXISTS (SELECT 1 FROM existing)
                 RETURNING id, version
             )
             SELECT id, version FROM existing
             UNION ALL
             SELECT id, version FROM created",
            &[&last.id, &work.revision_id],
        )
        .await
        .context("finding or creating the revision with the newest variables")?;

    Ok((row.get("id"), row.get("version")))
}

/// Records the deployment that a return to `revision_id` is watched by.
async fn record_return(
    transaction: &Transaction<'_>,
    work: &Awaiting,
    revision_id: Uuid,
    branch: &str,
    message: &str,
) -> Result<()> {
    transaction
        .execute(
            // The framework is the build's. The meter reads it to know that a revision
            // is a static site, which is free, and this may be its only deployment.
            "INSERT INTO deployments
                 (workspace_id, environment_id, trigger, status, source_branch,
                  source_message, framework, artifact_id, runtime_profile_id,
                  revision_id, started_at)
             SELECT r.workspace_id, r.environment_id, 'rollback', 'releasing', $2, $3,
                    coalesce((SELECT built.framework FROM deployments built
                               WHERE built.artifact_id = r.artifact_id
                                 AND built.framework <> 'unknown'
                               ORDER BY built.queued_at LIMIT 1),
                             'unknown'),
                    r.artifact_id, r.runtime_profile_id, r.id, now()
             FROM revisions r WHERE r.id = $1",
            &[&revision_id, &branch, &message],
        )
        .await
        .with_context(|| {
            format!(
                "recording the return from revision {}",
                work.revision_version
            )
        })?;
    Ok(())
}

/// Keeps a message to a readable length, saying so rather than cutting silently.
fn truncate(message: &str, limit: usize) -> String {
    if message.chars().count() <= limit {
        return message.to_owned();
    }

    let kept: String = message.chars().take(limit).collect();
    format!("{kept}…")
}
