//! `lens`'s view of the database: notice live deployments, claim a picture to take,
//! record how it went. The `ryokai_lens` role can write `site_previews` and nothing
//! else (migration 0041).

use anyhow::{Context as _, Result};
use tokio_postgres::{Client, NoTls};
use uuid::Uuid;

/// A picture `lens` has claimed and must now take.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Claimed {
    pub id: Uuid,
    pub environment_id: Uuid,
    /// The environment's public hostname. Empty if it has none (yet).
    pub hostname: String,
}

pub struct Store {
    client: Client,
}

impl std::fmt::Debug for Store {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Store").finish_non_exhaustive()
    }
}

/// A picture still `capturing` after this long belonged to a worker that stopped
/// mid-way; it goes back in the queue.
pub const ABANDONED_AFTER_SECONDS: i64 = 120;

impl Store {
    /// # Errors
    ///
    /// Returns an error if the database cannot be reached.
    pub async fn connect(database_url: &str) -> Result<Self> {
        let (client, connection) = tokio_postgres::connect(database_url, NoTls)
            .await
            .context("connecting to Postgres as lens")?;
        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::warn!(%error, "database connection ended");
            }
        });
        Ok(Self { client })
    }

    #[must_use]
    pub fn is_usable(&self) -> bool {
        !self.client.is_closed()
    }

    /// Queues a picture for each production deployment that went live in the last day
    /// and has none. Returns how many were queued.
    ///
    /// Idempotent on the deployment, so two `lens` processes noticing the same release
    /// queue it once.
    ///
    /// # Errors
    ///
    /// Returns the database error.
    pub async fn notice_live(&self) -> Result<u64> {
        Ok(self
            .client
            .execute(
                "INSERT INTO site_previews (workspace_id, environment_id, deployment_id)
                 SELECT d.workspace_id, d.environment_id, d.id
                 FROM deployments d
                 JOIN environments e ON e.id = d.environment_id
                 WHERE d.status = 'live'
                   AND e.kind = 'production' AND e.deleted_at IS NULL AND e.hostname <> ''
                   AND d.finished_at > now() - interval '1 day'
                   AND NOT EXISTS (SELECT 1 FROM site_previews p WHERE p.deployment_id = d.id)
                 ON CONFLICT (deployment_id) WHERE deployment_id IS NOT NULL DO NOTHING",
                &[],
            )
            .await?)
    }

    /// Takes the oldest queued picture, or nothing. `FOR UPDATE SKIP LOCKED` lets
    /// several `lens` processes run without taking the same one.
    ///
    /// # Errors
    ///
    /// Returns the database error.
    pub async fn claim(&self) -> Result<Option<Claimed>> {
        let row = self
            .client
            .query_opt(
                "UPDATE site_previews p
                 SET status = 'capturing', started_at = now()
                 FROM environments e
                 WHERE p.id = (
                         SELECT id FROM site_previews
                         WHERE status = 'queued'
                         ORDER BY requested_at
                         FOR UPDATE SKIP LOCKED
                         LIMIT 1
                       )
                   AND e.id = p.environment_id
                 RETURNING p.id, p.environment_id, e.hostname",
                &[],
            )
            .await?;
        Ok(row.map(|row| Claimed {
            id: row.get("id"),
            environment_id: row.get("environment_id"),
            hostname: row.get("hostname"),
        }))
    }

    /// # Errors
    ///
    /// Returns the database error.
    pub async fn captured(
        &self,
        id: Uuid,
        object_key: &str,
        width: i32,
        height: i32,
    ) -> Result<()> {
        self.client
            .execute(
                "UPDATE site_previews
                 SET status = 'captured', object_key = $2, width = $3, height = $4,
                     captured_at = now(), failure_reason = NULL
                 WHERE id = $1",
                &[&id, &object_key, &width, &height],
            )
            .await?;
        Ok(())
    }

    /// # Errors
    ///
    /// Returns the database error.
    pub async fn failed(&self, id: Uuid, reason: &str) -> Result<()> {
        self.client
            .execute(
                "UPDATE site_previews SET status = 'failed', failure_reason = $2 WHERE id = $1",
                &[&id, &reason],
            )
            .await?;
        Ok(())
    }

    /// Puts pictures a stopped worker left `capturing` back in the queue.
    ///
    /// # Errors
    ///
    /// Returns the database error.
    pub async fn requeue_abandoned(&self) -> Result<u64> {
        Ok(self
            .client
            .execute(
                "UPDATE site_previews SET status = 'queued', started_at = NULL
                 WHERE status = 'capturing'
                   AND started_at < now() - make_interval(secs => $1::double precision)",
                &[&(ABANDONED_AFTER_SECONDS as f64)],
            )
            .await?)
    }
}

/// Where a picture lives in object storage. The shape is checked by the database
/// (`site_previews_object_key_shape`).
#[must_use]
pub fn object_key(environment_id: Uuid, preview_id: Uuid) -> String {
    format!("previews/{environment_id}/{preview_id}.webp")
}
