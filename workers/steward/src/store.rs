//! What the steward reads and writes in the platform's database.
//!
//! Narrow on purpose. It learns which datastores need work and records what it did;
//! it cannot create one, cannot delete one, and cannot rename one. The grants say so
//! and this file could not exceed them if it tried.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use ryokai_shared::CONNECTED_DATASTORE;
use tokio_postgres::{Client, NoTls};
use uuid::Uuid;

#[derive(Debug, Clone)]
pub struct Pending {
    pub id: Uuid,
    pub environment_id: Uuid,
    pub engine: String,
    pub status: String,
    pub name: String,
    pub database_name: String,
    pub role_name: String,
    /// The namespace the owning environment's pods run in, which is what the network
    /// policy admits and where the connection Secret goes. Derived rather than read:
    /// one definition of that name, shared with the controller that creates it.
    pub namespace: String,
}

/// One backup, as it is about to be written down.
///
/// A struct because the alternative is seven positional arguments, two of which are
/// uuids and two of which are timestamps — an order that can be got wrong silently.
#[derive(Debug)]
pub struct RecordedBackup<'a> {
    pub datastore_id: Uuid,
    pub workspace_id: Uuid,
    pub kind: &'a str,
    pub object_key: &'a str,
    pub started_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
    pub retention_days: i32,
}

/// A restore the customer has asked for and nobody has finished.
#[derive(Debug, Clone)]
pub struct PendingRestore {
    pub id: Uuid,
    /// The database to take data out of, as it was named on the source cluster.
    pub source_database: String,
    /// The customer's role that owns it.
    pub source_role: String,
    pub source_cluster: String,
    pub recovery_target: DateTime<Utc>,

    pub target_datastore_id: Uuid,
    pub target_status: String,
    pub target_cluster: String,
    pub target_database: String,
    pub target_role: String,
}

/// The deployments being checked now. Ends in a condition, so that more can follow.
const BEING_CHECKED: &str = "FROM environments e
             JOIN deployments p ON p.id = e.checking_deployment_id
             LEFT JOIN release_check_data made ON made.deployment_id = p.id
             WHERE p.status = 'releasing' AND e.deleted_at IS NULL";

/// A check that is over, with data still to be deleted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishedCheck {
    pub deployment_id: Uuid,
    pub environment_id: Uuid,
}

/// A check that cannot start until it has data of its own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WaitingCheck {
    pub deployment_id: Uuid,
    pub environment_id: Uuid,
    pub workspace_id: Uuid,
    /// Whether any has been made for it yet.
    pub started: bool,
}

/// A real datastore, which a check must have its own in place of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckSource {
    pub id: Uuid,
    pub engine: String,
    pub name: String,
    pub cluster_name: String,
    pub database_name: String,
    pub role_name: String,
}

#[derive(Debug)]
pub struct Store {
    client: Client,
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let (client, connection) = tokio_postgres::connect(database_url, NoTls)
            .await
            .context("connecting to the platform database")?;

        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::error!(%error, "database connection closed");
            }
        });

        Ok(Self { client })
    }

    /// Datastores waiting for the steward, in this region.
    ///
    /// Both ends of the life in one query: the ones to create and the ones to remove.
    /// A separate query for each would mean two round trips to decide nothing is
    /// happening, which is the usual case.
    ///
    pub async fn pending(&self, region: &str) -> Result<Vec<Pending>> {
        let rows = self
            .client
            .query(
                "SELECT d.id,
                        d.environment_id,
                        d.engine::text AS engine,
                        d.status::text AS status,
                        d.name,
                        d.database_name,
                        d.role_name
                 FROM datastores d
                 JOIN environments e ON e.id = d.environment_id
                 WHERE e.region = $1
                   AND (
                         (d.status IN ('requested', 'provisioning')
                            AND d.deleted_at IS NULL)

                         -- Retried, but only one kind of failure. A datastore that
                         -- never reached `available` holds nothing, so another
                         -- attempt can lose nothing — and the usual cause is the
                         -- cluster being briefly unreachable, which should not need
                         -- a person to notice and clear it.
                         --
                         -- One that was available and later failed is left alone.
                         -- There is data behind it, and a retry would be this
                         -- process guessing at what went wrong with a customer's
                         -- database underneath it.
                      OR (d.status = 'failed'
                            AND d.available_at IS NULL
                            AND d.deleted_at IS NULL)

                      OR  d.status = 'deleting'
                      OR  d.deleted_at IS NOT NULL
                   )
                 ORDER BY d.created_at",
                &[&region],
            )
            .await
            .context("reading datastores that need work")?;

        Ok(rows
            .iter()
            .map(|row| Pending {
                environment_id: row.get("environment_id"),
                id: row.get("id"),
                engine: row.get("engine"),
                status: row.get("status"),
                name: row.get("name"),
                database_name: row.get("database_name"),
                role_name: row.get("role_name"),
                // Derived from the shared helper rather than read back, so a
                // datastore can be provisioned for an environment the controller has
                // not reconciled into a namespace yet.
                namespace: ryokai_shared::naming::environment_namespace(row.get("environment_id")),
            })
            .collect())
    }

    /// Every datastore that should currently have a path to the data namespace.
    ///
    /// Used to re-assert the admission policy on each pass. The policy was originally
    /// written once, at provisioning, which meant that changing it — adding the
    /// cache's port, say — left every existing datastore on the old one with no way
    /// to notice. A policy written once is a policy that is right once.
    pub async fn admitted(&self, region: &str) -> Result<Vec<(Uuid, Uuid)>> {
        let rows = self
            .client
            .query(
                "SELECT d.id, d.environment_id
                 FROM datastores d
                 JOIN environments e ON e.id = d.environment_id
                 WHERE e.region = $1
                   AND d.status = 'available'
                   AND d.deleted_at IS NULL",
                &[&region],
            )
            .await
            .context("reading datastores that should be admitted")?;

        Ok(rows
            .iter()
            .map(|row| (row.get("id"), row.get("environment_id")))
            .collect())
    }

    /// Datastores a cluster's backups should be recorded against.
    ///
    /// Only the available ones. A datastore still provisioning has nothing in the
    /// backup yet, and recording one against it would offer a restore point from
    /// before the database existed.
    pub async fn datastores_on(&self, cluster: &str) -> Result<Vec<(Uuid, Uuid, i32)>> {
        let rows = self
            .client
            .query(
                "SELECT id, workspace_id, retention_days
                 FROM datastores
                 WHERE cluster_name = $1
                   AND status = 'available'
                   AND deleted_at IS NULL",
                &[&cluster],
            )
            .await
            .context("reading datastores on a cluster")?;

        Ok(rows
            .iter()
            .map(|row| {
                (
                    row.get("id"),
                    row.get("workspace_id"),
                    row.get("retention_days"),
                )
            })
            .collect())
    }

    /// Records one completed backup against one datastore.
    ///
    /// Ignores a backup already recorded. The steward re-walks the operator's
    /// backups on every pass rather than remembering which it has seen, so the unique
    /// index is what keeps the restore screen from offering the same moment a hundred
    /// times over.
    pub async fn record_backup(&self, backup: &RecordedBackup<'_>) -> Result<bool> {
        let RecordedBackup {
            datastore_id,
            workspace_id,
            kind,
            object_key,
            started_at,
            completed_at,
            retention_days,
        } = backup;

        let written = self
            .client
            .execute(
                "INSERT INTO datastore_backups
                     (workspace_id, datastore_id, kind, object_key,
                      started_at, completed_at, expires_at)
                 -- $6 is cast explicitly because it is used twice: once as the
                 -- completion time and once as the base of the expiry. Without the
                 -- cast Postgres deduces a type from each use and refuses the
                 -- disagreement, which reads as a bug in the data rather than in the
                 -- statement.
                 VALUES ($1, $2, $3::text::backup_kind, $4, $5, $6::timestamptz,
                         $6::timestamptz + make_interval(days => $7))
                 ON CONFLICT (datastore_id, object_key) DO NOTHING",
                &[
                    workspace_id,
                    datastore_id,
                    kind,
                    object_key,
                    started_at,
                    completed_at,
                    retention_days,
                ],
            )
            .await
            .context("recording a backup")?;

        Ok(written == 1)
    }

    /// Restores still running, in this region.
    ///
    /// Joined to both datastores because a restore is only meaningful as the pair:
    /// the database to read out of, and the one to write into. The target's status
    /// matters too — the copy cannot start until the ordinary provisioning path has
    /// made somewhere for it to land.
    pub async fn pending_restores(&self, region: &str) -> Result<Vec<PendingRestore>> {
        let rows = self
            .client
            .query(
                "SELECT r.id,
                        r.recovery_target,
                        source.database_name AS source_database,
                        source.role_name     AS source_role,
                        source.cluster_name  AS source_cluster,
                        r.target_datastore_id,
                        target.status::text  AS target_status,
                        target.cluster_name  AS target_cluster,
                        target.database_name AS target_database,
                        target.role_name     AS target_role
                 FROM datastore_restores r
                 JOIN datastores source ON source.id = r.source_datastore_id
                 JOIN datastores target ON target.id = r.target_datastore_id
                 JOIN environments e    ON e.id = target.environment_id
                 WHERE r.completed_at IS NULL
                   AND r.failure_reason IS NULL
                   AND e.region = $1
                 ORDER BY r.started_at",
                &[&region],
            )
            .await
            .context("reading restores in progress")?;

        Ok(rows
            .iter()
            .map(|row| PendingRestore {
                id: row.get("id"),
                source_database: row.get("source_database"),
                source_role: row.get("source_role"),
                source_cluster: row.get("source_cluster"),
                recovery_target: row.get("recovery_target"),
                target_datastore_id: row.get("target_datastore_id"),
                target_status: row.get("target_status"),
                target_cluster: row.get("target_cluster"),
                target_database: row.get("target_database"),
                target_role: row.get("target_role"),
            })
            .collect())
    }

    /// Records a restore as finished.
    pub async fn finish_restore(&self, id: Uuid) -> Result<()> {
        self.client
            .execute(
                "UPDATE datastore_restores SET completed_at = now() WHERE id = $1",
                &[&id],
            )
            .await
            .context("recording a finished restore")?;

        Ok(())
    }

    /// Records a restore that did not finish, and why.
    ///
    /// The target datastore is left exactly as it is. It may hold a partial copy, and
    /// deleting it would be this process destroying data during the one operation a
    /// customer performs because they have already lost some.
    pub async fn fail_restore(&self, id: Uuid, reason: &str) -> Result<()> {
        let reason: String = reason.chars().take(500).collect();

        self.client
            .execute(
                "UPDATE datastore_restores SET failure_reason = $2 WHERE id = $1",
                &[&id, &reason],
            )
            .await
            .context("recording a failed restore")?;

        Ok(())
    }

    /// Claims a datastore before doing anything slow to it.
    ///
    /// The status move is the claim. Only a row still `requested` is taken, so a
    /// second steward — or this one, restarted mid-pass — finds nothing to do rather
    /// than creating the same database twice.
    pub async fn claim(&self, id: Uuid) -> Result<bool> {
        let claimed = self
            .client
            .execute(
                "UPDATE datastores
                    SET status = 'provisioning', failure_reason = NULL, updated_at = now()
                  WHERE id = $1 AND status IN ('requested', 'failed')",
                &[&id],
            )
            .await
            .context("claiming a datastore")?;

        Ok(claimed == 1)
    }

    /// Records where a datastore landed and that it is ready to be connected to.
    ///
    /// Location and readiness in one statement, because the check constraint requires
    /// them together: a datastore that says it is available must be able to say where
    /// it is, or the controller would inject a connection string to nowhere.
    pub async fn mark_available(
        &self,
        id: Uuid,
        cluster: &str,
        database: &str,
        role: &str,
    ) -> Result<()> {
        self.client
            .execute(
                "UPDATE datastores
                    SET status        = 'available',
                        cluster_name  = $2,
                        database_name = $3,
                        role_name     = $4,
                        -- Set once. A datastore that is restored, or that briefly
                        -- fails and recovers, has not become available again: billing
                        -- runs from the first time it could be reached.
                        available_at  = coalesce(available_at, now()),
                        failure_reason = NULL,
                        updated_at    = now()
                  WHERE id = $1",
                &[&id, &cluster, &database, &role],
            )
            .await
            .context("recording a datastore as available")?;

        Ok(())
    }

    /// Records that provisioning stopped, and why.
    ///
    /// Nothing is cleaned up. A half-made database may hold the only copy of
    /// something, and a steward that tidied up after itself would be a steward that
    /// deletes data on a transient error.
    pub async fn mark_failed(&self, id: Uuid, reason: &str) -> Result<()> {
        // Truncated, because this is shown to a customer and a Postgres error with a
        // full stack of context is not a sentence anybody acts on.
        let reason: String = reason.chars().take(500).collect();

        self.client
            .execute(
                "UPDATE datastores
                    SET status = 'failed', failure_reason = $2, updated_at = now()
                  WHERE id = $1",
                &[&id, &reason],
            )
            .await
            .context("recording a failed datastore")?;

        Ok(())
    }

    /// Records a datastore as gone, once its database and role actually are.
    ///
    /// The steward cannot delete the row — it holds no DELETE on the table — and
    /// that is deliberate: the row is the only record that whatever is still sitting
    /// in object storage under this datastore's prefix belongs to somebody.
    pub async fn mark_deleted(&self, id: Uuid) -> Result<()> {
        self.client
            .execute(
                "UPDATE datastores
                    SET status = 'deleting', updated_at = now(),
                        cluster_name = '', database_name = '', role_name = ''
                  WHERE id = $1",
                &[&id],
            )
            .await
            .context("recording a removed datastore")?;

        Ok(())
    }

    /// Checks with temporary data that are over, and whose data is still to be deleted.
    ///
    /// Over means anything but being checked now, so however a check ended, including
    /// by its environment being deleted, its data goes.
    pub async fn finished_checks(&self, region: &str) -> Result<Vec<FinishedCheck>> {
        let sql = format!(
            "SELECT c.deployment_id, c.environment_id
             FROM release_check_data c
             WHERE c.region = $1 AND c.removed_at IS NULL
               AND NOT EXISTS (SELECT 1 {BEING_CHECKED} AND p.id = c.deployment_id)
             ORDER BY c.started_at"
        );
        let rows = self
            .client
            .query(sql.as_str(), &[&region])
            .await
            .context("reading checks that are over")?;

        Ok(rows
            .iter()
            .map(|row| FinishedCheck {
                deployment_id: row.get("deployment_id"),
                environment_id: row.get("environment_id"),
            })
            .collect())
    }

    /// Checks waiting for their data, those already started first.
    pub async fn waiting_checks(&self, region: &str) -> Result<Vec<WaitingCheck>> {
        let sql = format!(
            "SELECT p.id AS deployment_id, e.id AS environment_id, e.workspace_id,
                    made.deployment_id IS NOT NULL AS started
             {BEING_CHECKED}
               AND e.region = $1
               AND EXISTS (SELECT 1 FROM datastores d
                            WHERE d.environment_id = e.id AND {CONNECTED_DATASTORE})
               AND made.ready_at IS NULL AND made.failure_reason IS NULL
               AND made.removed_at IS NULL
             ORDER BY started DESC, p.queued_at"
        );
        let rows = self
            .client
            .query(sql.as_str(), &[&region])
            .await
            .context("reading checks waiting for data")?;

        Ok(rows
            .iter()
            .map(|row| WaitingCheck {
                deployment_id: row.get("deployment_id"),
                environment_id: row.get("environment_id"),
                workspace_id: row.get("workspace_id"),
                started: row.get("started"),
            })
            .collect())
    }

    /// How many checks have data that has not been deleted.
    pub async fn checks_with_data(&self, region: &str) -> Result<i64> {
        Ok(self
            .client
            .query_one(
                "SELECT count(*) FROM release_check_data
                 WHERE region = $1 AND removed_at IS NULL",
                &[&region],
            )
            .await
            .context("counting checks that have data")?
            .get(0))
    }

    /// Records that data is about to be made for a check. Before any is, so that it is
    /// always deleted, even if this process stops before saying it finished.
    pub async fn start_check(&self, check: &WaitingCheck, region: &str) -> Result<()> {
        self.client
            .execute(
                "INSERT INTO release_check_data
                     (deployment_id, workspace_id, environment_id, region)
                 VALUES ($1, $2, $3, $4)
                 ON CONFLICT (deployment_id) DO NOTHING",
                &[
                    &check.deployment_id,
                    &check.workspace_id,
                    &check.environment_id,
                    &region,
                ],
            )
            .await
            .context("recording that a check's data is being made")?;
        Ok(())
    }

    /// The datastores an environment's application can use, for a check to have its own.
    pub async fn check_sources(&self, environment_id: Uuid) -> Result<Vec<CheckSource>> {
        let rows = self
            .client
            .query(
                "SELECT id, engine::text AS engine, name, cluster_name, database_name,
                        role_name
                 FROM datastores
                 WHERE environment_id = $1 AND status = 'available' AND deleted_at IS NULL
                 ORDER BY id",
                &[&environment_id],
            )
            .await
            .context("reading what a check needs its own copy of")?;

        Ok(rows
            .iter()
            .map(|row| CheckSource {
                id: row.get("id"),
                engine: row.get("engine"),
                name: row.get("name"),
                cluster_name: row.get("cluster_name"),
                database_name: row.get("database_name"),
                role_name: row.get("role_name"),
            })
            .collect())
    }

    /// Lets a check start.
    pub async fn check_ready(&self, deployment_id: Uuid) -> Result<()> {
        self.client
            .execute(
                "UPDATE release_check_data SET ready_at = now()
                 WHERE deployment_id = $1 AND ready_at IS NULL AND failure_reason IS NULL
                   AND removed_at IS NULL",
                &[&deployment_id],
            )
            .await
            .context("recording that a check's data is ready")?;
        Ok(())
    }

    /// Records why a check cannot have its data, which fails the release, and whether
    /// trying again could ever help.
    pub async fn check_failed(
        &self,
        deployment_id: Uuid,
        reason: &str,
        refused: bool,
    ) -> Result<()> {
        self.client
            .execute(
                "UPDATE release_check_data SET failure_reason = $2, refused = $3
                 WHERE deployment_id = $1 AND ready_at IS NULL AND failure_reason IS NULL
                   AND removed_at IS NULL",
                &[&deployment_id, &reason, &refused],
            )
            .await
            .context("recording why a check's data could not be made")?;
        Ok(())
    }

    /// Records that everything made for a check has been deleted.
    pub async fn check_removed(&self, deployment_id: Uuid) -> Result<()> {
        self.client
            .execute(
                "UPDATE release_check_data SET removed_at = now() WHERE deployment_id = $1",
                &[&deployment_id],
            )
            .await
            .context("recording that a check's data was deleted")?;
        Ok(())
    }
}
