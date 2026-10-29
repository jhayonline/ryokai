//! What the warden reads and writes.
//!
//! A sleep is observed, not caused: KEDA takes the Deployment to zero and the
//! controller records the pods going away. This notices that it happened, opens a
//! window, and closes it when a replica comes back — measuring the gap between the
//! wake starting and the pod answering.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use tokio_postgres::{Client, NoTls};
use uuid::Uuid;

use crate::eligibility::{self, Blocker, Process};

pub struct Store {
    client: Client,
}

/// An environment the warden is watching, and what its web process is allowed to do.
#[derive(Debug, Clone)]
pub struct Watched {
    pub environment_id: Uuid,
    pub workspace_id: Uuid,
    pub blocker: Blocker,
    pub idle_threshold_seconds: i32,
    /// Replicas currently running for the active revision.
    pub live_replicas: i64,
    /// How many of those have passed a readiness probe.
    ///
    /// The wake is not over when a pod exists; it is over when the pod can answer.
    /// Closing on the first sighting measured a cold start of zero for something a
    /// visitor waited seven seconds for.
    pub ready_replicas: i64,
    /// The open sleep, if there is one.
    pub open_window: Option<Uuid>,
    /// When the most recent replica started, for measuring a wake.
    pub newest_replica_started: Option<DateTime<Utc>>,
    pub newest_replica_ready: Option<DateTime<Utc>>,
    /// Whether a deployment is in flight, which makes a wake a deploy rather than a
    /// request.
    pub deploying: bool,
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let (client, connection) = tokio_postgres::connect(database_url, NoTls)
            .await
            .context("connecting to Postgres")?;

        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::error!(%error, "database connection closed");
            }
        });

        Ok(Self { client })
    }

    /// Every environment with a revision serving, and what its web process may do.
    ///
    /// One query rather than a walk, because the decision below needs the process
    /// spec, the live replica count and any open sleep together — fetching them
    /// separately would let them disagree about the same instant.
    pub async fn watched(&self, region: &str) -> Result<Vec<Watched>> {
        let rows = self
            .client
            .query(
                "SELECT e.id                AS environment_id,
                        e.workspace_id,
                        rp.sleep_eligible,
                        rp.idle_threshold_seconds,
                        ps.process_type::text AS process_type,
                        ps.replica_floor,
                        (SELECT count(*) FROM replicas r
                          WHERE r.environment_id = e.id
                            AND r.revision_id = e.active_revision_id
                            AND r.stopped_at IS NULL) AS live_replicas,
                        (SELECT count(*) FROM replicas r
                          WHERE r.environment_id = e.id
                            AND r.revision_id = e.active_revision_id
                            AND r.stopped_at IS NULL
                            AND r.ready_at IS NOT NULL) AS ready_replicas,
                        (SELECT w.id FROM sleep_windows w
                          WHERE w.environment_id = e.id AND w.woke_at IS NULL
                          LIMIT 1) AS open_window,
                        (SELECT max(r.started_at) FROM replicas r
                          WHERE r.environment_id = e.id
                            AND r.revision_id = e.active_revision_id
                            AND r.stopped_at IS NULL) AS newest_started,
                        (SELECT max(r.ready_at) FROM replicas r
                          WHERE r.environment_id = e.id
                            AND r.revision_id = e.active_revision_id
                            AND r.stopped_at IS NULL) AS newest_ready,
                        EXISTS (SELECT 1 FROM deployments d
                                 WHERE d.environment_id = e.id
                                   AND d.status IN ('queued','detecting','building','publishing','releasing')
                               ) AS deploying
                 FROM environments e
                 JOIN revisions rev ON rev.id = e.active_revision_id
                 JOIN runtime_profiles rp ON rp.id = rev.runtime_profile_id
                 JOIN process_specs ps ON ps.runtime_profile_id = rp.id
                                      AND ps.process_type = 'web'
                 WHERE e.region = $1
                   AND e.deleted_at IS NULL
                   AND e.status NOT IN ('suspended', 'archived')",
                &[&region],
            )
            .await
            .context("listing watched environments")?;

        Ok(rows
            .iter()
            .map(|row| {
                let process = Process {
                    process_type: row.get("process_type"),
                    replica_floor: row.get("replica_floor"),
                    // Reserved capacity is not modelled as its own column yet; a
                    // floor above zero on a sleep-eligible profile is the only way to
                    // buy warmth today, so the rule reports it as the floor it is.
                    reserved: false,
                };

                Watched {
                    environment_id: row.get("environment_id"),
                    workspace_id: row.get("workspace_id"),
                    blocker: eligibility::blocker(row.get("sleep_eligible"), process),
                    idle_threshold_seconds: eligibility::idle_threshold(
                        row.get("idle_threshold_seconds"),
                    ),
                    live_replicas: row.get("live_replicas"),
                    ready_replicas: row.get("ready_replicas"),
                    open_window: row.get("open_window"),
                    newest_replica_started: row.get("newest_started"),
                    newest_replica_ready: row.get("newest_ready"),
                    deploying: row.get("deploying"),
                }
            })
            .collect())
    }

    /// Opens a sleep window and marks the environment asleep.
    ///
    /// One transaction, because an environment shown as sleeping with no open window
    /// is a wake nobody can measure, and a window with no sleeping environment is a
    /// record of something that did not happen.
    ///
    /// Safe to call on every pass while it stays asleep. The insert is conditional
    /// and the status is asserted each time: the warden owns the sleeping state, and
    /// owning it means keeping it true rather than setting it once and hoping.
    pub async fn record_sleep(&mut self, watched: &Watched) -> Result<()> {
        let tx = self
            .client
            .transaction()
            .await
            .context("opening a sleep transaction")?;

        tx.execute(
            "INSERT INTO sleep_windows (workspace_id, environment_id, slept_at)
             VALUES ($1, $2, now())
             ON CONFLICT DO NOTHING",
            &[&watched.workspace_id, &watched.environment_id],
        )
        .await
        .context("opening a sleep window")?;

        tx.execute(
            "UPDATE environments SET status = 'sleeping', updated_at = now()
             WHERE id = $1 AND status <> 'sleeping'",
            &[&watched.environment_id],
        )
        .await
        .context("marking an environment asleep")?;

        tx.commit().await.context("committing a sleep")?;
        Ok(())
    }

    /// Closes the window, with the measured latency when there is one.
    ///
    /// Latency is the gap between the replica starting and it answering its probe —
    /// the part a visitor waited through. It stays null until the pod is ready,
    /// because a wake that has not finished is not a fast one, and writing a zero
    /// would flatter every published number.
    pub async fn record_wake(
        &mut self,
        watched: &Watched,
        window: Uuid,
        trigger: &str,
    ) -> Result<Option<i64>> {
        let latency_ms = match (watched.newest_replica_started, watched.newest_replica_ready) {
            (Some(started), Some(ready)) => {
                let millis = (ready - started).num_milliseconds();
                i32::try_from(millis.max(0)).ok()
            }
            _ => None,
        };

        let tx = self
            .client
            .transaction()
            .await
            .context("opening a wake transaction")?;

        tx.execute(
            "UPDATE sleep_windows
             SET woke_at = coalesce($3::timestamptz, now()),
                 wake_trigger = $2::text::wake_trigger,
                 wake_latency_ms = $4
             WHERE id = $1 AND woke_at IS NULL",
            &[
                &window,
                &trigger,
                &watched.newest_replica_ready,
                &latency_ms,
            ],
        )
        .await
        .context("closing a sleep window")?;

        // Back to running rather than to whatever it was: what is actually serving is
        // the controller's to observe, and this is only claiming it is awake.
        tx.execute(
            "UPDATE environments SET status = 'running', updated_at = now()
             WHERE id = $1 AND status = 'sleeping'",
            &[&watched.environment_id],
        )
        .await
        .context("marking an environment awake")?;

        tx.commit().await.context("committing a wake")?;

        Ok(latency_ms.map(i64::from))
    }

    /// Records the warden's verdict so the dashboard can explain itself.
    ///
    /// Written every pass rather than once: a customer who raises a replica floor or
    /// buys always-warm should see the reason change without redeploying.
    pub async fn record_blocker(&self, watched: &Watched) -> Result<()> {
        self.client
            .execute(
                "UPDATE environments
                 SET sleep_blocker = $2::text::sleep_blocker, updated_at = now()
                 WHERE id = $1 AND sleep_blocker::text <> $2",
                &[&watched.environment_id, &watched.blocker.as_str()],
            )
            .await
            .context("recording why an environment may or may not sleep")?;
        Ok(())
    }

    /// The measured cold starts, for the number this feature is judged on.
    pub async fn wake_latencies(&self, days: i32) -> Result<Vec<i64>> {
        let rows = self
            .client
            .query(
                "SELECT wake_latency_ms FROM sleep_windows
                 WHERE wake_latency_ms IS NOT NULL
                   AND wake_trigger = 'request'
                   AND woke_at >= now() - make_interval(days => $1)
                 ORDER BY wake_latency_ms",
                &[&days],
            )
            .await
            .context("reading wake latencies")?;

        Ok(rows
            .iter()
            .map(|row| i64::from(row.get::<_, i32>("wake_latency_ms")))
            .collect())
    }
}
