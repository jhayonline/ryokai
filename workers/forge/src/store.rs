//! The builder's view of the database.
//!
//! Claims work, reports progress, appends log lines, and records the artifact it
//! produced. It cannot write a revision — the grants in migration 0012 see to that —
//! so a build can never put an image into production by itself.

use anyhow::{Context, Result};
use tokio_postgres::{Client, NoTls};
use uuid::Uuid;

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
                 RETURNING d.id, d.workspace_id, d.source_branch, d.root_directory",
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
                        gs.provider::text AS provider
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
        }))
    }

    pub async fn set_status(&self, deployment_id: Uuid, status: &str) -> Result<()> {
        self.client
            .execute(
                "UPDATE deployments
                 SET status = $2::text::deployment_status, updated_at = now()
                 WHERE id = $1",
                &[&deployment_id, &status],
            )
            .await
            .context("updating deployment status")?;
        Ok(())
    }

    /// Ends a deployment with a reason written for the developer.
    ///
    /// The schema requires a failure to carry one, so an unexplained failure is a
    /// write error here rather than a support conversation later.
    pub async fn fail(&self, deployment_id: Uuid, reason: &str) -> Result<()> {
        self.client
            .execute(
                "UPDATE deployments
                 SET status = 'failed',
                     failure_reason = $2,
                     finished_at = coalesce(finished_at, now()),
                     updated_at = now()
                 WHERE id = $1",
                &[&deployment_id, &reason],
            )
            .await
            .context("recording a build failure")?;
        Ok(())
    }

    /// Records what the repository turned out to be.
    pub async fn record_detection(
        &self,
        deployment_id: Uuid,
        framework: &str,
        builder: &str,
        commit: &str,
        subject: &str,
        job_name: &str,
    ) -> Result<()> {
        self.client
            .execute(
                "UPDATE deployments
                 SET framework = $2::text::framework,
                     builder   = $3::text::builder,
                     source_commit  = $4,
                     source_message = $5,
                     job_name  = $6,
                     status    = 'building',
                     updated_at = now()
                 WHERE id = $1",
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
        Ok(())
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

    /// Records the image, and hands the deployment to whatever releases it.
    ///
    /// The builder stops here deliberately. It cannot create the revision that would
    /// make this image live, so the deployment is left in `releasing` for the step
    /// that can.
    pub async fn record_artifact(
        &self,
        work: &Work,
        image_ref: &str,
        digest: &str,
    ) -> Result<Uuid> {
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
                    &String::new(),
                ],
            )
            .await
            .context("recording the artifact")?;

        let artifact_id: Uuid = row.get("id");

        self.client
            .execute(
                "UPDATE deployments
                 SET artifact_id = $2, status = 'releasing', updated_at = now()
                 WHERE id = $1",
                &[&work.deployment_id, &artifact_id],
            )
            .await
            .context("attaching the artifact to the deployment")?;

        Ok(artifact_id)
    }
}
