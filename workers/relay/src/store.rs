//! The reads the log service makes. All of them, and nothing else.

use anyhow::{Context, Result};
use deadpool_postgres::{Config as PoolConfig, Pool, Runtime};
use tokio_postgres::NoTls;
use uuid::Uuid;

#[derive(Clone)]
pub struct Store {
    pool: Pool,
}

#[derive(Debug, Clone)]
pub struct LogLine {
    pub sequence: i32,
    pub stream: String,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct RunningPod {
    pub namespace: String,
    pub name: String,
}

impl Store {
    pub fn connect(database_url: &str) -> Result<Self> {
        let mut config = PoolConfig::new();
        config.url = Some(database_url.to_owned());

        // A pool rather than one connection: every open stream polls, and a single
        // connection would serialise them behind each other.
        let pool = config
            .create_pool(Some(Runtime::Tokio1), NoTls)
            .context("building the database pool")?;

        Ok(Self { pool })
    }

    pub async fn reachable(&self) -> bool {
        match self.pool.get().await {
            Ok(client) => client.simple_query("SELECT 1").await.is_ok(),
            Err(_) => false,
        }
    }

    /// Build log lines after a cursor.
    pub async fn build_log_after(
        &self,
        deployment_id: Uuid,
        after: i32,
        limit: i64,
    ) -> Result<Vec<LogLine>> {
        let client = self.pool.get().await.context("taking a connection")?;

        let rows = client
            .query(
                "SELECT sequence, stream::text AS stream, message
                 FROM deployment_log_lines
                 WHERE deployment_id = $1 AND sequence > $2
                 ORDER BY sequence
                 LIMIT $3",
                &[&deployment_id, &after, &limit],
            )
            .await
            .context("reading build log lines")?;

        Ok(rows
            .iter()
            .map(|row| LogLine {
                sequence: row.get("sequence"),
                stream: row.get("stream"),
                message: row.get("message"),
            })
            .collect())
    }

    /// Whether a deployment has stopped producing output.
    ///
    /// Used to close a stream rather than hold it open forever: a build that finished
    /// an hour ago has nothing more to say, and a browser tab left on it should not
    /// keep a socket and a database connection busy.
    pub async fn deployment_is_finished(&self, deployment_id: Uuid) -> Result<bool> {
        let client = self.pool.get().await.context("taking a connection")?;

        let row = client
            .query_opt(
                "SELECT status::text AS status FROM deployments WHERE id = $1",
                &[&deployment_id],
            )
            .await
            .context("reading the deployment status")?;

        Ok(match row {
            // A deployment that does not exist is finished as far as this is
            // concerned; holding the stream open would be worse than closing it.
            None => true,
            Some(row) => {
                let status: String = row.get("status");
                matches!(status.as_str(), "live" | "failed" | "cancelled")
            }
        })
    }

    /// The pods currently serving an environment's active revision.
    ///
    /// Scoped to the active revision: during a rollout the previous revision's pods
    /// are still running, and mixing their output into a tail makes a deploy look like
    /// it is logging twice.
    pub async fn running_pods(&self, environment_id: Uuid) -> Result<Vec<RunningPod>> {
        let client = self.pool.get().await.context("taking a connection")?;

        let rows = client
            .query(
                "SELECT r.namespace, r.pod_name
                 FROM replicas r
                 JOIN environments e ON e.id = r.environment_id
                 WHERE r.environment_id = $1
                   AND r.stopped_at IS NULL
                   AND r.revision_id = e.active_revision_id
                   -- A check's pod, which is about to go.
                   AND r.checking_deployment_id IS NULL
                 ORDER BY r.started_at",
                &[&environment_id],
            )
            .await
            .context("reading the environment's pods")?;

        Ok(rows
            .iter()
            .map(|row| RunningPod {
                namespace: row.get("namespace"),
                name: row.get("pod_name"),
            })
            .collect())
    }
}
