//! Everything the release step does, which is all writes to Postgres.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use ryokai_shared::CONNECTED_DATASTORE;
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
    /// Whether the environment was switched to it. Until then it is being checked.
    pub switched: bool,
    /// The deployment the environment is checking, if any.
    pub checking_deployment_id: Option<Uuid>,
    /// Whether its own check has a pod ready.
    pub passed: bool,
    /// The page its check has to answer, or empty.
    pub release_check_path: String,
    /// Where the check's own data has got to.
    pub data: CheckData,
    /// What is live, if it has to be tried on the data this changed before switching.
    pub previous: Previous,
}

/// Whether what is live still works on the data a release changed. A rollback brings
/// back its code but not its data, and it goes on serving while the new one starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Previous {
    NotNeeded,
    /// To be tried once the release itself has passed.
    Needed,
    Trying {
        revision_id: Uuid,
        version: i32,
        works: bool,
    },
}

/// Where a check's own data has got to. It cannot start without it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckData {
    /// There is nothing to wait for.
    Ready,
    /// The steward is still making it, or has yet to start.
    Waiting,
    /// It could not be made. Why, for the customer, and whether trying again could
    /// never help.
    Failed { reason: String, refused: bool },
}

/// What a deployment failed at, as the database names it. It decides what the customer
/// is told to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureKind {
    Copying,
    CopyRefused,
    Checking,
    Previous,
    Starting,
    Suspended,
    Superseded,
}

impl FailureKind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Copying => "copying",
            Self::CopyRefused => "copy_refused",
            Self::Checking => "checking",
            Self::Previous => "previous",
            Self::Starting => "starting",
            Self::Suspended => "suspended",
            Self::Superseded => "superseded",
        }
    }
}

impl From<CheckFailure> for FailureKind {
    fn from(failure: CheckFailure) -> Self {
        match failure {
            CheckFailure::DidNotStart => Self::Checking,
            CheckFailure::NeverRan { refused: true } => Self::CopyRefused,
            CheckFailure::NeverRan { refused: false } => Self::Copying,
            CheckFailure::Suspended => Self::Suspended,
            CheckFailure::BreaksPrevious(_) => Self::Previous,
        }
    }
}

/// Why a check failed, which decides what is said and done about it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckFailure {
    /// The release did not start, or did not answer its page.
    DidNotStart,
    /// Its data could not be made, so it was never started. Nor could any other be.
    /// `refused` if trying again could never help.
    NeverRan { refused: bool },
    /// The environment was suspended, so it could not be checked.
    Suspended,
    /// It passed, but what is live, this version, did not work on the data it changed.
    BreaksPrevious(i32),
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

/// A revision made from a finished build.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Promoted {
    pub revision_id: Uuid,
    pub version: i32,
    /// Whether it is being checked, rather than already switched to.
    pub checking: bool,
}

/// Where an environment went when a deploy did not start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Returned {
    /// Nowhere: there was nothing to go back to, so it is stopped.
    Stopped,
    /// To this revision, as it was.
    To(i32),
    /// Nowhere yet: revision `version`, the code of revision `code` with newer
    /// variables, is being checked first.
    CheckingNewestVariables { code: i32, version: i32 },
}

impl std::fmt::Display for Returned {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stopped => f.write_str(
                "There was no earlier revision to fall back to, so the environment is stopped.",
            ),
            Self::To(version) => write!(f, "Rolled back to revision {version}."),
            Self::CheckingNewestVariables { code, version } => write!(
                f,
                "Now checking revision {code}'s code with your current variables, as \
                 revision {version}, before switching to it."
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
    /// revision, and has it checked before the environment is switched to it.
    ///
    /// The first release is switched to at once: there is nothing running to protect.
    ///
    /// One transaction: an environment pointed at a revision that does not exist, or a
    /// revision nothing points at, are both states somebody would have to be talked
    /// through repairing.
    ///
    /// Returns nothing if the deployment is no longer waiting to be released: a
    /// rollback cancels it. The environment is locked first, then the deployment, as
    /// the web tier does. So either the rollback is seen here, or it waits for this
    /// release and then replaces it, and the two cannot deadlock.
    pub async fn promote(&mut self, work: &Promotable) -> Result<Option<Promoted>> {
        let transaction = self
            .client
            .transaction()
            .await
            .context("opening the release transaction")?;

        let environment = transaction
            .query_opt(
                "SELECT active_revision_id, release_check_path FROM environments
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

        let (Some(environment), Some(_)) = (environment, deployment) else {
            return Ok(None);
        };
        let first = environment
            .get::<_, Option<Uuid>>("active_revision_id")
            .is_none();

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
                      secret_bundle_id, version, release_check_path)
                 VALUES ($1, $2, $3, $4, $5, $6, $7)
                 RETURNING id",
                &[
                    &work.workspace_id,
                    &work.environment_id,
                    &work.artifact_id,
                    &work.runtime_profile_id,
                    &secret_bundle,
                    &version,
                    &environment.get::<_, String>("release_check_path"),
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

        if first {
            switch_to(
                &transaction,
                work.environment_id,
                work.deployment_id,
                revision_id,
            )
            .await?;
        } else {
            check_next(&transaction, work.environment_id, Some(work.deployment_id)).await?;
        }

        transaction
            .commit()
            .await
            .context("committing the release")?;

        Ok(Some(Promoted {
            revision_id,
            version,
            checking: !first,
        }))
    }

    /// Deployments with a revision that are being checked, or have been switched to and
    /// are waiting to serve.
    ///
    /// Each of the two gets its full time. A check is timed from whichever came last:
    /// the revision, the deployment, or its data being ready. A build's
    /// revision is made once it is ready to start. A rollback's was made long before,
    /// and timed from that it would be out of time before it began, and be taken back
    /// to a revision older still.
    pub async fn awaiting(&self, region: &str) -> Result<Vec<Awaiting>> {
        // The shared condition calls a datastore `d`, so the deployment is `p`.
        let sql = format!(
            "SELECT p.id, p.workspace_id, p.environment_id, p.revision_id,
                    r.version,
                    r.release_check_path,
                    p.trigger = 'rollback' AS is_rollback,
                    coalesce(p.switched_at,
                             greatest(r.created_at, p.started_at, made.ready_at,
                                      p.previous_tested_at))
                        AS promoted_at,
                    e.status::text AS environment_status,
                    e.active_revision_id,
                    p.switched_at IS NOT NULL AS switched,
                    e.checking_deployment_id,
                    -- Its own pod, not one that an earlier check of the same
                    -- revision left, nor one of that revision still serving.
                    EXISTS (
                        SELECT 1 FROM replicas c
                         WHERE c.checking_deployment_id = p.id
                           AND c.revision_id = p.revision_id
                           AND c.phase = 'ready'
                           AND c.stopped_at IS NULL
                    ) AS passed,
                    p.previous_revision_id,
                    previous.version AS previous_version,
                    EXISTS (
                        SELECT 1 FROM replicas c
                         WHERE c.checking_deployment_id = p.id
                           AND c.revision_id = p.previous_revision_id
                           AND c.phase = 'ready'
                           AND c.stopped_at IS NULL
                    ) AS previous_works,
                    -- Only if it ever worked; if somebody has not already accepted
                    -- that it will not; and if the check has data of its own to have
                    -- changed. Not for code this environment has been switched to
                    -- before. Going back to that must not depend on what it is being
                    -- left for. Being a rollback is not enough: any build can be
                    -- chosen for one, even one that was stopped by this.
                    (p.released_anyway_by_user_id IS NULL
                     AND EXISTS (
                         SELECT 1 FROM deployments worked
                          WHERE worked.environment_id = e.id
                            AND worked.revision_id = e.active_revision_id
                            AND worked.status = 'live')
                     AND NOT EXISTS (
                         SELECT 1 FROM deployments before
                         JOIN revisions code ON code.id = before.revision_id
                          WHERE before.environment_id = e.id
                            AND code.artifact_id = r.artifact_id
                            AND before.switched_at IS NOT NULL)
                     AND (EXISTS (
                             SELECT 1 FROM datastores d
                              WHERE d.environment_id = e.id AND d.engine = 'postgres'
                                AND {CONNECTED_DATASTORE})
                          OR EXISTS (
                             SELECT 1 FROM release_check_variables v
                              WHERE v.environment_id = e.id))
                    ) AS previous_needed,
                    made.failure_reason AS data_failure,
                    coalesce(made.refused, false) AS data_refused,
                    made.ready_at IS NULL AND EXISTS (
                        SELECT 1 FROM datastores d
                         WHERE d.environment_id = e.id AND {CONNECTED_DATASTORE}
                    ) AS data_waiting
             FROM deployments p
             JOIN environments e ON e.id = p.environment_id
             JOIN revisions    r ON r.id = p.revision_id
             LEFT JOIN revisions previous ON previous.id = p.previous_revision_id
             LEFT JOIN release_check_data made ON made.deployment_id = p.id
             WHERE p.status = 'releasing'
               AND p.revision_id IS NOT NULL
               AND e.region = $1
               AND e.deleted_at IS NULL
             ORDER BY promoted_at
             -- Enough that those waiting for their data, which can be a long time, do
             -- not keep everyone else's from being looked at.
             LIMIT 500"
        );
        let rows = self
            .client
            .query(sql.as_str(), &[&region])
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
                switched: row.get("switched"),
                checking_deployment_id: row.get("checking_deployment_id"),
                passed: row.get("passed"),
                release_check_path: row.get("release_check_path"),
                previous: if let Some(revision_id) = row.get("previous_revision_id") {
                    Previous::Trying {
                        revision_id,
                        version: row.get("previous_version"),
                        works: row.get("previous_works"),
                    }
                } else if row.get("previous_needed") {
                    Previous::Needed
                } else {
                    Previous::NotNeeded
                },
                data: if let Some(reason) = row.get("data_failure") {
                    CheckData::Failed {
                        reason,
                        refused: row.get("data_refused"),
                    }
                } else if row.get("data_waiting") {
                    CheckData::Waiting
                } else {
                    CheckData::Ready
                },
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

    /// What Kubernetes said about the pod trying what is live. Only that one's: its
    /// other pods are serving, and have nothing to do with this.
    pub async fn previous_failure_detail(
        &self,
        work: &Awaiting,
        previous: Uuid,
    ) -> Result<Option<String>> {
        let row = self
            .client
            .query_opt(
                "SELECT detail FROM replicas
                 WHERE checking_deployment_id = $1 AND revision_id = $2
                   AND detail IS NOT NULL
                 ORDER BY last_seen_at DESC
                 LIMIT 1",
                &[&work.deployment_id, &previous],
            )
            .await
            .context("reading why what is live did not work")?;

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
                   AND p.checking_deployment_id IS NULL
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
    pub async fn fail_in_place(
        &self,
        deployment_id: Uuid,
        kind: FailureKind,
        reason: &str,
    ) -> Result<()> {
        let reason = truncate(reason, 400);
        self.client
            .execute(
                "UPDATE deployments
                 SET status = 'failed', failure_reason = $2,
                     failure_kind = $3::text::deployment_failure_kind,
                     finished_at = coalesce(finished_at, now()), updated_at = now()
                 WHERE id = $1 AND status = 'releasing'",
                &[&deployment_id, &reason, &kind.as_str()],
            )
            .await
            .context("failing a deployment in place")?;
        Ok(())
    }

    /// Switches the environment to a release that passed its check.
    ///
    /// Returns false, having changed nothing, if it is no longer this one being
    /// checked, or the environment has been suspended: `work` was read earlier.
    pub async fn switch(&mut self, work: &Awaiting) -> Result<bool> {
        let transaction = self
            .client
            .transaction()
            .await
            .context("opening the switch transaction")?;

        let Some(environment) = lock_check(&transaction, work).await? else {
            return Ok(false);
        };
        if environment.suspended {
            return Ok(false);
        }

        // The line that makes it production. Everything up to here was preparation.
        switch_to(
            &transaction,
            work.environment_id,
            work.deployment_id,
            work.revision_id,
        )
        .await?;

        transaction
            .commit()
            .await
            .context("committing the switch")?;
        Ok(true)
    }

    /// Has what is live tried on the data a release changed, now that the release has
    /// passed. Returns false, having changed nothing, as [`Self::switch`] does.
    pub async fn try_previous(&mut self, work: &Awaiting) -> Result<bool> {
        let transaction = self
            .client
            .transaction()
            .await
            .context("opening the previous version transaction")?;

        let Some(environment) = lock_check(&transaction, work).await? else {
            return Ok(false);
        };
        let Some(previous) = environment.active_revision_id else {
            return Ok(false);
        };
        if environment.suspended || work.active_revision_id != Some(previous) {
            return Ok(false);
        }
        transaction
            .execute(
                "UPDATE deployments
                 SET previous_revision_id = $2, previous_tested_at = now(), updated_at = now()
                 WHERE id = $1",
                &[&work.deployment_id, &previous],
            )
            .await
            .context("having the previous version tried")?;

        transaction
            .commit()
            .await
            .context("committing the previous version's turn")?;
        Ok(true)
    }

    /// Fails a release that did not pass its check. The environment was never switched
    /// to it, so what was running still is.
    ///
    /// If that has variables the customer has replaced since, its code is then checked
    /// with the newest, so that they do not stay in use only because this deploy
    /// failed. Once: not if this was a rollback, which is also what such a return is,
    /// and not if those have already failed together. Nor while suspended, when nothing
    /// can be checked. Nor if this one could not be checked either: neither could that.
    ///
    /// Returns the reason recorded, or nothing, having changed nothing, if it is no
    /// longer this one being checked.
    pub async fn fail_check(
        &mut self,
        work: &Awaiting,
        failure: CheckFailure,
        advice: &str,
        cause: &str,
    ) -> Result<Option<String>> {
        let transaction = self
            .client
            .transaction()
            .await
            .context("opening the check transaction")?;

        let Some(environment) = lock_check(&transaction, work).await? else {
            return Ok(None);
        };

        let mut next = None;
        let mut then = String::new();
        if !matches!(failure, CheckFailure::NeverRan { .. })
            && !work.is_rollback
            && !environment.suspended
            && let Some(running) =
                last_in_use(&transaction, work, environment.active_revision_id).await?
            && running.variables_replaced
        {
            let (id, version) = with_newest_variables(&transaction, work, &running).await?;
            if !already_failed(&transaction, id).await? {
                next = Some(
                    record_return(&transaction, work, id, &environment.branch, &running).await?,
                );
                then = format!(
                    " Now checking revision {}'s code with your current variables, as revision {version}.",
                    running.version
                );
            }
        }
        check_next(&transaction, work.environment_id, next).await?;

        let still = environment
            .active_version
            .map_or_else(String::new, |version| {
                format!(" It is still set to revision {version}.")
            });
        // The cause last, because a long one is cut short.
        let what = match failure {
            CheckFailure::DidNotStart => "did not start".to_owned(),
            CheckFailure::NeverRan { .. } | CheckFailure::Suspended => {
                "could not be checked".to_owned()
            }
            CheckFailure::BreaksPrevious(live) => {
                format!("started, but revision {live} did not work on the data it changed")
            }
        };
        let reason = truncate(
            &format!(
                "Revision {} {what}, so the environment was not switched to it.{still}{then}{advice} Cause: {cause}",
                work.revision_version,
            ),
            400,
        );
        if matches!(failure, CheckFailure::BreaksPrevious(_)) {
            transaction
                .execute(
                    "UPDATE deployments SET breaks_previous = true WHERE id = $1",
                    &[&work.deployment_id],
                )
                .await
                .context("recording that a release breaks what is live")?;
        }
        fail(&transaction, work.deployment_id, failure.into(), &reason).await?;

        transaction
            .commit()
            .await
            .context("committing a failed check")?;
        Ok(Some(reason))
    }

    /// Takes the environment back from a deploy that passed its check, was switched to,
    /// and then did not start, and fails it.
    ///
    /// Back to what was last in use (see [`last_in_use`]), but never to variables the
    /// customer has replaced since: they can hold a password that no longer works, or a
    /// leaked key that still does. If they have been replaced, its code with the newest
    /// is checked like any release, and the environment stays where it is until that
    /// passes. The old pods keep serving meanwhile.
    ///
    /// One transaction, with the environment locked throughout. Saving variables takes
    /// the same lock, so the newest cannot change while this chooses. Returns nothing,
    /// having changed nothing, if the environment no longer points at this deployment's
    /// revision, or is already checking another: `work` was read earlier.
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

        let environment = lock(&transaction, work.environment_id).await?;
        if environment.active_revision_id != Some(work.revision_id)
            || environment.checking_deployment_id.is_some()
        {
            return Ok(None);
        }

        let returned = match last_in_use(&transaction, work, None).await? {
            Some(last) if last.variables_replaced => {
                let (id, version) = with_newest_variables(&transaction, work, &last).await?;
                let next =
                    record_return(&transaction, work, id, &environment.branch, &last).await?;
                check_next(&transaction, work.environment_id, Some(next)).await?;
                Returned::CheckingNewestVariables {
                    code: last.version,
                    version,
                }
            }
            last => {
                // Null when there is nothing to go back to — a first deploy that never
                // served. The controller stops the workload rather than leaving it to
                // crash-loop, and nothing is deleted.
                let target = last.as_ref().map(|last| last.id);
                transaction
                    .execute(
                        // The CASE is cast explicitly: its branches are text literals,
                        // and assigning text to an enum column is an error rather than
                        // an implicit conversion.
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
                last.map_or(Returned::Stopped, |last| Returned::To(last.version))
            }
        };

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
        fail(
            &transaction,
            work.deployment_id,
            FailureKind::Starting,
            &reason,
        )
        .await?;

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
///
/// Only what the environment was actually switched to. With `running`, only that one.
async fn last_in_use(
    transaction: &Transaction<'_>,
    work: &Awaiting,
    running: Option<Uuid>,
) -> Result<Option<LastInUse>> {
    let row = transaction
        .query_opt(
            "SELECT r.id, r.version,
                    newest.id IS NOT NULL
                    AND newest.id IS DISTINCT FROM r.secret_bundle_id
                    AND (d.trigger <> 'rollback'
                         OR newest.created_at > d.switched_at)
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
               AND d.switched_at IS NOT NULL
               AND ($3::uuid IS NULL OR d.revision_id = $3)
               AND (d.status = 'live' OR d.trigger = 'rollback' OR $3 IS NOT NULL)
             ORDER BY d.switched_at DESC
             LIMIT 1",
            &[&work.environment_id, &work.revision_id, &running],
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
                        r.runtime_profile_id, r.release_check_path,
                        (SELECT b.id FROM secret_bundles b
                          WHERE b.environment_id = r.environment_id
                          ORDER BY b.version DESC LIMIT 1) AS secret_bundle_id
                 FROM revisions r WHERE r.id = $1
             ), existing AS (
                 SELECT r.id, r.version
                 FROM revisions r
                 JOIN wanted w USING (environment_id, artifact_id, runtime_profile_id,
                                      secret_bundle_id, release_check_path)
                 WHERE r.id <> $2
                 ORDER BY r.version DESC LIMIT 1
             ), created AS (
                 INSERT INTO revisions
                     (workspace_id, environment_id, artifact_id, runtime_profile_id,
                      secret_bundle_id, release_check_path, version)
                 SELECT w.workspace_id, w.environment_id, w.artifact_id,
                        w.runtime_profile_id, w.secret_bundle_id, w.release_check_path,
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

/// Records the deployment that a return to earlier code is checked and watched by, and
/// returns its id. It is a rollback, so if it fails there is no other.
async fn record_return(
    transaction: &Transaction<'_>,
    work: &Awaiting,
    revision_id: Uuid,
    branch: &str,
    code: &LastInUse,
) -> Result<Uuid> {
    let message = format!(
        "Revision {}'s code with the current variables, after revision {} did not start",
        code.version, work.revision_version
    );
    let row = transaction
        .query_one(
            // The framework is the build's. The meter reads it to know that a revision
            // is a static site, which is free, and this may be its only deployment.
            "INSERT INTO deployments
                 (workspace_id, environment_id, trigger, status, source_branch,
                  source_message, automatic, framework, artifact_id,
                  runtime_profile_id, revision_id, started_at)
             SELECT r.workspace_id, r.environment_id, 'rollback', 'releasing', $2, $3, true,
                    coalesce((SELECT built.framework FROM deployments built
                               WHERE built.artifact_id = r.artifact_id
                                 AND built.framework <> 'unknown'
                               ORDER BY built.queued_at LIMIT 1),
                             'unknown'),
                    r.artifact_id, r.runtime_profile_id, r.id, now()
             FROM revisions r WHERE r.id = $1
             RETURNING id",
            &[&revision_id, &branch, &message],
        )
        .await
        .context("recording a return to earlier code")?;
    Ok(row.get("id"))
}

/// Whether the latest attempt to release a revision failed.
async fn already_failed(transaction: &Transaction<'_>, revision_id: Uuid) -> Result<bool> {
    let row = transaction
        .query_opt(
            "SELECT status = 'failed' AS failed FROM deployments
             WHERE revision_id = $1
             ORDER BY queued_at DESC, id DESC LIMIT 1",
            &[&revision_id],
        )
        .await
        .context("reading how a revision's last release went")?;
    Ok(row.is_some_and(|row| row.get("failed")))
}

/// An environment, read with its row locked.
struct Locked {
    active_revision_id: Option<Uuid>,
    active_version: Option<i32>,
    checking_deployment_id: Option<Uuid>,
    branch: String,
    suspended: bool,
}

async fn lock(transaction: &Transaction<'_>, environment_id: Uuid) -> Result<Locked> {
    let row = transaction
        .query_one(
            "SELECT e.active_revision_id, e.checking_deployment_id, e.branch,
                    e.status = 'suspended' AS suspended,
                    (SELECT r.version FROM revisions r WHERE r.id = e.active_revision_id)
                        AS active_version
             FROM environments e WHERE e.id = $1
             FOR UPDATE OF e",
            &[&environment_id],
        )
        .await
        .context("locking the environment")?;

    Ok(Locked {
        active_revision_id: row.get("active_revision_id"),
        active_version: row.get("active_version"),
        checking_deployment_id: row.get("checking_deployment_id"),
        branch: row.get("branch"),
        suspended: row.get("suspended"),
    })
}

/// Locks the environment, then the deployment, if it is still the one being checked.
async fn lock_check(transaction: &Transaction<'_>, work: &Awaiting) -> Result<Option<Locked>> {
    let environment = lock(transaction, work.environment_id).await?;

    // A statement of its own, after the lock, so it sees what was committed while this
    // waited.
    let releasing = transaction
        .query_opt(
            "SELECT 1 FROM deployments
             WHERE id = $1 AND status = 'releasing' AND switched_at IS NULL
             FOR UPDATE",
            &[&work.deployment_id],
        )
        .await
        .context("checking the deployment is still being checked")?
        .is_some();

    Ok(
        (releasing && environment.checking_deployment_id == Some(work.deployment_id))
            .then_some(environment),
    )
}

/// Has the environment check this deployment next, or nothing.
async fn check_next(
    transaction: &Transaction<'_>,
    environment_id: Uuid,
    deployment_id: Option<Uuid>,
) -> Result<()> {
    transaction
        .execute(
            "UPDATE environments
             SET checking_deployment_id = $2, updated_at = now()
             WHERE id = $1",
            &[&environment_id, &deployment_id],
        )
        .await
        .context("choosing what the environment checks")?;
    Ok(())
}

/// Switches a locked environment to a deployment's revision, and ends its check.
async fn switch_to(
    transaction: &Transaction<'_>,
    environment_id: Uuid,
    deployment_id: Uuid,
    revision_id: Uuid,
) -> Result<()> {
    transaction
        .execute(
            "UPDATE deployments SET switched_at = now(), updated_at = now() WHERE id = $1",
            &[&deployment_id],
        )
        .await
        .context("recording when the environment was switched")?;
    transaction
        .execute(
            "UPDATE environments
             SET active_revision_id = $2,
                 checking_deployment_id = NULL,
                 -- Only the treasury lifts a suspension.
                 status = CASE WHEN status = 'suspended' THEN status ELSE 'deploying' END,
                 updated_at = now()
             WHERE id = $1",
            &[&environment_id, &revision_id],
        )
        .await
        .context("pointing the environment at the revision")?;
    Ok(())
}

async fn fail(
    transaction: &Transaction<'_>,
    deployment_id: Uuid,
    kind: FailureKind,
    reason: &str,
) -> Result<()> {
    transaction
        .execute(
            "UPDATE deployments
             SET status = 'failed', failure_reason = $2,
                 failure_kind = $3::text::deployment_failure_kind,
                 finished_at = coalesce(finished_at, now()), updated_at = now()
             WHERE id = $1",
            &[&deployment_id, &reason, &kind.as_str()],
        )
        .await
        .context("failing the deployment")?;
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
