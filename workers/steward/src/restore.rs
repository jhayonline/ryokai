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

use crate::{checks, cluster, naming, provision, secrets, store::PendingRestore};
use anyhow::{Context, Result, bail};
use chrono::{DateTime, Utc};
use k8s_openapi::api::batch::v1::Job;
use kube::api::{Api, DeleteParams, Patch, PatchParams};
use kube::core::{ApiResource, DynamicObject, GroupVersionKind};
use serde_json::json;
use std::collections::BTreeMap;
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

/// Makes the role that reads the recovered database, as that cluster's superuser.
///
/// Run apart from the copy, which must never have that password: the recovered cluster
/// holds every customer's data. It connects only to `postgres`, which no customer can,
/// so nothing a customer wrote can run.
///
/// The customer's role is first made an ordinary one. If it had been made a superuser
/// before the moment recovered to, it would be one here too, and so would the reader.
#[must_use]
pub fn reader_script(host: &str, reader: &str, source_role: &str) -> String {
    format!(
        r#"set -eu
psql -X -v ON_ERROR_STOP=1 -h {host} -U postgres -d postgres <<'SQL'
\getenv password READER_PASSWORD
ALTER ROLE {source_role} NOSUPERUSER NOCREATEDB NOCREATEROLE NOREPLICATION NOBYPASSRLS;
DROP ROLE IF EXISTS {reader};
CREATE ROLE {reader} LOGIN PASSWORD :'password' NOSUPERUSER NOCREATEDB NOCREATEROLE
  NOREPLICATION BYPASSRLS;
ALTER ROLE {reader} SET default_transaction_read_only = on;
GRANT {source_role} TO {reader};
SQL
"#
    )
}

/// Copies a recovered database into the live one, as two ordinary roles.
///
/// Never as a superuser. A database holds functions its customer wrote, and restoring
/// it can run them. `--role` does not contain one, because it can reset the role and be
/// whoever logged in. Here that is a role with no more than the customer already has.
///
/// `--no-owner` and `--no-acl`: the database was owned by a role that the target does
/// not belong to. `--role` is the target's own, so that the application owns its tables
/// and can alter and drop them. It already owns the schema, from when the target was
/// made.
#[must_use]
pub fn copy_script(
    (source_host, source_database, reader): (&str, &str, &str),
    (target_host, target_database, writer): (&str, &str, &str),
    target_role: &str,
) -> String {
    format!(
        r#"set -eu
export PGPASSWORD="$READER_PASSWORD"
pg_dump --no-owner --no-acl --format=custom \
  -h {source_host} -U {reader} -d {source_database} -f /tmp/dump.pgc

export PGPASSWORD="$WRITER_PASSWORD"
pg_restore --no-owner --no-acl --exit-on-error --role={target_role} \
  -h {target_host} -U {writer} -d {target_database} /tmp/dump.pgc
echo "restored {source_database} into {target_database}"
"#
    )
}

/// The Job that copies a restored database, in two steps that do not share a password.
fn copy_job(namespace: &str, restore: &PendingRestore) -> Result<Job> {
    let name = copy_job_name(restore.id);
    let reader = naming::restore_reader(restore.id);
    let writer = naming::restore_writer(restore.id);
    let logins = naming::restore_passwords(restore.id);
    let recovered = recovery_cluster_name(restore.id);
    let source_host = format!("{recovered}-rw");
    let setup = reader_script(&source_host, &reader, &restore.source_role);
    let script = copy_script(
        (&source_host, &restore.source_database, &reader),
        (
            &format!("{}-rw", restore.target_cluster),
            &restore.target_database,
            &writer,
        ),
        &restore.target_role,
    );
    let restore_id = restore.id;
    let password = |variable: &str, secret: &str, key: &str| {
        json!({
            "name": variable,
            "valueFrom": { "secretKeyRef": { "name": secret, "key": key } }
        })
    };
    let container = |name: &str, script: &str, env: serde_json::Value| {
        json!({
            "name": name,
            "image": "postgres:18-alpine",
            "command": ["sh", "-ec"],
            "args": [script],
            "env": env,
            "securityContext": {
                "allowPrivilegeEscalation": false,
                "capabilities": { "drop": ["ALL"] }
            },
            "resources": {
                "requests": { "cpu": "100m", "memory": "128Mi" },
                "limits": { "memory": "512Mi" }
            }
        })
    };

    serde_json::from_value(json!({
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
                    "automountServiceAccountToken": false,
                    // Finished before the copy starts, and the only one with the
                    // superuser's password.
                    "initContainers": [container("reader", &setup, json!([
                        password("PGPASSWORD", &format!("{recovered}-superuser"), "password"),
                        password("READER_PASSWORD", &logins, "reader"),
                    ]))],
                    "containers": [container("copy", &script, json!([
                        password("READER_PASSWORD", &logins, "reader"),
                        password("WRITER_PASSWORD", &logins, "writer"),
                    ]))]
                }
            }
        }
    }))
    .context("building the copy job")
}

/// Starts the copy from the recovered database into the live one.
///
/// A Job rather than work done inside this process. It needs `pg_dump` and `psql`,
/// which the steward's own image has no business carrying, and it needs to stream a
/// database between two clusters without that traffic passing through a worker whose
/// restart would abandon it half-written.
pub async fn ensure_copy_job(
    client: &kube::Client,
    admin_url: &str,
    namespace: &str,
    restore: &PendingRestore,
) -> Result<()> {
    let name = copy_job_name(restore.id);
    let api: Api<Job> = Api::namespaced(client.clone(), namespace);

    if api
        .get_opt(&name)
        .await
        .context("reading the copy job")?
        .is_some()
    {
        return Ok(());
    }

    // These go into scripts as they are.
    for identifier in [
        &restore.source_database,
        &restore.source_role,
        &restore.target_database,
        &restore.target_role,
    ] {
        if !naming::is_safe_identifier(identifier) {
            bail!("refusing to restore with the name {identifier:?}");
        }
    }

    let writer = naming::restore_writer(restore.id);
    let logins = naming::restore_passwords(restore.id);
    let passwords = match cluster::get_secret(client, namespace, &logins).await? {
        Some(passwords) => passwords,
        None => {
            let passwords = BTreeMap::from([
                ("reader".to_owned(), secrets::password()),
                ("writer".to_owned(), secrets::password()),
            ]);
            cluster::put_secret(client, namespace, &logins, &passwords).await?;
            passwords
        }
    };
    let admin = checks::connect(admin_url).await?;
    provision::create_writer(
        &admin,
        &writer,
        passwords
            .get("writer")
            .context("the restore's writer has no password")?,
        &restore.target_role,
    )
    .await?;

    let job = copy_job(namespace, restore)?;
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

/// Removes what the copy logged in with. The reader goes with the recovered cluster.
pub async fn forget_logins(
    client: &kube::Client,
    admin_url: &str,
    namespace: &str,
    restore_id: Uuid,
) -> Result<()> {
    let admin = checks::connect(admin_url).await?;
    provision::drop_writer(&admin, &naming::restore_writer(restore_id)).await?;
    cluster::delete_secret(client, namespace, &naming::restore_passwords(restore_id)).await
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

    #[test]
    fn only_the_setup_uses_the_superuser_and_never_in_a_customers_database() {
        let setup = reader_script("source", "rst_r", "app_x");
        assert!(setup.contains("-U postgres -d postgres"));
        assert!(!setup.contains("db_"));

        let copy = copy_script(
            ("source", "db_x", "rst_r"),
            ("target", "db_y", "rst_w"),
            "app_y",
        );
        assert!(!copy.contains("postgres"), "{copy}");
    }

    #[test]
    fn the_step_that_handles_a_customers_database_has_no_superuser_password() {
        let restore = PendingRestore {
            id: Uuid::new_v4(),
            source_database: "db_x".to_owned(),
            source_role: "app_x".to_owned(),
            source_cluster: "tenant-shared".to_owned(),
            recovery_target: Utc::now(),
            target_datastore_id: Uuid::new_v4(),
            target_status: "available".to_owned(),
            target_cluster: "tenant-shared".to_owned(),
            target_database: "db_y".to_owned(),
            target_role: "app_y".to_owned(),
        };
        let pod = copy_job("ryokai-data", &restore)
            .expect("a job")
            .spec
            .and_then(|spec| spec.template.spec)
            .expect("a pod");
        let secrets = |containers: &[k8s_openapi::api::core::v1::Container]| {
            containers
                .iter()
                .flat_map(|container| container.env.iter().flatten())
                .map(|variable| {
                    let source = variable.value_from.as_ref().expect("from a secret");
                    source
                        .secret_key_ref
                        .as_ref()
                        .expect("a secret")
                        .name
                        .clone()
                })
                .collect::<Vec<_>>()
        };

        let logins = naming::restore_passwords(restore.id);
        assert_eq!(secrets(&pod.containers), [logins.clone(), logins.clone()]);
        // And nothing else could give it one.
        assert_eq!(pod.automount_service_account_token, Some(false));
        assert!(pod.volumes.is_none());
        assert!(pod.containers.iter().all(|c| c.env_from.is_none()));

        // The setup's is the recovered cluster's, never the live one's.
        assert_eq!(
            secrets(&pod.init_containers.expect("a setup step")),
            [
                format!("{}-superuser", recovery_cluster_name(restore.id)),
                logins
            ]
        );
    }
}
