//! The builder's view of the database.
//!
//! Claims work, reports progress, appends log lines, and records the artifact it
//! produced. It cannot write a revision — the grants in migration 0012 see to that —
//! so a build can never put an image into production by itself.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use ryokai_shared::BUILD_DEADLINE_SECONDS;
use std::time::Duration;
use tokio_postgres::{Client, NoTls};
use uuid::Uuid;

/// How many times a deployment may be picked up after its builder stopped partway.
///
/// Enough for several restarts during one build. Not unlimited, because the build may
/// be what stopped the builder, and would stop the next one too.
pub const MAX_TAKEOVERS: i32 = 3;

/// A deployment whose builder stopped partway.
#[derive(Debug, Clone)]
pub struct Abandoned {
    /// The repository's details are empty if it has since been disconnected. Finishing
    /// a build that has started does not need them.
    pub work: Work,
    pub status: String,
    /// The commit being built. Not reliable while `detecting`.
    pub commit: String,
    pub build_started: bool,
}

/// Where a deployment's log has got to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogPosition {
    pub next_sequence: i32,
    /// How many lines of the build's own output are stored.
    pub output_lines: u64,
}

/// A build that started and has no recorded end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenBuild {
    pub deployment_id: Uuid,
    /// Nobody wants the result, so its Job should be stopped rather than waited for.
    pub cancelled: bool,
}

#[derive(Debug)]
pub struct Store {
    client: Client,
}

/// Everything needed to build one deployment.
#[derive(Debug, Clone)]
pub struct Work {
    pub deployment_id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    pub workspace_slug: String,
    pub project_slug: String,
    pub branch: String,
    pub root_directory: String,
    pub repository_full_name: String,
    pub provider: String,
    /// The GitHub App installation that can read the repository.
    pub installation_id: String,
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let (client, connection) = tokio_postgres::connect(database_url, NoTls)
            .await
            .context("connecting to Postgres as the builder")?;

        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::warn!(%error, "database connection ended");
            }
        });

        // A machine that dies does not close its connection, and Postgres would hold
        // this session's locks until TCP gave up on it: two hours, by default. This
        // makes it about a minute.
        client
            .batch_execute(
                "SET tcp_keepalives_idle = 30;
                 SET tcp_keepalives_interval = 10;
                 SET tcp_keepalives_count = 3;",
            )
            .await
            .context("setting the connection's keepalives")?;

        Ok(Self { client })
    }

    pub fn is_usable(&self) -> bool {
        !self.client.is_closed()
    }

    /// Takes the oldest queued deployment in this region, or nothing.
    ///
    /// `FOR UPDATE SKIP LOCKED` is what makes several builders safe to run at once:
    /// each takes a different row rather than blocking on the same one, and a builder
    /// that dies holding a row releases it when its transaction ends.
    ///
    /// The claim also takes a session advisory lock, which says this builder is still
    /// working on it; see [`Self::take_abandoned`]. It is taken by the statement that
    /// changes the status, so no other builder ever sees the claim without its lock.
    ///
    /// One build at a time for each environment, so an older commit cannot finish
    /// after a newer one and replace it.
    pub async fn claim(&self, region: &str) -> Result<Option<Work>> {
        let rows = self
            .client
            .query(
                "WITH claimed AS (
                     SELECT d.id
                     FROM deployments d
                     JOIN environments e ON e.id = d.environment_id
                     WHERE d.status = 'queued'
                       AND e.region = $1
                       AND e.deleted_at IS NULL
                       AND NOT EXISTS (
                           SELECT 1 FROM deployments other
                           WHERE other.environment_id = d.environment_id
                             AND other.status IN ('detecting', 'building', 'publishing')
                       )
                     ORDER BY d.queued_at
                     FOR UPDATE OF d SKIP LOCKED
                     LIMIT 1
                 )
                 UPDATE deployments d
                 SET status = 'detecting',
                     started_at = coalesce(d.started_at, now()),
                     updated_at = now()
                 FROM claimed
                 WHERE d.id = claimed.id
                 RETURNING d.id, d.workspace_id, d.source_branch, d.root_directory,
                           pg_advisory_lock(hashtextextended(d.id::text, 0))",
                &[&region],
            )
            .await
            .context("claiming a deployment")?;

        let Some(row) = rows.first() else {
            return Ok(None);
        };

        let deployment_id: Uuid = row.get("id");
        let context = self
            .client
            .query_one(
                "SELECT p.id   AS project_id,
                        p.slug AS project_slug,
                        w.slug AS workspace_slug,
                        gs.repository_full_name,
                        gs.provider::text AS provider,
                        gs.installation_id
                 FROM deployments d
                 JOIN environments e ON e.id = d.environment_id
                 JOIN projects    p ON p.id = e.project_id
                 JOIN workspaces  w ON w.id = d.workspace_id
                 JOIN git_sources gs ON gs.project_id = p.id
                 WHERE d.id = $1",
                &[&deployment_id],
            )
            .await
            .context("loading the deployment's project and git source")?;

        Ok(Some(Work {
            deployment_id,
            workspace_id: row.get("workspace_id"),
            project_id: context.get("project_id"),
            workspace_slug: context.get("workspace_slug"),
            project_slug: context.get("project_slug"),
            branch: row.get("source_branch"),
            root_directory: row.get("root_directory"),
            repository_full_name: context.get("repository_full_name"),
            provider: context.get("provider"),
            installation_id: context.get("installation_id"),
        }))
    }

    /// Takes over deployments whose builder stopped before finishing them.
    ///
    /// Told by the lock its builder took in [`Self::claim`], not by age: a slow build
    /// is indistinguishable from an abandoned one by its row. Postgres releases the
    /// lock when the builder's connection ends, and the builder writes only over that
    /// connection, so one that has lost its lock cannot record anything more either.
    /// That needs a direct connection: a transaction-level pooler breaks it.
    ///
    /// Call only between builds. It first gives up every lock this builder holds, so a
    /// build that ended without being recorded is recovered by its own builder too.
    pub async fn take_abandoned(&self, region: &str) -> Result<Vec<Uuid>> {
        self.client
            .execute("SELECT pg_advisory_unlock_all()", &[])
            .await
            .context("releasing finished builds")?;

        let rows = self
            .client
            .query(
                // Materialised so a lock is only tried for these rows; the planner
                // could otherwise try it before the other conditions.
                "WITH unfinished AS MATERIALIZED (
                     SELECT d.id
                     FROM deployments d
                     JOIN environments e ON e.id = d.environment_id
                     WHERE d.status IN ('detecting', 'building', 'publishing')
                       AND e.region = $1
                 )
                 SELECT id FROM unfinished
                 WHERE pg_try_advisory_lock(hashtextextended(id::text, 0))",
                &[&region],
            )
            .await
            .context("looking for abandoned builds")?;

        Ok(rows.iter().map(|row| row.get("id")).collect())
    }

    /// Gives up a deployment from [`Self::take_abandoned`], so any builder can take it.
    pub async fn release(&self, deployment_id: Uuid) -> Result<()> {
        self.client
            .execute(
                "SELECT pg_advisory_unlock(hashtextextended($1::uuid::text, 0))",
                &[&deployment_id],
            )
            .await
            .context("releasing a deployment")?;
        Ok(())
    }

    /// What is needed to take over a deployment, or nothing if it is finished.
    pub async fn abandoned(&self, deployment_id: Uuid) -> Result<Option<Abandoned>> {
        let row = self
            .client
            .query_opt(
                "SELECT d.workspace_id, d.source_branch, d.root_directory, d.source_commit,
                        d.status::text AS status,
                        d.build_started_at IS NOT NULL AS build_started,
                        p.id   AS project_id,
                        p.slug AS project_slug,
                        w.slug AS workspace_slug,
                        coalesce(gs.repository_full_name, '') AS repository_full_name,
                        coalesce(gs.provider::text, '') AS provider,
                        coalesce(gs.installation_id, '') AS installation_id
                 FROM deployments d
                 JOIN environments e ON e.id = d.environment_id
                 JOIN projects    p ON p.id = e.project_id
                 JOIN workspaces  w ON w.id = d.workspace_id
                 LEFT JOIN git_sources gs ON gs.project_id = p.id
                 WHERE d.id = $1 AND d.status IN ('detecting', 'building', 'publishing')",
                &[&deployment_id],
            )
            .await
            .context("loading an abandoned build")?;

        Ok(row.map(|row| Abandoned {
            work: Work {
                deployment_id,
                workspace_id: row.get("workspace_id"),
                project_id: row.get("project_id"),
                workspace_slug: row.get("workspace_slug"),
                project_slug: row.get("project_slug"),
                branch: row.get("source_branch"),
                root_directory: row.get("root_directory"),
                repository_full_name: row.get("repository_full_name"),
                provider: row.get("provider"),
                installation_id: row.get("installation_id"),
            },
            status: row.get("status"),
            commit: row.get("source_commit"),
            build_started: row.get("build_started"),
        }))
    }

    /// Puts a deployment whose build never started back in the queue, in its old place.
    ///
    /// Cancelled instead if its environment already has one queued: that one will read
    /// the branch later than this would, and building both would charge for the same
    /// commit twice. Returns false if it cannot be queued again.
    pub async fn requeue(&self, deployment_id: Uuid) -> Result<bool> {
        let updated = self
            .client
            .execute(
                "WITH covered AS (
                     SELECT EXISTS (
                         SELECT 1 FROM deployments this
                         JOIN deployments other
                           ON other.environment_id = this.environment_id
                         WHERE this.id = $1 AND other.status = 'queued'
                     ) AS yes
                 )
                 UPDATE deployments d
                 SET status = (CASE WHEN covered.yes THEN 'cancelled' ELSE 'queued' END)
                              ::deployment_status,
                     finished_at = CASE WHEN covered.yes THEN now() END,
                     takeovers = d.takeovers + 1,
                     updated_at = now()
                 FROM covered
                 WHERE d.id = $1
                   AND d.status IN ('detecting', 'building')
                   AND d.build_started_at IS NULL
                   AND d.takeovers < $2",
                &[&deployment_id, &MAX_TAKEOVERS],
            )
            .await
            .context("queueing an interrupted build again")?;

        Ok(updated > 0)
    }

    /// Counts a takeover of a build that has started. Returns false if it has been
    /// taken over too often, or is finished.
    pub async fn take_over(&self, deployment_id: Uuid) -> Result<bool> {
        let updated = self
            .client
            .execute(
                "UPDATE deployments
                 SET takeovers = takeovers + 1, updated_at = now()
                 WHERE id = $1
                   AND status IN ('building', 'publishing')
                   AND takeovers < $2",
                &[&deployment_id, &MAX_TAKEOVERS],
            )
            .await
            .context("taking over a build")?;

        Ok(updated > 0)
    }

    /// Fails a deployment from [`Self::take_abandoned`], if it is still unfinished.
    ///
    /// Checked again because its builder may have finished it, or a customer cancelled
    /// it, between the two. Returns whether it was failed.
    pub async fn fail_abandoned(&self, deployment_id: Uuid) -> Result<bool> {
        let failed = self
            .client
            .execute(
                "UPDATE deployments
                 SET status = 'failed',
                     -- What it was doing: this reads the status it had.
                     failure_kind = status::text::deployment_failure_kind,
                     failure_reason = 'The build was interrupted before it finished. Deploy again to retry.',
                     finished_at = coalesce(finished_at, now()),
                     updated_at = now()
                 WHERE id = $1 AND status IN ('detecting', 'building', 'publishing')",
                &[&deployment_id],
            )
            .await
            .context("failing an abandoned build")?;

        Ok(failed > 0)
    }

    /// Turns verified webhook deliveries into queued deployments.
    ///
    /// Done here rather than in the webhook endpoint because matching a push to
    /// environments is a read across every workspace, and the application's role must
    /// never be able to do that. The endpoint's only job is to check the signature and
    /// write the event down.
    ///
    /// Returns how many deployments were queued.
    pub async fn process_git_events(&self) -> Result<usize> {
        let events = self
            .client
            .query(
                "SELECT id, event_name, repository_id, installation_id, full_name,
                        branch, commit_sha, commit_message,
                        pull_request_number, action, from_fork
                 FROM git_events
                 WHERE processed_at IS NULL
                 ORDER BY received_at
                 LIMIT 20",
                &[],
            )
            .await
            .context("loading unprocessed git events")?;

        let mut queued = 0usize;

        for event in events {
            let event_id: Uuid = event.get("id");
            let branch: String = event.get("branch");
            let repository_id: String = event.get("repository_id");
            let commit: String = event.get("commit_sha");
            let message: String = event.get("commit_message");
            let event_name: String = event.get("event_name");

            if event_name == "pull_request" {
                let outcome = self
                    .handle_pull_request(
                        &repository_id,
                        event.get("pull_request_number"),
                        event.get::<_, String>("action").as_str(),
                        event.get("from_fork"),
                        &branch,
                        &commit,
                        &message,
                    )
                    .await?;

                if outcome == "queued" {
                    queued += 1;
                }

                self.finish_event(event_id, outcome).await?;
                continue;
            }

            if event_name != "push" || branch.is_empty() {
                self.finish_event(event_id, "ignored").await?;
                continue;
            }

            // Matched on the provider's stable repository id, not the full name: a
            // repository that was renamed still has the same id, and matching on the
            // name would quietly stop deploying.
            let row = self
                .client
                .query_one(
                    "WITH matched AS (
                         SELECT e.id, e.workspace_id, e.branch, e.root_directory
                         FROM environments e
                         JOIN projects    p  ON p.id = e.project_id
                         JOIN git_sources gs ON gs.project_id = p.id
                         WHERE gs.repository_id = $1
                           AND e.branch = $4
                           AND e.deleted_at IS NULL
                           AND p.deleted_at IS NULL
                     ), created AS (
                         INSERT INTO deployments
                             (workspace_id, environment_id, trigger, source_branch,
                              source_commit, source_message, root_directory)
                         SELECT m.workspace_id, m.id, 'push', m.branch, $2, $3, m.root_directory
                         FROM matched m
                         -- A burst of pushes should not start a build per commit, and
                         -- one still queued will read the branch when it is claimed,
                         -- this commit included. One already claimed may have read it
                         -- before this commit, so it does not count.
                         WHERE NOT EXISTS (
                             SELECT 1 FROM deployments d
                             WHERE d.environment_id = m.id AND d.status = 'queued'
                         )
                         RETURNING id
                     )
                     SELECT (SELECT count(*) FROM matched) AS matched,
                            (SELECT count(*) FROM created) AS created",
                    &[&repository_id, &commit, &message, &branch],
                )
                .await
                .context("queueing deployments for a push")?;

            let created: i64 = row.get("created");
            queued += usize::try_from(created).unwrap_or(0);

            let outcome = queue_outcome(row.get("matched"), created);
            self.finish_event(event_id, outcome).await?;
        }

        Ok(queued)
    }

    /// Creates, redeploys or tears down a preview environment.
    ///
    /// All of it here rather than in the API for the reason pushes are here: matching
    /// a pull request to a project is a read across every workspace, and the
    /// application's role must never be able to do that.
    #[expect(
        clippy::too_many_arguments,
        reason = "one webhook event's fields; a struct for a single call site would \
                  be indirection without a reader"
    )]
    async fn handle_pull_request(
        &self,
        repository_id: &str,
        number: Option<i32>,
        action: &str,
        from_fork: bool,
        branch: &str,
        commit: &str,
        title: &str,
    ) -> Result<&'static str> {
        let Some(number) = number else {
            return Ok("ignored");
        };

        if action == "closed" {
            // Soft-deleted, which is what the controller watches for: the namespace
            // and everything in it goes on the next reconcile. Merged or abandoned
            // makes no difference — a merged branch's code is on the main branch now,
            // and an abandoned one's was never wanted.
            let removed = self
                .client
                .execute(
                    "UPDATE environments e
                        SET deleted_at = now(), updated_at = now()
                      FROM projects p
                      JOIN git_sources gs ON gs.project_id = p.id
                     WHERE p.id = e.project_id
                       AND gs.repository_id = $1
                       AND e.kind = 'preview'
                       AND e.source_pull_request = $2
                       AND e.deleted_at IS NULL",
                    &[&repository_id, &number],
                )
                .await
                .context("removing a preview environment")?;

            return Ok(if removed > 0 {
                "torn_down"
            } else {
                "no_environment"
            });
        }

        if from_fork {
            // Refused, and recorded as refused rather than ignored, because somebody
            // will ask why their contributor's pull request has no preview. Building
            // a fork's branch runs code written outside the workspace with the
            // workspace's own secrets attached.
            return Ok("fork_refused");
        }

        // Created from the project's production environment: same region, same root
        // directory, same runtime profile by way of the revision the deployment will
        // build. A preview that differed from production in some invisible way would
        // be a preview of something nobody is going to ship.
        //
        // `ON CONFLICT DO NOTHING` is avoided here for the usual reason — it reads
        // the arbiter index — and is unnecessary anyway: the unique index makes a
        // second insert fail, and the select's NOT EXISTS makes it not happen.
        let name = format!("pr-{number}");

        self.client
            .execute(
                "INSERT INTO environments
                     (project_id, workspace_id, name, kind, branch, root_directory,
                      region, source_pull_request, release_check_path)
                 SELECT e.project_id, e.workspace_id, $3, 'preview', $4,
                        e.root_directory, e.region, $2, e.release_check_path
                 FROM environments e
                 JOIN projects    p  ON p.id = e.project_id
                 JOIN git_sources gs ON gs.project_id = p.id
                 WHERE gs.repository_id = $1
                   AND e.kind = 'production'
                   AND e.deleted_at IS NULL
                   AND p.deleted_at IS NULL
                   AND NOT EXISTS (
                       SELECT 1 FROM environments existing
                       WHERE existing.project_id = e.project_id
                         AND existing.kind = 'preview'
                         AND existing.source_pull_request = $2
                         AND existing.deleted_at IS NULL
                   )",
                &[&repository_id, &number, &name, &branch],
            )
            .await
            .context("creating a preview environment")?;

        // Queued separately from the insert, because a `synchronize` on an existing
        // preview creates nothing and still has to deploy.
        let row = self
            .client
            .query_one(
                "WITH matched AS (
                     SELECT e.id, e.workspace_id, e.branch, e.root_directory
                     FROM environments e
                     JOIN projects    p  ON p.id = e.project_id
                     JOIN git_sources gs ON gs.project_id = p.id
                     WHERE gs.repository_id = $1
                       AND e.kind = 'preview'
                       AND e.source_pull_request = $2
                       AND e.deleted_at IS NULL
                 ), created AS (
                     INSERT INTO deployments
                         (workspace_id, environment_id, trigger, source_branch,
                          source_commit, source_message, root_directory)
                     SELECT m.workspace_id, m.id, 'push', m.branch, $3, $4, m.root_directory
                     FROM matched m
                     -- Only one still queued will build this commit, as for a push.
                     WHERE NOT EXISTS (
                         SELECT 1 FROM deployments d
                         WHERE d.environment_id = m.id AND d.status = 'queued'
                     )
                     RETURNING id
                 )
                 SELECT (SELECT count(*) FROM matched) AS matched,
                        (SELECT count(*) FROM created) AS created",
                &[&repository_id, &number, &commit, &title],
            )
            .await
            .context("queueing a preview deployment")?;

        Ok(queue_outcome(row.get("matched"), row.get("created")))
    }

    async fn finish_event(&self, event_id: Uuid, outcome: &str) -> Result<()> {
        self.client
            .execute(
                "UPDATE git_events SET processed_at = now(), outcome = $2 WHERE id = $1",
                &[&event_id, &outcome],
            )
            .await
            .context("marking a git event processed")?;
        Ok(())
    }

    /// How many deployments are waiting for a builder in this region.
    pub async fn queue_depth(&self, region: &str) -> Result<u64> {
        let row = self
            .client
            .query_one(
                "SELECT count(*)::bigint AS waiting
                 FROM deployments d
                 JOIN environments e ON e.id = d.environment_id
                 WHERE d.status = 'queued' AND e.region = $1 AND e.deleted_at IS NULL",
                &[&region],
            )
            .await
            .context("counting the build queue")?;

        let waiting: i64 = row.get("waiting");
        Ok(u64::try_from(waiting).unwrap_or(0))
    }

    /// Whether a claimed deployment is still the builder's to work on: not cancelled,
    /// and not failed by a builder that took it over.
    pub async fn is_unfinished(&self, deployment_id: Uuid) -> Result<bool> {
        let row = self
            .client
            .query_one(
                "SELECT EXISTS (
                     SELECT 1 FROM deployments
                     WHERE id = $1 AND status IN ('detecting', 'building', 'publishing')
                 ) AS unfinished",
                &[&deployment_id],
            )
            .await
            .context("checking whether the deployment was cancelled")?;

        Ok(row.get("unfinished"))
    }

    /// Returns once a claimed deployment is no longer unfinished.
    ///
    /// Checks at once, then every `interval`. A check that fails is tried again: not
    /// knowing is no reason to stop a customer's build.
    pub async fn until_cancelled(&self, deployment_id: Uuid, interval: Duration) {
        loop {
            match self.is_unfinished(deployment_id).await {
                Ok(true) => {}
                Ok(false) => return,
                Err(error) => {
                    tracing::warn!(deployment = %deployment_id, "{error:#}");
                }
            }
            tokio::time::sleep(interval).await;
        }
    }

    /// Moves an unfinished deployment on. Returns whether it was still unfinished.
    ///
    /// This and every other status the builder writes is conditional, in the statement
    /// that writes it: the web tier cancels a deployment by changing its status, for a
    /// newer deploy or a rollback, and a check made beforehand would leave a gap in
    /// which the cancellation could be overwritten and the old build released.
    pub async fn set_status(&self, deployment_id: Uuid, status: &str) -> Result<bool> {
        let updated = self
            .client
            .execute(
                "UPDATE deployments
                 SET status = $2::text::deployment_status, updated_at = now()
                 WHERE id = $1 AND status IN ('detecting', 'building', 'publishing')",
                &[&deployment_id, &status],
            )
            .await
            .context("updating deployment status")?;
        Ok(updated > 0)
    }

    /// Stamps the build Job's own window.
    ///
    /// Separate from `started_at` and `finished_at`, which cover the whole attempt
    /// including the release step's wait on a readiness probe. Build minutes are
    /// metered on this window, so a customer is not charged for the platform waiting.
    pub async fn mark_build_started(&self, deployment_id: Uuid) -> Result<()> {
        self.client
            .execute(
                "UPDATE deployments
                 SET build_started_at = coalesce(build_started_at, now()), updated_at = now()
                 WHERE id = $1",
                &[&deployment_id],
            )
            .await
            .context("recording when the build started")?;
        Ok(())
    }

    /// Closes the window, whether the build succeeded or not.
    ///
    /// A failed build consumed the same capacity as a successful one, so it is metered
    /// the same way. `ended_at` is when the Job ended, or `None` for now. The first
    /// close wins, so a late one cannot lengthen a window already recorded.
    ///
    /// Kept inside the Job's own limits: never before the start, which the cluster's
    /// clock (whole seconds, and not this one) can otherwise report, and never past
    /// the deadline, when the cluster had already stopped it.
    pub async fn close_build_window(
        &self,
        deployment_id: Uuid,
        ended_at: Option<DateTime<Utc>>,
    ) -> Result<()> {
        self.client
            .execute(
                "UPDATE deployments
                 SET build_finished_at = greatest(
                         build_started_at,
                         least(
                             coalesce($2::timestamptz, now()),
                             build_started_at + $3::bigint * interval '1 second'
                         )
                     ),
                     updated_at = now()
                 WHERE id = $1
                   AND build_started_at IS NOT NULL
                   AND build_finished_at IS NULL",
                &[&deployment_id, &ended_at, &BUILD_DEADLINE_SECONDS],
            )
            .await
            .context("recording when the build finished")?;
        Ok(())
    }

    /// Deployments in this region whose build started and has no recorded end.
    ///
    /// Whatever their status, and whether or not the environment still exists: a
    /// cancelled deployment's Job still ended at some point.
    pub async fn open_build_windows(&self, region: &str) -> Result<Vec<OpenBuild>> {
        let rows = self
            .client
            .query(
                "SELECT d.id, d.status = 'cancelled' AS cancelled
                 FROM deployments d
                 JOIN environments e ON e.id = d.environment_id
                 WHERE d.build_started_at IS NOT NULL
                   AND d.build_finished_at IS NULL
                   AND e.region = $1
                 ORDER BY d.build_started_at",
                &[&region],
            )
            .await
            .context("listing builds with no recorded end")?;

        Ok(rows
            .iter()
            .map(|row| OpenBuild {
                deployment_id: row.get("id"),
                cancelled: row.get("cancelled"),
            })
            .collect())
    }

    /// Ends a deployment with a reason written for the developer.
    ///
    /// The schema requires a failure to carry one, so an unexplained failure is a
    /// write error here rather than a support conversation later.
    ///
    /// Returns whether it was still unfinished; a cancelled one stays cancelled.
    pub async fn fail(&self, deployment_id: Uuid, reason: &str) -> Result<bool> {
        let updated = self
            .client
            .execute(
                "UPDATE deployments
                 SET status = 'failed',
                     -- What it was doing: this reads the status it had.
                     failure_kind = status::text::deployment_failure_kind,
                     failure_reason = $2,
                     finished_at = coalesce(finished_at, now()),
                     updated_at = now()
                 WHERE id = $1 AND status IN ('detecting', 'building', 'publishing')",
                &[&deployment_id, &reason],
            )
            .await
            .context("recording a build failure")?;
        Ok(updated > 0)
    }

    /// Records what the repository turned out to be, and starts `building`.
    ///
    /// Returns whether the deployment was still unfinished.
    pub async fn record_detection(
        &self,
        deployment_id: Uuid,
        framework: &str,
        builder: &str,
        commit: &str,
        subject: &str,
        job_name: &str,
    ) -> Result<bool> {
        let updated = self
            .client
            .execute(
                "UPDATE deployments
                 SET framework = $2::text::framework,
                     builder   = $3::text::builder,
                     source_commit  = $4,
                     source_message = $5,
                     job_name  = $6,
                     status    = 'building',
                     updated_at = now()
                 WHERE id = $1 AND status IN ('detecting', 'building', 'publishing')",
                &[
                    &deployment_id,
                    &framework,
                    &builder,
                    &commit,
                    &subject,
                    &job_name,
                ],
            )
            .await
            .context("recording detection")?;
        Ok(updated > 0)
    }

    pub async fn log_position(&self, deployment_id: Uuid) -> Result<LogPosition> {
        let row = self
            .client
            .query_one(
                "SELECT coalesce(max(sequence), -1) + 1 AS next_sequence,
                        count(*) FILTER (WHERE stream = 'stdout') AS output_lines
                 FROM deployment_log_lines WHERE deployment_id = $1",
                &[&deployment_id],
            )
            .await
            .context("finding the end of the log")?;

        let output_lines: i64 = row.get("output_lines");
        Ok(LogPosition {
            next_sequence: row.get("next_sequence"),
            output_lines: u64::try_from(output_lines).unwrap_or(0),
        })
    }

    pub async fn append_log(
        &self,
        workspace_id: Uuid,
        deployment_id: Uuid,
        sequence: i32,
        stream: &str,
        message: &str,
    ) -> Result<()> {
        self.client
            .execute(
                "INSERT INTO deployment_log_lines
                     (workspace_id, deployment_id, sequence, stream, message)
                 VALUES ($1, $2, $3, $4::text::log_stream, $5)
                 ON CONFLICT (deployment_id, sequence) DO NOTHING",
                &[&workspace_id, &deployment_id, &sequence, &stream, &message],
            )
            .await
            .context("appending a log line")?;
        Ok(())
    }

    /// Records the shape detection worked out.
    ///
    /// Written before the build rather than after, so a build that fails still leaves
    /// behind what was detected — which is most of what anyone wants to look at when
    /// asking why it failed.
    pub async fn record_runtime_profile(
        &self,
        work: &Work,
        deployment_id: Uuid,
        health_check_path: &str,
        process_type: &str,
        command: &str,
        size: &str,
    ) -> Result<Uuid> {
        let profile = self
            .client
            .query_one(
                "INSERT INTO runtime_profiles (workspace_id, health_check_path)
                 VALUES ($1, $2)
                 RETURNING id",
                &[&work.workspace_id, &health_check_path],
            )
            .await
            .context("recording the runtime profile")?;

        let profile_id: Uuid = profile.get("id");

        self.client
            .execute(
                "INSERT INTO process_specs
                     (workspace_id, runtime_profile_id, process_type, command, size,
                      replica_floor, replica_ceiling)
                 VALUES ($1, $2, $3::text::process_type, $4, $5::text::process_size, 1, 1)",
                &[
                    &work.workspace_id,
                    &profile_id,
                    &process_type,
                    &command,
                    &size,
                ],
            )
            .await
            .context("recording the process spec")?;

        self.client
            .execute(
                "UPDATE deployments SET runtime_profile_id = $2, updated_at = now()
                 WHERE id = $1",
                &[&deployment_id, &profile_id],
            )
            .await
            .context("attaching the runtime profile to the deployment")?;

        Ok(profile_id)
    }

    /// Records the image, and hands the deployment to whatever releases it.
    ///
    /// The builder stops here deliberately. It cannot create the revision that would
    /// make this image live, so the deployment is left in `releasing` for the step
    /// that can.
    ///
    /// Returns nothing if the deployment is no longer unfinished. The image exists
    /// either way, so its record is kept, but nothing will release it. This is the last
    /// moment a cancellation counts: one that is `releasing` is left to finish.
    pub async fn record_artifact(
        &self,
        work: &Work,
        image_ref: &str,
        digest: &str,
        commit: &str,
    ) -> Result<Option<Uuid>> {
        let row = self
            .client
            .query_one(
                "INSERT INTO artifacts
                     (workspace_id, project_id, image_ref, image_digest, source_commit)
                 VALUES ($1, $2, $3, $4, $5)
                 RETURNING id",
                &[
                    &work.workspace_id,
                    &work.project_id,
                    &image_ref,
                    &digest,
                    &commit,
                ],
            )
            .await
            .context("recording the artifact")?;

        let artifact_id: Uuid = row.get("id");

        let updated = self
            .client
            .execute(
                "UPDATE deployments
                 SET artifact_id = $2, status = 'releasing', updated_at = now()
                 WHERE id = $1 AND status IN ('detecting', 'building', 'publishing')",
                &[&work.deployment_id, &artifact_id],
            )
            .await
            .context("attaching the artifact to the deployment")?;

        Ok((updated > 0).then_some(artifact_id))
    }
}

/// What to record for a push: one covered by a deployment already queued is not one
/// that matched nothing.
const fn queue_outcome(matched: i64, created: i64) -> &'static str {
    if created > 0 {
        "queued"
    } else if matched > 0 {
        "already_queued"
    } else {
        "no_environment"
    }
}
