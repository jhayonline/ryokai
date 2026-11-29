//! Putting a customer's data back as it was at a moment they choose.
//!
//! The shape of this is forced by the shape of the backups. CloudNativePG recovers a
//! *cluster* from its object store, not a database — so recovering one customer's
//! database out of a shared cluster means standing up a whole second copy of that
//! cluster at the chosen moment, taking the one database out of it, and putting that
//! into a fresh datastore on the live cluster.
//!
//! It is expensive and it is the honest answer. The alternatives are worse: restoring
//! the shared cluster in place would roll every other customer back to a moment they
//! did not choose, and keeping per-database logical dumps instead of WAL would turn
//! "any second in the last week" into "whenever the dump ran".
//!
//! The restore always lands in a *different* datastore, which the database enforces.
//! A restore that overwrites its source turns a misjudged recovery target into
//! permanent loss, so the customer gets both and decides which to keep.
//!
//! Every step is driven across passes rather than awaited in one. A cluster recovery
//! takes minutes, and a steward blocked inside one is a steward not provisioning
//! anybody else's database.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use k8s_openapi::api::batch::v1::Job;
use kube::api::{Api, DeleteParams, Patch, PatchParams};
use kube::core::{ApiResource, DynamicObject, GroupVersionKind};
use serde_json::json;
use uuid::Uuid;

/// Where a restore has got to.
#[derive(Debug, PartialEq, Eq)]
pub enum Progress {
    /// Still recovering the cluster, or still copying. Nothing to record yet.
    Working,
    /// The data is in the target datastore.
    Done,
    /// The copy failed. The reason is worth showing a customer.
    Failed(String),
}

fn cluster_api(client: &kube::Client, namespace: &str) -> Api<DynamicObject> {
    let resource = ApiResource::from_gvk(&GroupVersionKind::gvk(
        "postgresql.cnpg.io",
        "v1",
        "Cluster",
    ));

    Api::namespaced_with(client.clone(), namespace, &resource)
}

fn manager() -> PatchParams {
    PatchParams::apply("ryokai-steward").force()
}

/// The temporary cluster a restore recovers into.
#[must_use]
pub fn recovery_cluster_name(restore_id: Uuid) -> String {
    format!("recover-{}", restore_id.simple())
}

/// The Job that moves one database out of the recovered copy and into the live one.
#[must_use]
pub fn copy_job_name(restore_id: Uuid) -> String {
    format!("copy-{}", restore_id.simple())
}

/// Stands up a copy of the shared cluster as it was at `target`.
///
/// Deliberately has no `backup` stanza. A recovered cluster that archived WAL would
/// write into the same object store path as the cluster it was recovered from, which
/// corrupts the archive the original depends on — the one failure here that would
/// turn a restore into a second disaster.
pub async fn ensure_recovery_cluster(
    client: &kube::Client,
    namespace: &str,
    restore_id: Uuid,
    source_cluster: &str,
    target: DateTime<Utc>,
    storage_size: &str,
) -> Result<()> {
    let name = recovery_cluster_name(restore_id);

    let cluster = DynamicObject::new(
        &name,
        &ApiResource::from_gvk(&GroupVersionKind::gvk(
            "postgresql.cnpg.io",
            "v1",
            "Cluster",
        )),
    )
    .within(namespace)
    .data(json!({
        "spec": {
            "instances": 1,
            // Needed to read the recovered database out. It lives as long as the
            // restore does and goes with it.
            "enableSuperuserAccess": true,
            "affinity": { "nodeSelector": { "ryokai.dev/pool": "tenant" } },
            "storage": { "size": storage_size },
            "resources": {
                "requests": { "cpu": "100m", "memory": "384Mi" },
                "limits": { "memory": "768Mi" }
            },
            "bootstrap": {
                "recovery": {
                    "source": "origin",
                    "recoveryTarget": {
                        // RFC 3339 with an explicit offset. A naive timestamp here is
                        // interpreted in the server's timezone, and a recovery target
                        // an hour out is a restore that silently includes the thing
                        // it was supposed to go back before.
                        "targetTime": target.to_rfc3339(),
                    }
                }
            },
            "externalClusters": [{
                "name": "origin",
                "barmanObjectStore": {
                    // The path is the original cluster's, not this one's.
                    "serverName": source_cluster,
                    "destinationPath": format!("s3://ryokai-backups/{source_cluster}"),
                    "endpointURL": "http://object-storage.ryokai-system.svc.cluster.local:8333",
                    "s3Credentials": {
                        "accessKeyId": { "name": "backup-storage", "key": "ACCESS_KEY_ID" },
                        "secretAccessKey": { "name": "backup-storage", "key": "ACCESS_SECRET_KEY" }
                    },
                    "wal": { "compression": "gzip" }
                }
            }]
        }
    }));

    cluster_api(client, namespace)
        .patch(&name, &manager(), &Patch::Apply(&cluster))
        .await
        .context("creating the cluster a restore recovers into")?;

    Ok(())
}

/// Whether the recovered copy is up and answering.
pub async fn recovery_ready(
    client: &kube::Client,
    namespace: &str,
    restore_id: Uuid,
) -> Result<bool> {
    let name = recovery_cluster_name(restore_id);

    let Some(cluster) = cluster_api(client, namespace)
        .get_opt(&name)
        .await
        .context("reading the recovery cluster")?
    else {
        return Ok(false);
    };

    // `readyInstances` rather than the phase string. The phase is prose meant for a
    // person and has changed wording between operator versions; the count has not.
    let ready = cluster
        .data
        .get("status")
        .and_then(|status| status.get("readyInstances"))
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0);

    Ok(ready > 0)
}

/// What the Job that copies a restored database runs.
#[must_use]
pub fn copy_script(
    source_host: &str,
    source_database: &str,
    target_host: &str,
    target_database: &str,
    target_role: &str,
) -> String {
    // `--no-owner` and `--no-acl`: the dump came from a cluster where the database was
    // owned by a role that does not exist on the live one, and restoring ownership
    // would fail every statement. The target's own role owns everything instead,
    // which is also what the customer wants — the restored database is theirs.
    //
    // `--role` is what makes that true. `--no-owner` alone leaves every object owned
    // by whoever ran the restore, which is the superuser: the application could read
    // and write its tables through grants but not alter or drop them, so its next
    // migration failed on the restored database. The schema is handed over first, so
    // the role can create in it.
    format!(
        r#"set -eu
export PGPASSWORD="$SOURCE_PASSWORD"
pg_dump --no-owner --no-acl --format=custom \
  -h {source_host} -U postgres -d {source_database} -f /tmp/dump.pgc

export PGPASSWORD="$TARGET_PASSWORD"
psql -h {target_host} -U postgres -d {target_database} \
  -c 'ALTER SCHEMA public OWNER TO {target_role}' \
  -c 'GRANT ALL ON SCHEMA public TO {target_role}'

pg_restore --no-owner --no-acl --exit-on-error --role={target_role} \
  -h {target_host} -U postgres -d {target_database} /tmp/dump.pgc
echo "restored {source_database} into {target_database}"
"#
    )
}

/// Starts the copy from the recovered database into the live one.
///
/// A Job rather than work done inside this process. It needs `pg_dump` and `psql`,
/// which the steward's own image has no business carrying, and it needs to stream a
/// database between two clusters without that traffic passing through a worker whose
/// restart would abandon it half-written.
pub async fn ensure_copy_job(
    client: &kube::Client,
    namespace: &str,
    restore_id: Uuid,
    source_database: &str,
    target_cluster: &str,
    target_database: &str,
    target_role: &str,
) -> Result<()> {
    let name = copy_job_name(restore_id);
    let api: Api<Job> = Api::namespaced(client.clone(), namespace);

    if api
        .get_opt(&name)
        .await
        .context("reading the copy job")?
        .is_some()
    {
        return Ok(());
    }

    let recovered = recovery_cluster_name(restore_id);

    let script = copy_script(
        &format!("{recovered}-rw"),
        source_database,
        &format!("{target_cluster}-rw"),
        target_database,
        target_role,
    );

    let job: Job = serde_json::from_value(json!({
        "apiVersion": "batch/v1",
        "kind": "Job",
        "metadata": {
            "name": name,
            "namespace": namespace,
            "labels": {
                "app.kubernetes.io/managed-by": "ryokai-steward",
                "ryokai.dev/restore": restore_id.to_string(),
            }
        },
        "spec": {
            // Retried a couple of times, then left alone. A copy that fails three
            // times is failing for a reason retrying will not fix, and the customer
            // is better told than left watching.
            "backoffLimit": 2,
            // Kept for a day after it finishes. Long enough to read the log when
            // somebody asks why a restore came out wrong.
            "ttlSecondsAfterFinished": 86_400,
            "template": {
                "spec": {
                    "restartPolicy": "Never",
                    "nodeSelector": { "ryokai.dev/pool": "tenant" },
                    "securityContext": {
                        "runAsNonRoot": true,
                        "runAsUser": 70,
                        "runAsGroup": 70,
                        "seccompProfile": { "type": "RuntimeDefault" }
                    },
                    "containers": [{
                        "name": "copy",
                        "image": "postgres:18-alpine",
                        "command": ["sh", "-ec"],
                        "args": [script],
                        "env": [
                            {
                                "name": "SOURCE_PASSWORD",
                                "valueFrom": {
                                    "secretKeyRef": {
                                        "name": format!("{recovered}-superuser"),
                                        "key": "password"
                                    }
                                }
                            },
                            {
                                "name": "TARGET_PASSWORD",
                                "valueFrom": {
                                    "secretKeyRef": {
                                        "name": format!("{target_cluster}-superuser"),
                                        "key": "password"
                                    }
                                }
                            }
                        ],
                        "securityContext": {
                            "allowPrivilegeEscalation": false,
                            "capabilities": { "drop": ["ALL"] }
                        },
                        "resources": {
                            "requests": { "cpu": "100m", "memory": "128Mi" },
                            "limits": { "memory": "512Mi" }
                        }
                    }]
                }
            }
        }
    }))
    .context("building the copy job")?;

    api.patch(&name, &manager(), &Patch::Apply(&job))
        .await
        .context("starting the copy job")?;

    Ok(())
}

/// How the copy is getting on.
pub async fn copy_progress(
    client: &kube::Client,
    namespace: &str,
    restore_id: Uuid,
) -> Result<Progress> {
    let api: Api<Job> = Api::namespaced(client.clone(), namespace);

    let Some(job) = api
        .get_opt(&copy_job_name(restore_id))
        .await
        .context("reading the copy job")?
    else {
        return Ok(Progress::Working);
    };

    let status = job.status.unwrap_or_default();

    if status.succeeded.unwrap_or(0) > 0 {
        return Ok(Progress::Done);
    }

    // A Job is failed when its backoff limit is spent, which is the only point at
    // which there is anything useful to tell a customer. Before that it is still
    // trying, and reporting each attempt as a failure would be noise.
    let failed = status
        .conditions
        .unwrap_or_default()
        .into_iter()
        .find(|c| c.type_ == "Failed" && c.status == "True");

    match failed {
        Some(condition) => Ok(Progress::Failed(
            condition
                .message
                .or(condition.reason)
                .unwrap_or_else(|| "the copy did not finish".to_owned()),
        )),
        None => Ok(Progress::Working),
    }
}

/// Takes down the copy of the cluster once its data has been taken out.
///
/// The Job is left behind on purpose — its log is the record of what was restored —
/// but the cluster is a full second copy of every customer's data, and leaving one
/// standing after a restore is both a bill and a thing to steal.
pub async fn discard_recovery(
    client: &kube::Client,
    namespace: &str,
    restore_id: Uuid,
) -> Result<()> {
    cluster_api(client, namespace)
        .delete(&recovery_cluster_name(restore_id), &DeleteParams::default())
        .await
        .map(|_| ())
        .or_else(|error| match error {
            kube::Error::Api(response) if response.code == 404 => Ok(()),
            other => Err(other),
        })
        .context("discarding the recovered cluster")?;

    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn the_recovery_and_the_copy_are_named_for_the_restore() {
        let id = Uuid::new_v4();

        // Both derived from the restore's id, so a restore that crashes halfway can
        // find what it left behind rather than creating a second of everything.
        assert!(recovery_cluster_name(id).contains(&id.simple().to_string()));
        assert!(copy_job_name(id).contains(&id.simple().to_string()));
        assert_ne!(recovery_cluster_name(id), copy_job_name(id));
    }

    #[test]
    fn a_recovery_cluster_name_is_a_legal_object_name() {
        let name = recovery_cluster_name(Uuid::new_v4());

        // CloudNativePG appends to this for its pods and services, so there is less
        // than 63 to play with — `recover-` plus 32 hex leaves room.
        assert!(name.len() <= 40, "{name} is too long");
        assert!(
            name.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        );
    }

    #[test]
    fn a_copy_job_name_is_a_legal_object_name() {
        let name = copy_job_name(Uuid::new_v4());

        assert!(name.len() <= 40, "{name} is too long");
        assert!(
            name.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
        );
    }
}
