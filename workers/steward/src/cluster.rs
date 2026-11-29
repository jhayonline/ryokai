//! What the steward writes into Kubernetes.
//!
//! Two objects per datastore, besides those for restores and for release checks, which
//! go when they are over. The connection Secret in the
//! environment's own namespace, and the NetworkPolicy in the data namespace that
//! admits that environment.
//!
//! The controller remains the only writer of everything else in a tenant namespace.
//! These two are the steward's because they are the two it alone knows the contents
//! of: it generated the password, and it decided which cluster the database landed
//! on. Ownership is split by object, not by namespace, which is the only split that
//! keeps two writers from overwriting one another.

use crate::naming;
use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use k8s_openapi::api::core::v1::Secret;
use k8s_openapi::api::networking::v1::{
    NetworkPolicy, NetworkPolicyIngressRule, NetworkPolicyPeer, NetworkPolicyPort,
    NetworkPolicySpec,
};
use k8s_openapi::apimachinery::pkg::apis::meta::v1::LabelSelector;
use k8s_openapi::apimachinery::pkg::util::intstr::IntOrString;
use kube::Client;
use kube::api::{Api, ListParams, Patch, PatchParams};
use kube::core::{ApiResource, DynamicObject, GroupVersionKind};
use std::collections::BTreeMap;
use uuid::Uuid;

/// Server-side apply, under one field manager, so repeated passes converge rather
/// than conflict — the same discipline the controller uses.
fn manager() -> PatchParams {
    PatchParams::apply("ryokai-steward").force()
}

/// Adds or replaces one datastore's entry in the environment's connection Secret.
///
/// Read-modify-write rather than a plain apply, because the Secret holds every
/// datastore an environment has and a full apply would delete the others. The read is
/// why this is not idempotent in the strict sense: two stewards provisioning two
/// datastores for the same environment at the same instant could lose one. One
/// steward runs, and a lost entry is repaired on the next pass by the same code that
/// would have written it.
pub async fn put_connection(
    client: &Client,
    namespace: &str,
    variable: &str,
    url: &str,
) -> Result<()> {
    let api: Api<Secret> = Api::namespaced(client.clone(), namespace);

    let mut entries: BTreeMap<String, String> = api
        .get_opt(naming::CONNECTION_SECRET)
        .await
        .context("reading the environment's connection secret")?
        .and_then(|secret| secret.data)
        .map(|data| {
            data.into_iter()
                .filter_map(|(key, value)| {
                    String::from_utf8(value.0).ok().map(|value| (key, value))
                })
                .collect()
        })
        .unwrap_or_default();

    entries.insert(variable.to_owned(), url.to_owned());

    let secret = Secret {
        metadata: kube::api::ObjectMeta {
            name: Some(naming::CONNECTION_SECRET.to_owned()),
            namespace: Some(namespace.to_owned()),
            labels: Some(BTreeMap::from([(
                "app.kubernetes.io/managed-by".to_owned(),
                "ryokai-steward".to_owned(),
            )])),
            ..kube::api::ObjectMeta::default()
        },
        string_data: Some(entries),
        ..Secret::default()
    };

    api.patch(
        naming::CONNECTION_SECRET,
        &manager(),
        &Patch::Apply(&secret),
    )
    .await
    .context("writing the environment's connection secret")?;

    Ok(())
}

/// Takes one variable out of the environment's connection secret.
///
/// A merge patch naming the key as `null`, not an apply without it. The entries are
/// written as `stringData`, which the API server folds into `data` and never records
/// as owned by this manager, so an apply that leaves a key out removes nothing: the
/// connection string of a dropped database stayed in the application's environment.
pub async fn remove_connection(client: &Client, namespace: &str, variable: &str) -> Result<()> {
    let api: Api<Secret> = Api::namespaced(client.clone(), namespace);

    let Some(existing) = api
        .get_opt(naming::CONNECTION_SECRET)
        .await
        .context("reading the environment's connection secret")?
    else {
        return Ok(());
    };
    if !existing
        .data
        .as_ref()
        .is_some_and(|data| data.contains_key(variable))
    {
        return Ok(());
    }

    api.patch(
        naming::CONNECTION_SECRET,
        &PatchParams::default(),
        &Patch::Merge(removal(variable)),
    )
    .await
    .context("removing a variable from the environment's connection secret")?;

    Ok(())
}

/// The merge patch that deletes one key of a Secret's data and touches nothing else.
fn removal(variable: &str) -> serde_json::Value {
    let mut data = serde_json::Map::new();
    data.insert(variable.to_owned(), serde_json::Value::Null);
    serde_json::json!({ "data": data })
}

/// Writes a Secret that is the steward's alone, whole.
pub async fn put_secret(
    client: &Client,
    namespace: &str,
    name: &str,
    values: &BTreeMap<String, String>,
) -> Result<()> {
    let secret = Secret {
        metadata: kube::api::ObjectMeta {
            name: Some(name.to_owned()),
            namespace: Some(namespace.to_owned()),
            labels: Some(BTreeMap::from([(
                "app.kubernetes.io/managed-by".to_owned(),
                "ryokai-steward".to_owned(),
            )])),
            ..kube::api::ObjectMeta::default()
        },
        string_data: Some(values.clone()),
        ..Secret::default()
    };

    Api::<Secret>::namespaced(client.clone(), namespace)
        .patch(name, &manager(), &Patch::Apply(&secret))
        .await
        .with_context(|| format!("writing the secret {name}"))?;
    Ok(())
}

/// Reads a Secret, if there is one.
pub async fn get_secret(
    client: &Client,
    namespace: &str,
    name: &str,
) -> Result<Option<BTreeMap<String, String>>> {
    let secret = Api::<Secret>::namespaced(client.clone(), namespace)
        .get_opt(name)
        .await
        .with_context(|| format!("reading the secret {name}"))?;

    secret
        .map(|secret| {
            secret
                .data
                .unwrap_or_default()
                .into_iter()
                .map(|(key, value)| Ok((key, String::from_utf8(value.0)?)))
                .collect()
        })
        .transpose()
}

pub async fn delete_secret(client: &Client, namespace: &str, name: &str) -> Result<()> {
    gone(
        Api::<Secret>::namespaced(client.clone(), namespace)
            .delete(name, &kube::api::DeleteParams::default())
            .await,
    )
    .with_context(|| format!("deleting the secret {name}"))
}

/// Already gone is the outcome wanted.
pub fn gone<T>(deleted: kube::Result<T>) -> kube::Result<()> {
    match deleted {
        Ok(_) => Ok(()),
        Err(kube::Error::Api(response)) if response.code == 404 => Ok(()),
        Err(error) => Err(error),
    }
}

/// How a Job ended, or why it failed. None while it has not.
#[must_use]
pub fn job_outcome(job: &k8s_openapi::api::batch::v1::Job) -> Option<Result<(), String>> {
    let status = job.status.as_ref()?;
    if status.succeeded.unwrap_or(0) > 0 {
        return Some(Ok(()));
    }
    let failed = status
        .conditions
        .iter()
        .flatten()
        .find(|condition| condition.type_ == "Failed" && condition.status == "True")?;
    Some(Err(failed
        .message
        .clone()
        .or_else(|| failed.reason.clone())
        .unwrap_or_else(|| "it did not finish".to_owned())))
}

/// Admits one environment's namespace to the data namespace.
///
/// The data namespace denies all ingress, so this policy is the entire reason a
/// customer's application can reach its database at all. It names the environment's
/// namespace by label rather than by name, because the label is what the controller
/// stamps and a namespace recreated under the same name keeps it.
///
/// Note what it does not do: it admits the namespace to the *cluster*, not to one
/// database. Postgres roles are what separate one customer's database from another's,
/// and this is the outer lock — the one that means a stolen connection string is
/// useless from anywhere except the environment it was issued to.
pub async fn admit_environment(
    client: &Client,
    data_namespace: &str,
    datastore_id: Uuid,
    environment_namespace: &str,
) -> Result<()> {
    let api: Api<NetworkPolicy> = Api::namespaced(client.clone(), data_namespace);
    let name = naming::policy_name(datastore_id);

    let policy = NetworkPolicy {
        metadata: kube::api::ObjectMeta {
            name: Some(name.clone()),
            namespace: Some(data_namespace.to_owned()),
            labels: Some(BTreeMap::from([
                (
                    "app.kubernetes.io/managed-by".to_owned(),
                    "ryokai-steward".to_owned(),
                ),
                ("ryokai.dev/datastore".to_owned(), datastore_id.to_string()),
            ])),
            ..kube::api::ObjectMeta::default()
        },
        spec: Some(NetworkPolicySpec {
            // Every pod in the data namespace. A shared cluster has one Service and
            // the policy is about who may reach it, not about which instance answers.
            pod_selector: Some(LabelSelector::default()),
            policy_types: Some(vec!["Ingress".to_owned()]),
            ingress: Some(vec![NetworkPolicyIngressRule {
                from: Some(vec![NetworkPolicyPeer {
                    namespace_selector: Some(LabelSelector {
                        match_labels: Some(BTreeMap::from([(
                            "kubernetes.io/metadata.name".to_owned(),
                            environment_namespace.to_owned(),
                        )])),
                        ..LabelSelector::default()
                    }),
                    ..NetworkPolicyPeer::default()
                }]),
                // Both engines' ports. One policy per datastore rather than per
                // engine, because an environment with a database and a cache would
                // otherwise need two policies saying the same thing about the same
                // namespace — and the narrowing that matters is which namespace, not
                // which port.
                ports: Some(vec![
                    NetworkPolicyPort {
                        port: Some(IntOrString::Int(5432)),
                        protocol: Some("TCP".to_owned()),
                        ..NetworkPolicyPort::default()
                    },
                    NetworkPolicyPort {
                        port: Some(IntOrString::Int(6379)),
                        protocol: Some("TCP".to_owned()),
                        ..NetworkPolicyPort::default()
                    },
                ]),
            }]),
            egress: None,
        }),
    };

    api.patch(&name, &manager(), &Patch::Apply(&policy))
        .await
        .context("admitting an environment to the data namespace")?;

    Ok(())
}

/// One completed physical backup of a cluster.
#[derive(Debug, Clone)]
pub struct ClusterBackup {
    /// Where it is in object storage, as the operator reports it.
    pub object_key: String,
    /// Scheduled or asked for by hand, which matters: a restore drill that only ever
    /// exercises manual backups has not tested the nightly ones.
    pub kind: String,
    pub started_at: DateTime<Utc>,
    pub completed_at: DateTime<Utc>,
}

/// The backups of one cluster that actually finished.
///
/// An incomplete backup is excluded, not reported as pending. The restore screen
/// reads these, and offering a moment that cannot be recovered to is worse than
/// offering nothing — the customer finds out at the point of using it.
pub async fn completed_backups(
    client: &Client,
    namespace: &str,
    cluster: &str,
) -> Result<Vec<ClusterBackup>> {
    let resource =
        ApiResource::from_gvk(&GroupVersionKind::gvk("postgresql.cnpg.io", "v1", "Backup"));

    let api: Api<DynamicObject> = Api::namespaced_with(client.clone(), namespace, &resource);

    let all = api
        .list(&ListParams::default())
        .await
        .context("listing the operator's backups")?;

    let mut backups = Vec::new();

    for object in all {
        let spec_cluster = object
            .data
            .get("spec")
            .and_then(|spec| spec.get("cluster"))
            .and_then(|c| c.get("name"))
            .and_then(serde_json::Value::as_str);

        if spec_cluster != Some(cluster) {
            continue;
        }

        let Some(status) = object.data.get("status") else {
            continue;
        };

        if status.get("phase").and_then(serde_json::Value::as_str) != Some("completed") {
            continue;
        }

        let text = |key: &str| {
            status
                .get(key)
                .and_then(serde_json::Value::as_str)
                .map(str::to_owned)
        };

        let (Some(id), Some(path), Some(server), Some(started), Some(stopped)) = (
            text("backupId"),
            text("destinationPath"),
            text("serverName"),
            text("startedAt"),
            text("stoppedAt"),
        ) else {
            continue;
        };

        let parse = |value: &str| {
            DateTime::parse_from_rfc3339(value)
                .map(|at| at.with_timezone(&Utc))
                .ok()
        };

        let (Some(started_at), Some(completed_at)) = (parse(&started), parse(&stopped)) else {
            continue;
        };

        // A ScheduledBackup stamps the backups it creates with its own name. Anything
        // without that owner was asked for by a person.
        let scheduled = object
            .metadata
            .owner_references
            .as_ref()
            .is_some_and(|owners| owners.iter().any(|owner| owner.kind == "ScheduledBackup"));

        backups.push(ClusterBackup {
            object_key: format!("{path}/{server}/base/{id}"),
            kind: if scheduled { "scheduled" } else { "manual" }.to_owned(),
            started_at,
            completed_at,
        });
    }

    Ok(backups)
}

/// Withdraws the admission. Called when a datastore goes away.
pub async fn withdraw_environment(
    client: &Client,
    data_namespace: &str,
    datastore_id: Uuid,
) -> Result<()> {
    let api: Api<NetworkPolicy> = Api::namespaced(client.clone(), data_namespace);

    api.delete(
        &naming::policy_name(datastore_id),
        &kube::api::DeleteParams::default(),
    )
    .await
    .map(|_| ())
    .or_else(|error| match error {
        // Already gone is the outcome wanted.
        kube::Error::Api(response) if response.code == 404 => Ok(()),
        other => Err(other),
    })
    .context("withdrawing an environment's admission")?;

    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn removing_a_variable_nulls_exactly_that_key() {
        assert_eq!(
            super::removal("MAIN_DATABASE_URL"),
            serde_json::json!({ "data": { "MAIN_DATABASE_URL": null } })
        );
    }
}
