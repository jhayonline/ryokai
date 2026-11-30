//! Data for a release's check, so that it never uses the real thing.
//!
//! A release is started in a private copy before its environment is switched to it.
//! Starting it runs the customer's code, and that often changes the database. So the
//! copy is given databases of its own, copied from the real ones, and empty caches. If
//! the release fails, nothing the live application uses has changed.
//!
//! Three rules:
//!
//! - **Never the real data instead.** If a copy cannot be made the release fails, and
//!   what is live stays. Conductor does not start a check until this says it is ready,
//!   and never gives one the real connection strings.
//! - **Always deleted.** Each check is recorded before anything is made for it, and
//!   stays recorded until all of it is gone.
//! - **Never as the superuser.** A database holds functions its customer wrote, and
//!   restoring one can run them. `--role` is no protection, because a function can reset
//!   it. So it is read by a role that can reach only that database, and written by one
//!   that owns only the copy.
//!
//! Driven across passes, like a restore, so that one large copy holds up nobody else.

use crate::{
    cluster, metrics, naming, provision, secrets,
    store::{CheckSource, FinishedCheck, Store, WaitingCheck},
};
use anyhow::{Context, Result};
use k8s_openapi::api::batch::v1::Job;
use kube::api::{Api, DeleteParams, PostParams};
use serde_json::json;
use std::collections::BTreeMap;
use uuid::Uuid;

/// The longest one database may take to copy, in seconds.
const COPY_DEADLINE_SECONDS: i64 = 900;

/// How much may be copied. Copies share a disk with every customer's database, and if
/// that fills up they all stop.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// The most one release's databases may come to.
    pub bytes: i64,
    /// How many releases may have copies at a time. The rest wait, and that time does
    /// not count towards their check.
    pub at_once: i64,
}

/// Where checks' data is made.
#[derive(Clone, Copy)]
pub struct Cluster<'a> {
    pub kube: &'a kube::Client,
    pub admin_url: &'a str,
    pub cache_admin_url: &'a str,
    pub data_namespace: &'a str,
    pub shared_cluster: &'a str,
}

// By hand, because two of these hold passwords.
impl std::fmt::Debug for Cluster<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Cluster")
            .field("data_namespace", &self.data_namespace)
            .field("shared_cluster", &self.shared_cluster)
            .finish_non_exhaustive()
    }
}

/// How far making a check's data has got.
enum Progress {
    Working,
    Ready,
    /// It cannot be made. Why, for the customer, and whether that can never change by
    /// trying again.
    Failed {
        reason: String,
        refused: bool,
    },
}

/// Deletes the data of checks that are over, then makes it for those waiting.
///
/// In that order, so that room is made before it is used. One check's error does not
/// stop the others, and is tried again: a check that waits too long is failed by the
/// release step.
pub async fn pass(
    store: &Store,
    cluster: &Cluster<'_>,
    region: &str,
    limits: Limits,
    gauges: &metrics::Metrics,
) -> Result<()> {
    for check in store.finished_checks(region).await? {
        match remove(cluster, &check).await {
            Ok(()) => store.check_removed(check.deployment_id).await?,
            Err(error) => {
                gauges.check_errors.add(1);
                tracing::error!(
                    deployment = %check.deployment_id,
                    "could not delete a check's data: {error:#}"
                );
            }
        }
    }

    let waiting = store.waiting_checks(region).await?;
    gauges.checks_waiting.set(waiting.len() as u64);
    let mut with_data = store.checks_with_data(region).await?;

    for check in waiting {
        if !check.started {
            if with_data >= limits.at_once {
                continue;
            }
            store.start_check(&check, region).await?;
            with_data += 1;
        }

        match prepare(store, cluster, &check, limits).await {
            Ok(Progress::Working) => {}
            Ok(Progress::Ready) => {
                store.check_ready(check.deployment_id).await?;
                tracing::info!(deployment = %check.deployment_id, "a check's data is ready");
            }
            Ok(Progress::Failed { reason, refused }) => {
                store
                    .check_failed(check.deployment_id, &reason, refused)
                    .await?;
                tracing::warn!(
                    deployment = %check.deployment_id,
                    reason,
                    "a check's data cannot be made"
                );
            }
            Err(error) => {
                gauges.check_errors.add(1);
                tracing::error!(
                    deployment = %check.deployment_id,
                    "could not make a check's data: {error:#}"
                );
            }
        }
    }

    gauges
        .check_copies
        .set(u64::try_from(with_data).unwrap_or(0));
    Ok(())
}

/// Takes one check's data one step further. Every step can be repeated.
async fn prepare(
    store: &Store,
    cluster: &Cluster<'_>,
    check: &WaitingCheck,
    limits: Limits,
) -> Result<Progress> {
    let sources = store.check_sources(check.environment_id).await?;
    let passwords = passwords(cluster, check.deployment_id, &sources).await?;

    // Only what there were passwords made for, which is what there was at the start.
    // One added since is left out: the application cannot have been relying on it.
    let copies: Vec<(&CheckSource, String, &str)> = sources
        .iter()
        .filter_map(|source| {
            let copy = naming::check_copy(check.deployment_id, source.id);
            let password = passwords.get(&copy)?;
            Some((source, copy, password.as_str()))
        })
        .collect();

    let (databases, caches): (Vec<_>, Vec<_>) = copies
        .iter()
        .partition(|(source, _, _)| source.engine != "valkey");

    if !databases.is_empty() {
        let admin = connect(cluster.admin_url).await?;
        let progress =
            copy_databases(cluster, &admin, check, &databases, &passwords, limits).await?;
        if !matches!(progress, Progress::Ready) {
            return Ok(progress);
        }
    }

    let mut connections = BTreeMap::new();
    for (source, copy, password) in databases {
        let host = format!(
            "{}-rw.{}.svc.cluster.local",
            source.cluster_name, cluster.data_namespace
        );
        connections.insert(
            naming::variable_name(&source.name, &source.engine),
            secrets::postgres_url(copy, password, &host, copy),
        );
    }
    for (source, copy, password) in caches {
        provision::ensure_valkey_user(cluster.cache_admin_url, copy, password, copy).await?;
        let host = format!(
            "{}.{}.svc.cluster.local",
            naming::CACHE_SERVICE,
            cluster.data_namespace
        );
        connections.insert(
            naming::variable_name(&source.name, &source.engine),
            secrets::valkey_url(copy, password, &host),
        );
        connections.insert(
            format!("{}_PREFIX", source.name.to_uppercase()),
            format!("{copy}:"),
        );
    }

    cluster::put_secret(
        cluster.kube,
        &ryokai_shared::naming::environment_namespace(check.environment_id),
        &ryokai_shared::naming::check_datastore_secret(check.deployment_id),
        &connections,
    )
    .await?;

    Ok(Progress::Ready)
}

/// The passwords of a check's copies, made the first time and read back after that.
///
/// Kept in the data namespace, never in Postgres, and deleted with the copies.
async fn passwords(
    cluster: &Cluster<'_>,
    deployment_id: Uuid,
    sources: &[CheckSource],
) -> Result<BTreeMap<String, String>> {
    let name = naming::check_passwords(deployment_id);
    if let Some(passwords) =
        cluster::get_secret(cluster.kube, cluster.data_namespace, &name).await?
    {
        return Ok(passwords);
    }

    let mut passwords = BTreeMap::new();
    for source in sources {
        let copy = naming::check_copy(deployment_id, source.id);
        if source.engine != "valkey" {
            passwords.insert(naming::check_reader(&copy), secrets::password());
        }
        passwords.insert(copy, secrets::password());
    }
    cluster::put_secret(cluster.kube, cluster.data_namespace, &name, &passwords).await?;
    Ok(passwords)
}

/// Starts the Jobs that have not been, and says whether they have all finished.
async fn copy_databases(
    cluster: &Cluster<'_>,
    admin: &tokio_postgres::Client,
    check: &WaitingCheck,
    databases: &[&(&CheckSource, String, &str)],
    passwords: &BTreeMap<String, String>,
    limits: Limits,
) -> Result<Progress> {
    let jobs: Api<Job> = Api::namespaced(cluster.kube.clone(), cluster.data_namespace);
    let mut working = false;

    for (source, copy, password) in databases {
        let name = naming::check_job(copy);
        let Some(job) = jobs.get_opt(&name).await.context("reading a copy's Job")? else {
            if source.cluster_name != cluster.shared_cluster {
                return Ok(Progress::Failed {
                    reason: format!(
                        "the database \"{}\" is on a server of its own, which Ryokai cannot copy yet",
                        source.name
                    ),
                    refused: true,
                });
            }
            if let Some(reason) = too_large(admin, databases, limits).await? {
                return Ok(Progress::Failed {
                    reason,
                    refused: true,
                });
            }

            let reader = naming::check_reader(copy);
            let reader_password = passwords
                .get(&reader)
                .context("a copy's reader has no password")?;
            make_copy(
                cluster.admin_url,
                admin,
                copy,
                password,
                (&reader, reader_password),
                &source.role_name,
            )
            .await?;
            let job = copy_job(cluster, check.deployment_id, source, copy)?;
            jobs.create(&PostParams::default(), &job)
                .await
                .context("starting a copy's Job")?;
            working = true;
            continue;
        };

        match cluster::job_outcome(&job) {
            None => working = true,
            Some(Ok(())) => provision::drop_reader(admin, &naming::check_reader(copy)).await?,
            Some(Err(why)) => {
                tracing::warn!(job = %name, why, "a copy's Job failed");
                return Ok(Progress::Failed {
                    reason: format!(
                        "Ryokai could not copy the database \"{}\" for it ({why})",
                        source.name
                    ),
                    refused: false,
                });
            }
        }
    }

    Ok(if working {
        Progress::Working
    } else {
        Progress::Ready
    })
}

/// Why a release's databases are too large to copy, if they are.
async fn too_large(
    admin: &tokio_postgres::Client,
    databases: &[&(&CheckSource, String, &str)],
    limits: Limits,
) -> Result<Option<String>> {
    let mut total = 0;
    for (source, _, _) in databases {
        total += provision::database_size(admin, &source.database_name).await?;
    }
    let megabytes = |bytes: i64| bytes / (1024 * 1024);
    Ok((total > limits.bytes).then(|| {
        format!(
            "its databases come to {} MB, and Ryokai can copy at most {} MB for a check",
            megabytes(total),
            megabytes(limits.bytes)
        )
    }))
}

/// Makes an empty database for a copy, its owner, and the role that reads the real one.
pub async fn make_copy(
    admin_url: &str,
    admin: &tokio_postgres::Client,
    copy: &str,
    password: &str,
    (reader, reader_password): (&str, &str),
    source_role: &str,
) -> Result<()> {
    provision::create_postgres(admin, copy, copy, password).await?;
    let inside = connect(&provision::swap_database(admin_url, copy)?).await?;
    provision::harden_postgres(&inside, copy).await?;
    provision::create_reader(admin, reader, reader_password, source_role).await
}

/// Copies one database into another.
///
/// Straight from one to the other, so the data is never written anywhere else. It stops
/// waiting for a lock after a minute: the live application's own changes would queue
/// behind it.
#[must_use]
pub fn copy_script(host: &str, source: &str, copy: &str) -> String {
    let reader = naming::check_reader(copy);
    format!(
        r#"set -euo pipefail
PGPASSWORD="$READER_PASSWORD" pg_dump --no-owner --no-acl --no-publications \
  --no-subscriptions --lock-wait-timeout=60000 --format=custom \
  -h {host} -U {reader} -d {source} |
PGPASSWORD="$COPY_PASSWORD" pg_restore --no-owner --no-acl --exit-on-error \
  -h {host} -U {copy} -d {copy}
"#
    )
}

fn copy_job(
    cluster: &Cluster<'_>,
    deployment_id: Uuid,
    source: &CheckSource,
    copy: &str,
) -> Result<Job> {
    let host = format!("{}-rw", source.cluster_name);
    let password = |key: &str| {
        json!({ "secretKeyRef": {
            "name": naming::check_passwords(deployment_id),
            "key": key,
        }})
    };

    serde_json::from_value(json!({
        "apiVersion": "batch/v1",
        "kind": "Job",
        "metadata": {
            "name": naming::check_job(copy),
            "namespace": cluster.data_namespace,
            "labels": {
                "app.kubernetes.io/managed-by": "ryokai-steward",
                "ryokai.dev/checking-deployment": deployment_id.to_string(),
            }
        },
        "spec": {
            // Once. A second attempt would restore over what the first left.
            "backoffLimit": 0,
            "activeDeadlineSeconds": COPY_DEADLINE_SECONDS,
            "template": { "spec": {
                "restartPolicy": "Never",
                "automountServiceAccountToken": false,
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
                    "command": ["sh", "-c"],
                    "args": [copy_script(&host, &source.database_name, copy)],
                    "env": [
                        { "name": "PGSSLMODE", "value": "require" },
                        {
                            "name": "READER_PASSWORD",
                            "valueFrom": password(&naming::check_reader(copy))
                        },
                        { "name": "COPY_PASSWORD", "valueFrom": password(copy) }
                    ],
                    "securityContext": {
                        "allowPrivilegeEscalation": false,
                        "readOnlyRootFilesystem": true,
                        "capabilities": { "drop": ["ALL"] }
                    },
                    "resources": {
                        "requests": { "cpu": "100m", "memory": "128Mi" },
                        "limits": { "memory": "512Mi" }
                    }
                }]
            }}
        }
    }))
    .context("building a copy's Job")
}

/// Deletes everything made for a check. Every step can be repeated.
async fn remove(cluster: &Cluster<'_>, check: &FinishedCheck) -> Result<()> {
    let deployment_id = check.deployment_id;

    // The Jobs first, so that none is still copying into what is about to go. One that
    // is still stopping cannot log in to anything once the roles are gone.
    let jobs: Api<Job> = Api::namespaced(cluster.kube.clone(), cluster.data_namespace);
    let made = kube::api::ListParams::default()
        .labels(&format!("ryokai.dev/checking-deployment={deployment_id}"));
    for job in jobs.list(&made).await.context("listing a check's Jobs")? {
        if let Some(name) = job.metadata.name {
            cluster::gone(jobs.delete(&name, &DeleteParams::background()).await)
                .context("deleting a check's Job")?;
        }
    }

    let admin = connect(cluster.admin_url).await?;
    provision::drop_check(&admin, deployment_id).await?;
    provision::drop_check_caches(cluster.cache_admin_url, deployment_id).await?;

    cluster::delete_secret(
        cluster.kube,
        &ryokai_shared::naming::environment_namespace(check.environment_id),
        &ryokai_shared::naming::check_datastore_secret(deployment_id),
    )
    .await?;
    cluster::delete_secret(
        cluster.kube,
        cluster.data_namespace,
        &naming::check_passwords(deployment_id),
    )
    .await
}

/// Connects to the shared cluster as its administrator. The connection closes when the client is dropped.
pub(crate) async fn connect(url: &str) -> Result<tokio_postgres::Client> {
    let (client, connection) = tokio_postgres::connect(url, tokio_postgres::NoTls)
        .await
        .context("connecting to the shared cluster as administrator")?;
    tokio::spawn(async move {
        if let Err(error) = connection.await {
            tracing::debug!(%error, "administrative connection closed");
        }
    });
    Ok(client)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn every_name_made_for_a_check_fits_and_is_found_by_its_prefix() {
        let (deployment, datastore) = (Uuid::new_v4(), Uuid::new_v4());
        let copy = naming::check_copy(deployment, datastore);
        let reader = naming::check_reader(&copy);

        for name in [&copy, &reader] {
            assert!(naming::is_safe_identifier(name), "{name}");
            assert!(name.starts_with(&naming::check_prefix(deployment)));
        }
        assert!(naming::check_job(&copy).len() <= 63);
        assert_ne!(copy, naming::check_copy(deployment, Uuid::new_v4()));

        // Deleting by that prefix can reach neither another check nor a real database.
        let prefix = naming::check_prefix(deployment);
        assert!(!naming::check_copy(Uuid::new_v4(), datastore).starts_with(&prefix));
        assert!(!naming::database_name(deployment).starts_with(&prefix));
        assert!(!naming::role_name(deployment).starts_with(&prefix));
    }

    #[test]
    fn a_copy_never_uses_the_superuser() {
        let script = copy_script("host", "db_x", "chk_x");
        assert!(!script.contains("postgres"), "{script}");
        assert!(!script.contains("--role"), "{script}");
    }
}
