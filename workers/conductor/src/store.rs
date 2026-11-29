//! The controller's view of the database.
//!
//! Reads desired state and writes observed state, and nothing else: it holds no
//! write access to revisions, artifacts or secrets, because a controller that can
//! drop a revision is a controller that can lose the rollback target an incident
//! depends on. The grants in migration 0010 enforce that; this module simply never
//! asks.

use crate::desired::{Check, Datastore, Environment, Process};
use crate::secrets;
use anyhow::{Context, Result};
use ryokai_shared::{CONNECTED_DATASTORE, naming::datastore_variable};
use std::collections::{BTreeMap, HashMap};
use tokio_postgres::{Client, NoTls};
use uuid::Uuid;

#[derive(Debug)]
pub struct Store {
    client: Client,
}

/// One pod, as the cluster reported it.
#[derive(Debug, Clone)]
pub struct Observed {
    /// The deployment this pod is a check of, if it is one.
    pub checking: Option<Uuid>,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    pub revision_id: Uuid,
    pub pod_uid: String,
    pub namespace: String,
    pub pod_name: String,
    pub process_type: String,
    pub phase: String,
    pub node_name: Option<String>,
    /// Why the pod is in this phase, when Kubernetes says.
    pub detail: Option<String>,
    /// When Kubernetes created the pod.
    ///
    /// Not when this controller first noticed it. A poller's first sighting can be
    /// seconds late, and two things depend on the difference: the meter bills from
    /// here, and a wake measured from a sighting rather than from the pod's own birth
    /// reports a cold start of zero for something a visitor waited three seconds for.
    pub created_at: Option<chrono::DateTime<chrono::Utc>>,
    /// When Kubernetes' own Ready condition last flipped to true.
    ///
    /// Also not when this controller noticed. The wake latency the platform publishes
    /// is the difference between this and `created_at`, so taking either from a poll
    /// would quietly add the poll interval to every number — measuring the controller
    /// rather than the cold start.
    pub ready_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let (client, connection) = tokio_postgres::connect(database_url, NoTls)
            .await
            .context("connecting to Postgres as the controller")?;

        // The connection future drives the socket and must be polled for the client
        // to work at all. When it ends the client starts failing, and the reconcile
        // loop reconnects rather than this process dying — a controller that exits on
        // a database blip stops reconciling a cluster that is otherwise fine.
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

    /// Every environment in this region that should be running something.
    ///
    /// An environment with no active revision is not here: it has never been deployed,
    /// so there is nothing to reconcile towards. The orphan sweep is what removes a
    /// namespace whose environment has since gone away, which means a row being
    /// deleted and a row losing its revision are handled by one mechanism rather than
    /// two that can disagree.
    ///
    /// `keep_awake` is set for two reasons:
    ///
    /// - The revision is being released. Asleep, it would start no pods, and the
    ///   release step would wait for them, give up, and take it back.
    /// - It has not served since it was chosen, and an earlier revision's pods still
    ///   are, or were until ten minutes ago, which allows for one being replaced. They
    ///   are all that keeps the site up, and sleeping would lose them for good: on
    ///   waking, the cluster starts only the newest version.
    pub async fn desired_environments(
        &self,
        region: &str,
        secret_key: &[u8; 32],
    ) -> Result<Vec<Environment>> {
        let mut environments = self
            .environments(region, secret_key, "e.active_revision_id")
            .await?
            .into_iter()
            .map(|(_, environment)| environment)
            .collect::<Vec<_>>();

        // Read second. A release switched to in between is then not found here, and its
        // check ends a pass early rather than a pass late.
        let mut checks: HashMap<Uuid, (Uuid, Box<Environment>)> = self
            .environments(
                region,
                secret_key,
                "(SELECT c.revision_id FROM deployments c
                   WHERE c.id = e.checking_deployment_id AND c.status = 'releasing')",
            )
            .await?
            .into_iter()
            .filter_map(|(deployment, environment)| {
                Some((
                    environment.environment_id,
                    (deployment?, Box::new(environment)),
                ))
            })
            .collect();
        for environment in &mut environments {
            if let Some((deployment, release)) = checks.remove(&environment.environment_id) {
                let mut check = self.check(deployment, release, secret_key).await?;
                // The release has passed. What is live is now tried on the data it
                // changed, in its place.
                if check.previous_revision_id == Some(environment.revision_id) {
                    check.release = Box::new(environment.clone());
                }
                environment.check = Some(check);
            }
        }

        Ok(environments)
    }

    /// A release's check, with what its copy uses in place of the real thing.
    async fn check(
        &self,
        deployment_id: Uuid,
        release: Box<Environment>,
        secret_key: &[u8; 32],
    ) -> Result<Check> {
        let sql = format!(
            "SELECT d.name, d.engine::text AS engine, d.database_name, d.role_name
             FROM datastores d
             WHERE d.environment_id = $1 AND {CONNECTED_DATASTORE}
             ORDER BY d.id"
        );
        let datastores = self
            .client
            .query(sql.as_str(), &[&release.environment_id])
            .await
            .context("loading the datastores a check must not use")?
            .iter()
            .map(|row| Datastore {
                variable: datastore_variable(row.get("name"), row.get("engine")),
                database_name: row.get("database_name"),
                role_name: row.get("role_name"),
            })
            .collect();

        let row = self
            .client
            .query_one(
                "SELECT EXISTS (
                            SELECT 1 FROM release_check_data
                             WHERE deployment_id = $1
                               AND ready_at IS NOT NULL AND removed_at IS NULL
                        ) AS data_ready,
                        (SELECT previous_revision_id FROM deployments
                          WHERE id = $1) AS previous_revision_id,
                        (SELECT encrypted_values FROM release_check_variables
                          WHERE environment_id = $2) AS encrypted_values",
                &[&deployment_id, &release.environment_id],
            )
            .await
            .context("loading what a check uses")?;
        let values = match row.get::<_, Option<Vec<u8>>>("encrypted_values") {
            None => BTreeMap::new(),
            Some(sealed) => secrets::decrypt(secret_key, &sealed).with_context(|| {
                format!("check values for environment {}", release.environment_id)
            })?,
        };

        Ok(Check {
            deployment_id,
            release,
            datastores,
            data_ready: row.get("data_ready"),
            previous_revision_id: row.get("previous_revision_id"),
            values,
        })
    }

    /// Every environment as it is, or would be, with the revision `revision` selects,
    /// and the deployment it is checking.
    async fn environments(
        &self,
        region: &str,
        secret_key: &[u8; 32],
        revision: &'static str,
    ) -> Result<Vec<(Option<Uuid>, Environment)>> {
        let statement = "SELECT e.id,
                        e.checking_deployment_id,
                        e.name,
                        e.workspace_id,
                        p.slug  AS project_slug,
                        w.slug  AS workspace_slug,
                        r.id    AS revision_id,
                        r.version,
                        r.release_check_path,
                        a.image_ref,
                        rp.id   AS runtime_profile_id,
                        rp.health_check_path,
                        rp.sleep_eligible,
                        rp.idle_threshold_seconds,
                        e.status::text AS status,
                        sb.id AS variables_id,
                        sb.encrypted_values,
                        -- Verified names only, and sorted so the Ingress this
                        -- produces is byte-identical between passes. An unstable
                        -- order would make every reconcile look like a change and
                        -- rewrite an object that did not need rewriting.
                        coalesce(
                          (SELECT array_agg(h.hostname ORDER BY h.hostname)
                             FROM hostnames h
                            WHERE h.environment_id = e.id
                              AND h.verification = 'verified'
                              AND h.deleted_at IS NULL),
                          '{}'
                        ) AS custom_hostnames,
                        (SELECT h.hostname FROM hostnames h
                          WHERE h.environment_id = e.id
                            AND h.\"primary\"
                            AND h.verification = 'verified'
                            AND h.deleted_at IS NULL
                          LIMIT 1) AS primary_hostname,
                        -- A datastore counts from the moment it is available until
                        -- steward has finished taking it away (its database name is
                        -- cleared only after the connection string is gone). Dropping
                        -- it when it is merely marked for removal rolls the pods while
                        -- the variable is still in the secret, and they keep it.
                        coalesce(
                          (SELECT string_agg(d.id::text, ',' ORDER BY d.id)
                             FROM datastores d
                            WHERE d.environment_id = e.id
                              AND ((d.status = 'available' AND d.deleted_at IS NULL)
                                   OR (d.deleted_at IS NOT NULL AND d.database_name <> ''))),
                          ''
                        ) AS datastores,
                        -- A number rather than text: text depends on the session's time
                        -- zone, and a stamp that changed by itself would restart
                        -- every pod that has one.
                        coalesce(
                          (extract(epoch FROM e.restart_requested_at) * 1000000)::bigint::text,
                          ''
                        ) AS restart,
                        -- See the doc comment. The web process only: nothing else
                        -- sleeps.
                        (EXISTS (
                           SELECT 1 FROM deployments d
                            WHERE d.environment_id = e.id AND d.revision_id = r.id
                              AND d.status = 'releasing'
                         ) OR (
                           NOT EXISTS (
                             SELECT 1 FROM replicas p
                              WHERE p.environment_id = e.id AND p.revision_id = r.id
                                AND p.process_type = 'web'
                                AND p.checking_deployment_id IS NULL
                                AND ((p.phase = 'ready' AND p.stopped_at IS NULL)
                                     OR p.ready_at >= coalesce(
                                          (SELECT max(d.started_at) FROM deployments d
                                            WHERE d.environment_id = e.id
                                              AND d.revision_id = r.id),
                                          '-infinity'))
                           )
                           AND EXISTS (
                             SELECT 1 FROM replicas p
                              WHERE p.environment_id = e.id AND p.revision_id <> r.id
                                AND p.process_type = 'web'
                                AND p.checking_deployment_id IS NULL
                                AND p.ready_at IS NOT NULL
                                AND (p.stopped_at IS NULL
                                     OR p.stopped_at > now() - interval '10 minutes')
                           )
                         )) AS keep_awake
                 FROM environments e
                 JOIN projects   p  ON p.id  = e.project_id
                 JOIN workspaces w  ON w.id  = e.workspace_id
                 JOIN revisions  r  ON r.id  = e.active_revision_id
                 JOIN artifacts  a  ON a.id  = r.artifact_id
                 JOIN runtime_profiles rp ON rp.id = r.runtime_profile_id
                 LEFT JOIN secret_bundles sb ON sb.id = r.secret_bundle_id
                 WHERE e.deleted_at IS NULL
                   AND w.deleted_at IS NULL
                   AND e.region = $1"
            .replace("e.active_revision_id", revision);

        let rows = self
            .client
            .query(statement.as_str(), &[&region])
            .await
            .context("loading desired environments")?;

        let mut environments = Vec::with_capacity(rows.len());

        for row in rows {
            let profile_id: Uuid = row.get("runtime_profile_id");
            let sealed: Option<Vec<u8>> = row.get("encrypted_values");

            let env_vars = match sealed {
                None => None,
                Some(bytes) => Some(
                    secrets::decrypt(secret_key, &bytes)
                        // Named but not dumped: knowing which environment has an
                        // undecryptable bundle is actionable, its contents are not.
                        .with_context(|| {
                            format!("secret bundle for environment {}", row.get::<_, Uuid>("id"))
                        })?,
                ),
            };

            let checking = row.get("checking_deployment_id");
            environments.push((
                checking,
                Environment {
                    workspace_id: row.get("workspace_id"),
                    workspace_slug: row.get("workspace_slug"),
                    project_slug: row.get("project_slug"),
                    environment_id: row.get("id"),
                    environment_name: row.get("name"),
                    revision_id: row.get("revision_id"),
                    revision_version: row.get("version"),
                    image_ref: row.get("image_ref"),
                    custom_hostnames: row.get("custom_hostnames"),
                    primary_hostname: row.get("primary_hostname"),
                    health_check_path: row.get("health_check_path"),
                    release_check_path: row.get("release_check_path"),
                    sleep_eligible: row.get("sleep_eligible"),
                    // Read here rather than filtered out of the query: a suspended
                    // environment still has to be reconciled, because its namespace,
                    // volumes and secrets must stay exactly where they are. Only its
                    // replica count changes.
                    suspended: row.get::<_, String>("status") == "suspended",
                    idle_threshold_seconds: row.get("idle_threshold_seconds"),
                    check: None,
                    keep_awake: row.get("keep_awake"),
                    processes: self.processes_for(profile_id).await?,
                    env_vars,
                    variables_id: row.get("variables_id"),
                    datastores: row.get("datastores"),
                    restart: row.get("restart"),
                },
            ));
        }

        Ok(environments)
    }

    async fn processes_for(&self, runtime_profile_id: Uuid) -> Result<Vec<Process>> {
        let rows = self
            .client
            .query(
                "SELECT process_type::text AS process_type,
                        command,
                        size::text AS size,
                        replica_floor,
                        replica_ceiling
                 FROM process_specs
                 WHERE runtime_profile_id = $1
                 ORDER BY process_type",
                &[&runtime_profile_id],
            )
            .await
            .context("loading process specs")?;

        Ok(rows
            .iter()
            .map(|row| Process {
                process_type: row.get("process_type"),
                command: row.get("command"),
                size: row.get("size"),
                replica_floor: row.get("replica_floor"),
                replica_ceiling: row.get("replica_ceiling"),
            })
            .collect())
    }

    /// Records a pod, keyed on its Kubernetes UID.
    ///
    /// Upsert rather than insert-or-check: a reconcile that runs twice over the same
    /// pod must not create two rows, and the meter will bill from these.
    pub async fn record_replica(&self, observed: &Observed) -> Result<()> {
        self.client
            .execute(
                "INSERT INTO replicas
                     (workspace_id, environment_id, revision_id, pod_uid, namespace,
                      pod_name, process_type, phase, node_name, last_seen_at, detail,
                      ready_at, started_at, checking_deployment_id)
                 -- Cast via text: given `$7::process_type` Postgres infers the
                 -- parameter as the enum itself, and the driver refuses to send a
                 -- Rust String as one. Going through text makes the inference `text`
                 -- and the cast explicit.
                 VALUES ($1, $2, $3, $4, $5, $6, $7::text::process_type, $8::text::replica_phase, $9, now(), $10,
                         CASE WHEN $8 = 'ready' THEN coalesce($12::timestamptz, now()) END,
                         coalesce($11::timestamptz, now()), $13)
                 ON CONFLICT (pod_uid) DO UPDATE SET
                     phase        = excluded.phase,
                     node_name    = excluded.node_name,
                     -- Kept when the new observation has nothing to say, so the
                     -- reason a pod failed survives the moment it stops reporting it.
                     detail       = coalesce(excluded.detail, replicas.detail),
                     revision_id  = excluded.revision_id,
                     last_seen_at = now(),
                     stopped_at   = CASE
                                      WHEN excluded.phase = 'stopped' THEN coalesce(replicas.stopped_at, now())
                                      ELSE NULL
                                    END,
                     -- The first time it answered, and only the first. A pod that
                     -- restarts hours later must not rewrite how long the wake that
                     -- started it took, because that number is published.
                     ready_at     = CASE
                                      WHEN replicas.ready_at IS NOT NULL THEN replicas.ready_at
                                      WHEN excluded.phase = 'ready' THEN excluded.ready_at
                                      ELSE NULL
                                    END",
                &[
                    &observed.workspace_id,
                    &observed.environment_id,
                    &observed.revision_id,
                    &observed.pod_uid,
                    &observed.namespace,
                    &observed.pod_name,
                    &observed.process_type,
                    &observed.phase,
                    &observed.node_name,
                    &observed.detail,
                    &observed.created_at,
                    &observed.ready_at,
                    &observed.checking,
                ],
            )
            .await
            .context("recording an observed replica")?;

        Ok(())
    }

    /// Closes out rows for pods the cluster no longer reports.
    ///
    /// A pod can vanish between two reconciles — evicted, deleted, node lost — and
    /// nothing tells the controller. Without this the row stays live forever and
    /// accrues usage for something that stopped running, which is the direction of
    /// error a customer notices.
    pub async fn stop_unseen_replicas(
        &self,
        environment_id: Uuid,
        seen_pod_uids: &[String],
    ) -> Result<u64> {
        let affected = self
            .client
            .execute(
                "UPDATE replicas
                 SET phase = 'stopped', stopped_at = coalesce(stopped_at, now())
                 WHERE environment_id = $1
                   AND stopped_at IS NULL
                   AND NOT (pod_uid = ANY($2))",
                &[&environment_id, &seen_pod_uids],
            )
            .await
            .context("stopping replicas the cluster no longer reports")?;

        Ok(affected)
    }

    /// All environments' replicas, when the environment itself is gone.
    pub async fn stop_all_replicas(&self, environment_id: Uuid) -> Result<u64> {
        let affected = self
            .client
            .execute(
                "UPDATE replicas
                 SET phase = 'stopped', stopped_at = coalesce(stopped_at, now())
                 WHERE environment_id = $1 AND stopped_at IS NULL",
                &[&environment_id],
            )
            .await?;

        Ok(affected)
    }

    /// Writes back what the environment now looks like.
    ///
    /// Only status, hostname and updated_at: those are the only columns the
    /// controller's role is granted, so an attempt to write anything else here fails
    /// loudly rather than quietly overwriting something a customer set.
    ///
    /// Only for the revision it was seen for. The environment may have been pointed
    /// elsewhere since, and `running` would then say a revision that has not started is
    /// serving, which the release step believes.
    ///
    /// And never over a suspension, which only the treasury lifts. A suspended
    /// environment has no pods, which looks like one still deploying; writing that
    /// would start it again, unpaid, until the treasury stopped it and told the
    /// customer so once more.
    pub async fn set_environment_status(
        &self,
        environment_id: Uuid,
        revision_id: Uuid,
        status: &str,
    ) -> Result<()> {
        self.client
            .execute(
                "UPDATE environments
                 SET status = $2::text::environment_status, updated_at = now()
                 WHERE id = $1
                   AND active_revision_id = $3
                   AND status NOT IN ('suspended', 'archived')
                   AND status <> $2::text::environment_status",
                &[&environment_id, &status, &revision_id],
            )
            .await
            .context("updating environment status")?;

        Ok(())
    }

    /// Records the hostname the controller derived for an environment.
    ///
    /// So the dashboard shows the URL the Ingress actually answers on. Written only
    /// when it changes, to keep a reconcile that found nothing new from touching the
    /// row every few seconds.
    /// Records a custom hostname's certificate state, when it changed.
    pub async fn set_certificate(
        &self,
        hostname: &str,
        state: &crate::certificates::State,
    ) -> Result<()> {
        let (value, reason) = state.as_column();
        self.client
            .execute(
                "UPDATE hostnames
                    SET certificate = $2::certificate_status,
                        failure_reason = CASE WHEN $2 = 'failed' THEN $3 ELSE failure_reason END,
                        updated_at = now()
                  WHERE hostname = $1 AND deleted_at IS NULL
                    AND verification = 'verified'
                    AND certificate::text IS DISTINCT FROM $2",
                &[&hostname, &value, &reason],
            )
            .await
            .context("recording a certificate state")?;
        Ok(())
    }

    pub async fn set_environment_hostname(
        &self,
        environment_id: Uuid,
        hostname: &str,
    ) -> Result<()> {
        self.client
            .execute(
                "UPDATE environments
                 SET hostname = $2, updated_at = now()
                 WHERE id = $1 AND hostname <> $2",
                &[&environment_id, &hostname],
            )
            .await
            .context("recording the environment hostname")?;

        Ok(())
    }

    /// Whether a namespace for this environment may be deleted.
    ///
    /// True only when the row is gone or soft-deleted. An environment that exists and
    /// is live but has no active revision — paused, or never deployed — is
    /// deliberately not removable: deleting its namespace would take its persistent
    /// volumes with it, and "paused" must never mean "data destroyed".
    pub async fn environment_is_removable(&self, environment_id: Uuid) -> Result<bool> {
        let rows = self
            .client
            .query(
                "SELECT deleted_at FROM environments WHERE id = $1",
                &[&environment_id],
            )
            .await
            .context("checking whether an environment still exists")?;

        match rows.first() {
            None => Ok(true),
            Some(row) => Ok(row
                .get::<_, Option<chrono::DateTime<chrono::Utc>>>("deleted_at")
                .is_some()),
        }
    }

    /// Hostname claims still waiting for their proof, in this region.
    ///
    /// Oldest check first, so a name added an hour ago is looked at before one added
    /// a minute ago. Without the ordering a busy workspace adding domains could keep
    /// an older claim at the back of the queue indefinitely.
    pub async fn unverified_hostnames(&self, region: &str) -> Result<Vec<Claim>> {
        let rows = self
            .client
            .query(
                "SELECT h.id, h.hostname, h.verification_token, h.created_at
                 FROM hostnames h
                 JOIN environments e ON e.id = h.environment_id
                 WHERE e.region = $1
                   AND h.verification = 'pending'
                   AND h.deleted_at IS NULL
                   AND e.deleted_at IS NULL
                 ORDER BY h.last_checked_at NULLS FIRST
                 LIMIT 50",
                &[&region],
            )
            .await
            .context("reading hostname claims awaiting proof")?;

        Ok(rows
            .iter()
            .map(|row| Claim {
                id: row.get("id"),
                hostname: row.get("hostname"),
                token: row.get("verification_token"),
                claimed_at: row.get("created_at"),
            })
            .collect())
    }

    /// Records that the platform looked and did not find it yet.
    ///
    /// Written even when nothing changed, because the timestamp is the thing the
    /// customer is shown. A dashboard that cannot say when it last looked leaves
    /// somebody refreshing a page with no idea whether anything is happening.
    pub async fn hostname_checked(&self, id: Uuid) -> Result<()> {
        self.client
            .execute(
                "UPDATE hostnames SET last_checked_at = now() WHERE id = $1",
                &[&id],
            )
            .await
            .context("recording a hostname check")?;

        Ok(())
    }

    /// Records that the proof was found.
    ///
    /// Clears any earlier failure: a claim that gave up and was then satisfied is
    /// verified, and leaving the old reason beside it would have the dashboard
    /// explaining a problem that no longer exists.
    pub async fn hostname_verified(&self, id: Uuid) -> Result<()> {
        self.client
            .execute(
                "UPDATE hostnames
                    SET verification = 'verified',
                        verified_at = coalesce(verified_at, now()),
                        last_checked_at = now(),
                        failure_reason = NULL,
                        updated_at = now()
                  WHERE id = $1",
                &[&id],
            )
            .await
            .context("recording a verified hostname")?;

        Ok(())
    }

    /// Records that the platform stopped looking, and why.
    pub async fn hostname_failed(&self, id: Uuid, reason: &str) -> Result<()> {
        let reason: String = reason.chars().take(500).collect();

        self.client
            .execute(
                "UPDATE hostnames
                    SET verification = 'failed',
                        last_checked_at = now(),
                        failure_reason = $2,
                        updated_at = now()
                  WHERE id = $1",
                &[&id, &reason],
            )
            .await
            .context("recording a failed hostname claim")?;

        Ok(())
    }
}

/// A hostname claim the platform has yet to prove.
#[derive(Debug, Clone)]
pub struct Claim {
    pub id: Uuid,
    pub hostname: String,
    pub token: String,
    /// When the customer claimed it, which is what the give-up clock runs from.
    pub claimed_at: chrono::DateTime<chrono::Utc>,
}

/// Maps a pod's Kubernetes state onto the platform's own vocabulary.
///
/// Deliberately not a pass-through of `pod.status.phase`: Kubernetes calls a pod
/// Running the moment its container starts, which is some way before it can serve a
/// request. Readiness is what the platform means by ready, so that is what it says.
#[must_use]
pub fn phase_of(k8s_phase: &str, ready: bool, restarting: bool, deleting: bool) -> &'static str {
    if deleting {
        return "stopped";
    }

    match k8s_phase {
        "Pending" => "pending",
        "Succeeded" | "Failed" => "stopped",
        "Running" if ready => "ready",
        "Running" if restarting => "unhealthy",
        "Running" => "starting",
        _ => "pending",
    }
}

#[cfg(test)]
mod tests {
    // A fixture that fails to parse is a broken test, which a panic reports exactly
    // right. The workspace forbids these in library code, not here.
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn a_running_pod_is_not_ready_until_it_says_so() {
        // The distinction the whole readiness-gated cutover depends on.
        assert_eq!(phase_of("Running", false, false, false), "starting");
        assert_eq!(phase_of("Running", true, false, false), "ready");
    }

    #[test]
    fn a_restarting_pod_is_unhealthy_rather_than_merely_starting() {
        assert_eq!(phase_of("Running", false, true, false), "unhealthy");
    }

    #[test]
    fn a_ready_pod_stays_ready_even_while_restarting_elsewhere() {
        // Ready wins: if it is serving traffic, calling it unhealthy would make the
        // dashboard disagree with what users are experiencing.
        assert_eq!(phase_of("Running", true, true, false), "ready");
    }

    #[test]
    fn a_terminating_pod_is_stopped_whatever_it_claims() {
        assert_eq!(phase_of("Running", true, false, true), "stopped");
        assert_eq!(phase_of("Pending", false, false, true), "stopped");
    }

    #[test]
    fn finished_and_failed_pods_are_both_stopped() {
        assert_eq!(phase_of("Succeeded", false, false, false), "stopped");
        assert_eq!(phase_of("Failed", false, false, false), "stopped");
    }

    #[test]
    fn an_unrecognised_phase_is_pending_rather_than_ready() {
        // Fails towards "not serving": calling an unknown state ready would route
        // traffic to it.
        assert_eq!(phase_of("SomethingNew", true, false, false), "pending");
    }
}
