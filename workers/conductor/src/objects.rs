//! Builds the Kubernetes objects for one environment.
//!
//! Pure functions from a `desired::Environment` to objects, so every decision here —
//! which labels select which pods, what the network policy permits, where a pod may
//! be scheduled — is testable without a cluster. The reconciler's only job is then to
//! apply what these return.

use crate::desired::{Check, Environment, Process};
use crate::naming;
use crate::sizes;
use k8s_openapi::api::apps::v1::{
    Deployment, DeploymentSpec, DeploymentStrategy, RollingUpdateDeployment,
};
use k8s_openapi::api::core::v1::{
    Capabilities, Container, ContainerPort, EnvFromSource, EnvVar, EnvVarSource, HTTPGetAction,
    LimitRange, LimitRangeItem, LimitRangeSpec, Namespace, Pod, PodSecurityContext, PodSpec,
    PodTemplateSpec, Probe, ResourceQuota, ResourceQuotaSpec, SeccompProfile, Secret,
    SecretEnvSource, SecretKeySelector, SecurityContext, Service, ServicePort, ServiceSpec,
    TCPSocketAction,
};
use k8s_openapi::api::networking::v1::{
    HTTPIngressPath, HTTPIngressRuleValue, IPBlock, Ingress, IngressBackend, IngressRule,
    IngressServiceBackend, IngressSpec, IngressTLS, NetworkPolicy, NetworkPolicyEgressRule,
    NetworkPolicyIngressRule, NetworkPolicyPeer, NetworkPolicyPort, NetworkPolicySpec,
    ServiceBackendPort,
};
use k8s_openapi::apimachinery::pkg::api::resource::Quantity;
use k8s_openapi::apimachinery::pkg::apis::meta::v1::{LabelSelector, ObjectMeta};
use k8s_openapi::apimachinery::pkg::util::intstr::IntOrString;
use std::collections::{BTreeMap, BTreeSet};

/// The port every tenant process is expected to listen on.
///
/// Fixed platform-wide and injected as `PORT`, which is the convention every
/// buildpack-produced image already follows. A per-app port would be one more thing
/// to configure in a product whose proposition is not configuring things.
pub const CONTAINER_PORT: i32 = 8080;

/// Where tenant workloads are allowed to run.
///
/// ARCHITECTURE §9: a customer's runaway process must not be able to starve the API
/// server. The control-plane node carries a taint this never tolerates; the selector
/// is the other half, so a pod would still not land there if the taint were removed.
/// On the pod template: which managed datastores were ready when it was written.
pub const DATASTORES_ANNOTATION: &str = "ryokai.dev/datastores";

/// On the pod template: when a customer last asked for fresh pods.
pub const RESTART_ANNOTATION: &str = "ryokai.dev/restart-requested";

const TENANT_POOL_LABEL: &str = "ryokai.dev/pool";
const TENANT_POOL: &str = "tenant";

const MANAGED_BY: &str = "ryokai-conductor";

/// The namespace Traefik runs in, and the only source of tenant ingress traffic.
const INGRESS_NAMESPACE: &str = "kube-system";

/// Labels on every object belonging to an environment.
#[must_use]
pub fn environment_labels(env: &Environment) -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "app.kubernetes.io/managed-by".to_owned(),
            MANAGED_BY.to_owned(),
        ),
        (
            "ryokai.dev/workspace".to_owned(),
            env.workspace_id.to_string(),
        ),
        (
            "ryokai.dev/environment".to_owned(),
            env.environment_id.to_string(),
        ),
    ])
}

/// Labels selecting the pods of one process.
///
/// Deliberately excludes the revision. A Deployment's selector is immutable after
/// creation, so naming the revision in it would make every deploy a delete and
/// recreate instead of a rolling update — and would take the environment down in
/// between.
#[must_use]
pub fn process_selector(env: &Environment, process: &Process) -> BTreeMap<String, String> {
    BTreeMap::from([
        (
            "ryokai.dev/environment".to_owned(),
            env.environment_id.to_string(),
        ),
        (
            "ryokai.dev/process".to_owned(),
            process.process_type.clone(),
        ),
    ])
}

/// What restarts the pods when it changes, other than the revision: a managed
/// datastore becoming ready or going away, so they pick up its connection string, and
/// a customer's retry.
///
/// An environment with neither has no annotations at all, and one that gains this code
/// but has neither does not restart.
fn pod_annotations(env: &Environment) -> Option<BTreeMap<String, String>> {
    let annotations: BTreeMap<String, String> = [
        (DATASTORES_ANNOTATION, &env.datastores),
        (RESTART_ANNOTATION, &env.restart),
    ]
    .into_iter()
    .filter(|(_, value)| !value.is_empty())
    .map(|(name, value)| (name.to_owned(), value.clone()))
    .collect();

    (!annotations.is_empty()).then_some(annotations)
}

fn pod_labels(env: &Environment, process: &Process) -> BTreeMap<String, String> {
    let mut labels = process_selector(env, process);
    labels.extend(environment_labels(env));
    // On the pod template only, which is what makes a new revision roll the pods.
    labels.insert(
        "ryokai.dev/revision".to_owned(),
        env.revision_id.to_string(),
    );
    labels.insert(
        "app.kubernetes.io/name".to_owned(),
        process.process_type.clone(),
    );
    labels
}

fn meta(env: &Environment, name: &str) -> ObjectMeta {
    ObjectMeta {
        name: Some(name.to_owned()),
        namespace: Some(naming::namespace(env.environment_id)),
        labels: Some(environment_labels(env)),
        ..ObjectMeta::default()
    }
}

#[must_use]
pub fn namespace(env: &Environment) -> Namespace {
    let mut labels = environment_labels(env);

    // Pod Security admission at its strictest: no privileged containers, no host
    // namespaces, no host paths, must run as non-root. Buildpack images already
    // satisfy this; one that does not is refused at admission rather than discovered
    // in an incident.
    for key in ["enforce", "audit", "warn"] {
        labels.insert(
            format!("pod-security.kubernetes.io/{key}"),
            "restricted".to_owned(),
        );
    }
    labels.insert(
        "pod-security.kubernetes.io/enforce-version".to_owned(),
        "latest".to_owned(),
    );

    Namespace {
        metadata: ObjectMeta {
            name: Some(naming::namespace(env.environment_id)),
            labels: Some(labels),
            ..ObjectMeta::default()
        },
        ..Namespace::default()
    }
}

#[must_use]
pub fn resource_quota(env: &Environment) -> ResourceQuota {
    // Always with room for a check, which runs beside everything else and may be of a
    // larger size. Not only while there is one: once it passes, its pod counts until it
    // has stopped, which can take half a minute, and the new version's pod has to fit
    // beside that and the one it replaces. Without room it is refused, and the switch
    // waits.
    let check = env
        .check
        .iter()
        .filter_map(|check| check.release.web())
        .chain(env.web())
        .map(|web| sizes::resolve(&web.size))
        .max_by_key(|size| size.memory_mi);
    let check_pods = i32::from(check.is_some());

    let total = env.processes.iter().fold(
        sizes::Size {
            memory_mi: 0,
            cpu_milli: 0,
        },
        |acc, process| {
            let size = sizes::resolve(&process.size);
            let replicas = u32::try_from(process.replica_ceiling.max(1)).unwrap_or(1);
            sizes::Size {
                memory_mi: acc.memory_mi + size.memory_mi * replicas,
                cpu_milli: acc.cpu_milli + size.cpu_milli * replicas,
            }
        },
    );

    let total = check.iter().fold(total, |acc, size| sizes::Size {
        memory_mi: acc.memory_mi + size.memory_mi,
        cpu_milli: acc.cpu_milli + size.cpu_milli,
    });

    let pods: i32 = env
        .processes
        .iter()
        .map(|p| p.replica_ceiling.max(1))
        .sum::<i32>()
        + check_pods;

    ResourceQuota {
        metadata: meta(env, "environment"),
        spec: Some(ResourceQuotaSpec {
            hard: Some(sizes::quota_for(total, pods)),
            ..ResourceQuotaSpec::default()
        }),
        ..ResourceQuota::default()
    }
}

/// Defaults and ceilings for any container in the namespace.
///
/// The quota bounds the namespace in total; this bounds one container. Without it a
/// pod created with no limits at all is admitted and then competes with everything
/// else on the node until the quota notices.
#[must_use]
pub fn limit_range(env: &Environment) -> LimitRange {
    let largest = env
        .processes
        .iter()
        .map(|p| sizes::resolve(&p.size))
        .max_by_key(|s| s.memory_mi)
        .unwrap_or(sizes::resolve("nano"));

    let default = sizes::resolve("nano");

    LimitRange {
        metadata: meta(env, "container-defaults"),
        spec: Some(LimitRangeSpec {
            limits: vec![LimitRangeItem {
                type_: "Container".to_owned(),
                default: Some(quantities(default)),
                default_request: Some(quantities(default)),
                max: Some(quantities(largest)),
                ..LimitRangeItem::default()
            }],
        }),
    }
}

fn quantities(size: sizes::Size) -> BTreeMap<String, Quantity> {
    BTreeMap::from([
        ("cpu".to_owned(), Quantity(format!("{}m", size.cpu_milli))),
        (
            "memory".to_owned(),
            Quantity(format!("{}Mi", size.memory_mi)),
        ),
    ])
}

/// The tenant boundary, as four policies.
///
/// Split rather than combined because Kubernetes unions permissive rules: a
/// default-deny policy plus narrowly scoped allow policies reads as a list of exactly
/// what is permitted, and each can be reasoned about on its own.
#[must_use]
pub fn network_policies(env: &Environment) -> Vec<NetworkPolicy> {
    let all_pods = LabelSelector::default();

    let deny_everything = NetworkPolicy {
        metadata: meta(env, "default-deny"),
        spec: Some(NetworkPolicySpec {
            pod_selector: Some(all_pods.clone()),
            policy_types: Some(vec!["Ingress".to_owned(), "Egress".to_owned()]),
            ..NetworkPolicySpec::default()
        }),
    };

    let from_ingress_controller = NetworkPolicy {
        metadata: meta(env, "allow-ingress-controller"),
        spec: Some(NetworkPolicySpec {
            pod_selector: Some(all_pods.clone()),
            policy_types: Some(vec!["Ingress".to_owned()]),
            ingress: Some(vec![NetworkPolicyIngressRule {
                from: Some(vec![
                    NetworkPolicyPeer {
                        namespace_selector: Some(LabelSelector {
                            match_labels: Some(BTreeMap::from([(
                                "kubernetes.io/metadata.name".to_owned(),
                                INGRESS_NAMESPACE.to_owned(),
                            )])),
                            ..LabelSelector::default()
                        }),
                        ..NetworkPolicyPeer::default()
                    },
                    // A sleeping application is reached through the sleeper's
                    // interceptor, so the request arrives from its namespace rather
                    // than from the ingress controller's. Without this the first
                    // visitor after an idle period is held, woken, and then refused
                    // by the policy — which looks exactly like a broken wake.
                    NetworkPolicyPeer {
                        namespace_selector: Some(LabelSelector {
                            match_labels: Some(BTreeMap::from([(
                                "ryokai.dev/role".to_owned(),
                                "sleeper".to_owned(),
                            )])),
                            ..LabelSelector::default()
                        }),
                        ..NetworkPolicyPeer::default()
                    },
                ]),
                ports: Some(vec![NetworkPolicyPort {
                    port: Some(IntOrString::Int(CONTAINER_PORT)),
                    protocol: Some("TCP".to_owned()),
                    ..NetworkPolicyPort::default()
                }]),
            }]),
            ..NetworkPolicySpec::default()
        }),
    };

    // DNS has to be allowed explicitly and before the internet rule below, because
    // that rule excludes the private ranges the cluster's own DNS service lives in.
    let to_dns = NetworkPolicy {
        metadata: meta(env, "allow-dns"),
        spec: Some(NetworkPolicySpec {
            pod_selector: Some(all_pods.clone()),
            policy_types: Some(vec!["Egress".to_owned()]),
            egress: Some(vec![NetworkPolicyEgressRule {
                to: Some(vec![NetworkPolicyPeer {
                    namespace_selector: Some(LabelSelector {
                        match_labels: Some(BTreeMap::from([(
                            "kubernetes.io/metadata.name".to_owned(),
                            "kube-system".to_owned(),
                        )])),
                        ..LabelSelector::default()
                    }),
                    pod_selector: Some(LabelSelector {
                        match_labels: Some(BTreeMap::from([(
                            "k8s-app".to_owned(),
                            "kube-dns".to_owned(),
                        )])),
                        ..LabelSelector::default()
                    }),
                    ..NetworkPolicyPeer::default()
                }]),
                ports: Some(vec![
                    NetworkPolicyPort {
                        port: Some(IntOrString::Int(53)),
                        protocol: Some("UDP".to_owned()),
                        ..NetworkPolicyPort::default()
                    },
                    NetworkPolicyPort {
                        port: Some(IntOrString::Int(53)),
                        protocol: Some("TCP".to_owned()),
                        ..NetworkPolicyPort::default()
                    },
                ]),
            }]),
            ..NetworkPolicySpec::default()
        }),
    };

    // The managed datastores, for the same reason DNS needs naming: the internet rule
    // below excludes the private ranges, and the shared cluster's Service address is
    // inside them.
    //
    // Written for every environment, including the ones with no database. It is not a
    // way in: the data namespace denies all ingress and the steward adds one policy
    // per datastore admitting exactly the environment that owns it, so an environment
    // without one can open a socket to nothing. Two locks, held by two components,
    // and this is only the outer one — which is why the controller does not have to
    // know which environments have databases.
    let to_datastores = NetworkPolicy {
        metadata: meta(env, "allow-datastores"),
        spec: Some(NetworkPolicySpec {
            pod_selector: Some(all_pods.clone()),
            policy_types: Some(vec!["Egress".to_owned()]),
            egress: Some(vec![NetworkPolicyEgressRule {
                to: Some(vec![NetworkPolicyPeer {
                    namespace_selector: Some(LabelSelector {
                        match_labels: Some(BTreeMap::from([(
                            "ryokai.dev/role".to_owned(),
                            "tenant-data".to_owned(),
                        )])),
                        ..LabelSelector::default()
                    }),
                    ..NetworkPolicyPeer::default()
                }]),
                // The two ports a managed datastore answers on, and no others. A
                // tenant has no business reaching anything else in that namespace,
                // and naming them keeps a future service there from becoming
                // reachable by every customer the day it is added.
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
            ..NetworkPolicySpec::default()
        }),
    };

    let to_internet = NetworkPolicy {
        metadata: meta(env, "allow-internet"),
        spec: Some(NetworkPolicySpec {
            pod_selector: Some(all_pods),
            policy_types: Some(vec!["Egress".to_owned()]),
            egress: Some(vec![NetworkPolicyEgressRule {
                to: Some(vec![NetworkPolicyPeer {
                    ip_block: Some(IPBlock {
                        cidr: "0.0.0.0/0".to_owned(),
                        except: Some(vec![
                            // The cluster's own pods, services and nodes. Without
                            // these a tenant could reach another tenant's pod IP
                            // directly and bypass every namespace boundary above.
                            "10.0.0.0/8".to_owned(),
                            "172.16.0.0/12".to_owned(),
                            "192.168.0.0/16".to_owned(),
                            // The cloud metadata endpoint. Reachable, it hands any
                            // tenant pod the node's own instance credentials — which
                            // is the single worst thing on this list to leave open.
                            "169.254.0.0/16".to_owned(),
                        ]),
                    }),
                    ..NetworkPolicyPeer::default()
                }]),
                ports: None,
            }]),
            ..NetworkPolicySpec::default()
        }),
    };

    vec![
        deny_everything,
        from_ingress_controller,
        to_dns,
        to_datastores,
        to_internet,
    ]
}

/// The environment's variables, as a Secret.
///
/// This is the only place plaintext exists: the store decrypts the bundle, this
/// writes it, and nothing reads it back. Returns None when there are no variables, so
/// an empty Secret is not created and then mounted for no reason.
#[must_use]
pub fn secret(env: &Environment, name: &str) -> Option<Secret> {
    let values = env.env_vars.as_ref()?;
    if values.is_empty() {
        return None;
    }

    Some(Secret {
        metadata: meta(env, name),
        string_data: Some(values.clone()),
        type_: Some("Opaque".to_owned()),
        ..Secret::default()
    })
}

/// The Secret a process's pods should read their variables from, or `None` if the
/// revision has none. A reference to a Secret that does not exist stops a pod starting.
///
/// One for each set of variables. A container reads its variables each time it starts,
/// so when every revision shared one Secret, a working pod that restarted during a
/// release read the new revision's. If those were what was wrong, it broke too.
///
/// `live` is the Deployment as the cluster has it. One already running this revision
/// from the shared Secret goes on doing so until its next release, because changing
/// the name restarts the pods, and that would be every customer's at once. It is safe:
/// the shared Secret has this revision's variables, and no other revision writes to it.
#[must_use]
pub fn variables_secret(env: &Environment, live: Option<&Deployment>) -> Option<String> {
    let variables = env.variables_id?;
    if env.env_vars.as_ref()?.is_empty() {
        return None;
    }

    let shared =
        live.and_then(|live| live.spec.as_ref())
            .map(|spec| &spec.template)
            .is_some_and(|template| {
                let revision = template
                    .metadata
                    .as_ref()
                    .and_then(|metadata| metadata.labels.as_ref())
                    .and_then(|labels| labels.get("ryokai.dev/revision"));

                revision == Some(&env.revision_id.to_string())
                    && template.spec.as_ref().is_some_and(|pod| {
                        secrets_read(pod).any(|name| name == naming::SHARED_SECRET)
                    })
            });

    Some(if shared {
        naming::SHARED_SECRET.to_owned()
    } else {
        naming::variables_secret(variables)
    })
}

/// The Secrets a pod's containers take their environment from.
fn secrets_read(pod: &PodSpec) -> impl Iterator<Item = &str> {
    pod.containers
        .iter()
        .flat_map(|container| container.env_from.iter().flatten())
        .filter_map(|source| source.secret_ref.as_ref())
        .map(|secret| secret.name.as_str())
}

/// Whether a Deployment has finished rolling out, so that no pod of an earlier version
/// is running or could be started again.
fn rolled_out(deployment: &Deployment) -> bool {
    let (Some(spec), Some(status)) = (&deployment.spec, &deployment.status) else {
        return false;
    };
    let wanted = spec.replicas.unwrap_or(1);

    status.observed_generation.is_some()
        && status.observed_generation >= deployment.metadata.generation
        && status.replicas.unwrap_or(0) == wanted
        && status.updated_replicas.unwrap_or(0) == wanted
        && status.available_replicas.unwrap_or(0) == wanted
}

/// On a check's pod: the deployment it checks.
pub const CHECKING_LABEL: &str = "ryokai.dev/checking-deployment";

/// A copy of the web process as a release would run it, to see whether it starts.
///
/// The same image, command, size and probes, and the same network policies, so that it
/// can fail in the same ways. Its process label is its own: the Service
/// does not select it, so it gets no traffic, and the environment's own Deployment and
/// the sleeper leave it alone.
///
/// Except that it must also answer the revision's release check page, if it has one.
/// Only the customer's code knows what it depends on, so a password it does not use
/// until later is found only if that page uses it. Asked after the ordinary probe
/// has passed, and never of pods that serve: a database that is briefly down would
/// take every one of them out of service.
///
/// Only the web process. A worker has no probe to pass, and a second one would start
/// taking jobs.
///
/// Starting it runs the customer's code, which often changes the database. So it never
/// gets the real datastores' connection strings, only those of its own copies, and it
/// is not started until they are ready. Its variables are [`check_variables`]. They are
/// in a Secret of its own, returned with it, which must be applied first.
///
/// One pod at a time, and a new one for each deployment, so that one check is never
/// decided by a pod left from another. None while suspended.
#[must_use]
pub fn check(env: &Environment) -> Option<(Secret, Deployment)> {
    let check = env.check.as_ref()?;
    let release = &check.release;
    let web = release.web()?;

    if !check.datastores.is_empty() && !check.data_ready {
        return None;
    }

    let name = naming::check_variables_secret(check.deployment_id, release.revision_id);
    let (variables, copied) = check_variables(check);
    let secret = Secret {
        metadata: meta(release, &name),
        string_data: Some(variables),
        type_: Some("Opaque".to_owned()),
        ..Secret::default()
    };

    let mut copy = deployment(release, web, Some(&name));
    copy.metadata.name = Some(naming::CHECK.to_owned());

    let datastores = naming::check_datastore_secret(check.deployment_id);
    for container in &mut copy.spec.as_mut()?.template.spec.as_mut()?.containers {
        let sources = container.env_from.get_or_insert_default();
        sources.retain(|source| {
            source
                .secret_ref
                .as_ref()
                .is_none_or(|secret| secret.name != naming::DATASTORE_SECRET)
        });
        if !check.datastores.is_empty() {
            // First, as the real one is. Required: without it, the pod must not start.
            sources.insert(
                0,
                EnvFromSource {
                    secret_ref: Some(SecretEnvSource {
                        name: datastores.clone(),
                        optional: Some(false),
                    }),
                    ..EnvFromSource::default()
                },
            );
        }

        let variables = container.env.get_or_insert_default();
        variables.push(EnvVar {
            name: "RYOKAI_RELEASE_CHECK".to_owned(),
            value: Some("1".to_owned()),
            ..EnvVar::default()
        });
        variables.extend(copied.iter().map(|(name, key)| EnvVar {
            name: name.clone(),
            value_from: Some(EnvVarSource {
                secret_key_ref: Some(SecretKeySelector {
                    name: datastores.clone(),
                    key: key.clone(),
                    // One being removed has no copy. The variable is then not set.
                    optional: Some(true),
                }),
                ..EnvVarSource::default()
            }),
            ..EnvVar::default()
        }));
    }

    let spec = copy.spec.as_mut()?;
    spec.replicas = Some(i32::from(!env.suspended));
    spec.strategy = Some(DeploymentStrategy {
        type_: Some("Recreate".to_owned()),
        rolling_update: None,
    });

    if !release.release_check_path.is_empty() {
        for container in &mut spec.template.spec.as_mut()?.containers {
            container.readiness_probe = Some(Probe {
                http_get: Some(HTTPGetAction {
                    path: Some(release.release_check_path.clone()),
                    port: IntOrString::Int(CONTAINER_PORT),
                    ..HTTPGetAction::default()
                }),
                period_seconds: Some(5),
                // Longer than the ordinary probe's: it asks other services.
                timeout_seconds: Some(10),
                failure_threshold: Some(3),
                ..Probe::default()
            });
        }
    }

    let process = ("ryokai.dev/process".to_owned(), naming::CHECK.to_owned());
    spec.selector
        .match_labels
        .get_or_insert_default()
        .extend([process.clone()]);
    spec.template
        .metadata
        .get_or_insert_default()
        .labels
        .get_or_insert_default()
        .extend([
            process,
            (
                "app.kubernetes.io/name".to_owned(),
                naming::CHECK.to_owned(),
            ),
            (CHECKING_LABEL.to_owned(), check.deployment_id.to_string()),
        ]);

    Some((secret, copy))
}

/// A check's variables: the revision's, with the customer's values for checks in place
/// of any with the same name. And those that must come from its own datastores instead,
/// each with the variable it is a copy of.
///
/// Those are for customers who have put a real connection string in a variable of their
/// own, because many frameworks only look for `DATABASE_URL`. It is known by the name of
/// the database or role in it, which nothing else has. A URL is replaced by the check's
/// own. Part of one, such as a user name, has nothing to be replaced with, so it is
/// left out: the check fails, rather than use the real data.
fn check_variables(check: &Check) -> (BTreeMap<String, String>, Vec<(String, String)>) {
    let mut variables = check.release.env_vars.clone().unwrap_or_default();
    variables.extend(check.values.clone());

    let mut copied = Vec::new();
    variables.retain(|name, value| {
        let real = check.datastores.iter().find(|datastore| {
            [&datastore.database_name, &datastore.role_name]
                .into_iter()
                .any(|real| !real.is_empty() && value.contains(real.as_str()))
        });
        if let Some(real) = real
            && value.contains("://")
            && *name != real.variable
        {
            copied.push((name.clone(), real.variable.clone()));
        }
        real.is_none()
    });
    (variables, copied)
}

/// Which of a namespace's Secrets are sets of variables that nothing needs any more.
///
/// None while any Deployment is still rolling out, even if no pod reads them: if a
/// working pod of the earlier version is lost, the cluster starts another, and that one
/// needs its Secret. Afterwards, those no Deployment or pod reads. They are written
/// again if a rollback needs them.
#[must_use]
pub fn unused_variables_secrets(
    secrets: &[String],
    deployments: &[Deployment],
    pods: &[Pod],
) -> Vec<String> {
    if !deployments.iter().all(rolled_out) {
        return Vec::new();
    }

    let read: BTreeSet<&str> = deployments
        .iter()
        .filter_map(|deployment| deployment.spec.as_ref()?.template.spec.as_ref())
        .chain(pods.iter().filter_map(|pod| pod.spec.as_ref()))
        .flat_map(secrets_read)
        .collect();

    secrets
        .iter()
        .filter(|name| naming::is_variables_secret(name) && !read.contains(name.as_str()))
        .cloned()
        .collect()
}

#[must_use]
pub fn deployment(env: &Environment, process: &Process, variables: Option<&str>) -> Deployment {
    let size = sizes::resolve(&process.size);

    let mut env_vars = vec![
        // Injected rather than expected: an app has to be told where to listen, and
        // PORT is the convention every buildpack already honours.
        EnvVar {
            name: "PORT".to_owned(),
            value: Some(CONTAINER_PORT.to_string()),
            ..EnvVar::default()
        },
        EnvVar {
            name: "RYOKAI_ENVIRONMENT".to_owned(),
            value: Some(env.environment_name.clone()),
            ..EnvVar::default()
        },
        EnvVar {
            name: "RYOKAI_REVISION".to_owned(),
            value: Some(env.revision_version.to_string()),
            ..EnvVar::default()
        },
    ];
    env_vars.sort_by(|a, b| a.name.cmp(&b.name));

    // Always probed, never skipped. An empty path means "check the port is listening"
    // rather than "do not check": a readiness-gated cut-over is only as good as the
    // readiness signal, and a pod with no probe is ready the instant its container
    // starts — which is some way before it can serve anything.
    //
    // A TCP probe is the weakest honest signal and the only one that works for every
    // framework. Asking for a page is better when the application is known to answer
    // at a path, and wrong when it returns 404 there, which would restart a perfectly
    // healthy pod forever.
    let probe = Probe {
        http_get: (!env.health_check_path.is_empty()).then(|| HTTPGetAction {
            path: Some(env.health_check_path.clone()),
            port: IntOrString::Int(CONTAINER_PORT),
            ..HTTPGetAction::default()
        }),
        tcp_socket: env.health_check_path.is_empty().then(|| TCPSocketAction {
            port: IntOrString::Int(CONTAINER_PORT),
            ..TCPSocketAction::default()
        }),
        initial_delay_seconds: Some(2),
        period_seconds: Some(5),
        timeout_seconds: Some(3),
        failure_threshold: Some(3),
        ..Probe::default()
    };

    // The same question, asked far more often, and only until it is first answered.
    //
    // This is where a cold start's seconds were going. A sleeping application's pod
    // was scheduled instantly and had its container running inside a second, then sat
    // there for six more: the readiness probe's first attempt at two seconds came a
    // fraction too early, and the next one was five seconds behind it. Seven seconds
    // measured, six of them spent waiting for a probe rather than for anything to
    // start. The image was already on the node — the pull was never the cost.
    //
    // A startup probe takes over that window. Once it succeeds the readiness probe
    // resumes at its ordinary cadence, so the cost of asking every second is paid
    // only while somebody is waiting. Thirty failures allows a slow runtime half a
    // minute to come up, which is longer than the old probe would have allowed.
    let startup = Probe {
        period_seconds: Some(1),
        initial_delay_seconds: Some(0),
        failure_threshold: Some(30),
        ..probe.clone()
    };

    let container = Container {
        name: process.process_type.clone(),
        image: Some(env.image_ref.clone()),
        command: (!process.command.is_empty()).then(|| {
            vec![
                "/bin/sh".to_owned(),
                "-c".to_owned(),
                process.command.clone(),
            ]
        }),
        ports: Some(vec![ContainerPort {
            container_port: CONTAINER_PORT,
            name: Some("http".to_owned()),
            protocol: Some("TCP".to_owned()),
            ..ContainerPort::default()
        }]),
        env: Some(env_vars),
        // Two sources, in this order, and the order is the policy.
        //
        // The datastore connection strings come first and the customer's own
        // variables second, so a customer who sets `MAIN_DATABASE_URL` by hand
        // overrides what the platform injected. That is the right way round: the
        // platform's value is a default for a database it manages, and somebody
        // pointing their application at a database they run themselves is a decision,
        // not a mistake to be silently undone on the next deploy.
        //
        // The datastore secret is optional because most environments have none. A
        // required reference to a Secret that does not exist leaves every pod stuck
        // in CreateContainerConfigError, which is a confusing way to say "this
        // project has no database".
        env_from: Some(
            [
                Some(EnvFromSource {
                    secret_ref: Some(SecretEnvSource {
                        name: naming::DATASTORE_SECRET.to_owned(),
                        optional: Some(true),
                    }),
                    ..EnvFromSource::default()
                }),
                variables.map(|name| EnvFromSource {
                    secret_ref: Some(SecretEnvSource {
                        name: name.to_owned(),
                        optional: Some(false),
                    }),
                    ..EnvFromSource::default()
                }),
            ]
            .into_iter()
            .flatten()
            .collect(),
        ),
        resources: Some(size.requirements()),
        // Only the web process is probed: a worker has no endpoint to ask, and a
        // probe against one would kill it for failing to answer a question it was
        // never given.
        readiness_probe: (process.process_type == "web").then(|| probe.clone()),
        startup_probe: (process.process_type == "web").then(|| startup.clone()),
        liveness_probe: None,
        security_context: Some(SecurityContext {
            allow_privilege_escalation: Some(false),
            capabilities: Some(Capabilities {
                drop: Some(vec!["ALL".to_owned()]),
                add: None,
            }),
            privileged: Some(false),
            ..SecurityContext::default()
        }),
        ..Container::default()
    };

    Deployment {
        metadata: meta(env, &naming::deployment(&process.process_type)),
        spec: Some(DeploymentSpec {
            // Absent when the sleeper owns it, so server-side apply does not claim the
            // field and then fight KEDA's autoscaler for it every pass.
            replicas: env.replicas_for(process),
            selector: LabelSelector {
                match_labels: Some(process_selector(env, process)),
                ..LabelSelector::default()
            },
            strategy: Some(DeploymentStrategy {
                type_: Some("RollingUpdate".to_owned()),
                rolling_update: Some(RollingUpdateDeployment {
                    // Nothing goes away until the replacement is ready, which is what
                    // makes a deploy with a failing probe keep serving the old one.
                    max_unavailable: Some(IntOrString::Int(0)),
                    max_surge: Some(IntOrString::Int(1)),
                }),
            }),
            template: PodTemplateSpec {
                metadata: Some(ObjectMeta {
                    labels: Some(pod_labels(env, process)),
                    annotations: pod_annotations(env),
                    ..ObjectMeta::default()
                }),
                spec: Some(PodSpec {
                    containers: vec![container],
                    node_selector: Some(BTreeMap::from([(
                        TENANT_POOL_LABEL.to_owned(),
                        TENANT_POOL.to_owned(),
                    )])),
                    // A tenant pod has no reason to talk to the Kubernetes API, so it
                    // is not given a token that would let it try.
                    automount_service_account_token: Some(false),
                    security_context: Some(PodSecurityContext {
                        run_as_non_root: Some(true),
                        seccomp_profile: Some(SeccompProfile {
                            type_: "RuntimeDefault".to_owned(),
                            localhost_profile: None,
                        }),
                        ..PodSecurityContext::default()
                    }),
                    termination_grace_period_seconds: Some(30),
                    ..PodSpec::default()
                }),
            },
            ..DeploymentSpec::default()
        }),
        ..Deployment::default()
    }
}

#[must_use]
pub fn service(env: &Environment, web: &Process) -> Service {
    Service {
        metadata: meta(env, naming::SERVICE),
        spec: Some(ServiceSpec {
            selector: Some(process_selector(env, web)),
            ports: Some(vec![ServicePort {
                name: Some("http".to_owned()),
                port: 80,
                target_port: Some(IntOrString::Int(CONTAINER_PORT)),
                protocol: Some("TCP".to_owned()),
                ..ServicePort::default()
            }]),
            type_: Some("ClusterIP".to_owned()),
            ..ServiceSpec::default()
        }),
        ..Service::default()
    }
}

/// Where the sleeper's interceptor lives, as a name a tenant namespace can resolve.
const INTERCEPTOR_HOST: &str = "keda-add-ons-http-interceptor-proxy.keda.svc.cluster.local";
const INTERCEPTOR_PORT: i32 = 8080;

/// An ExternalName standing in for the interceptor.
///
/// An Ingress may only name a Service in its own namespace, and the interceptor runs
/// in the platform's. Rather than copy an interceptor into every tenant namespace —
/// one more pod per customer, for a component that is already shared — this is a DNS
/// alias the Ingress can legally point at.
#[must_use]
pub fn interceptor_service(env: &Environment) -> Service {
    Service {
        metadata: meta(env, naming::INTERCEPTOR),
        spec: Some(ServiceSpec {
            type_: Some("ExternalName".to_owned()),
            external_name: Some(INTERCEPTOR_HOST.to_owned()),
            ports: Some(vec![ServicePort {
                name: Some("http".to_owned()),
                port: INTERCEPTOR_PORT,
                ..ServicePort::default()
            }]),
            ..ServiceSpec::default()
        }),
        ..Service::default()
    }
}

/// Tells the sleeper which Deployment a hostname belongs to.
///
/// Built as plain JSON rather than a generated type: it is one custom resource from
/// one add-on, and deriving a Rust type for it would bind this code to a schema that
/// belongs to somebody else's release cycle.
///
/// `min: 0` is the whole feature. `scaledownPeriod` is the environment's own idle
/// threshold, which is why the number a customer sets in their profile is the number
/// that decides when their application goes quiet.
#[must_use]
pub fn http_scaled_object(env: &Environment, base_domain: &str) -> serde_json::Value {
    let hosts: Vec<String> = std::iter::once(naming::hostname(
        &env.environment_name,
        &env.project_slug,
        &env.workspace_slug,
        env.environment_id,
        base_domain,
    ))
    .chain(env.custom_hostnames.iter().cloned())
    .collect();

    let ceiling = env
        .web()
        .map_or(1, |process| process.replica_ceiling.max(1));

    serde_json::json!({
        "apiVersion": "http.keda.sh/v1alpha1",
        "kind": "HTTPScaledObject",
        "metadata": {
            "name": naming::SCALED_OBJECT,
            "namespace": naming::namespace(env.environment_id),
            "labels": environment_labels(env),
        },
        "spec": {
            // Every name this environment answers on, not just the platform's own.
            // The interceptor routes by Host header and 404s anything it was not
            // told about — so a custom domain missing here reaches Traefik, reaches
            // the interceptor, and gets a 404 instead of waking the application.
            // The certificate and the Ingress rule are both correct at that point,
            // which makes it a confusing failure to look at.
            "hosts": hosts,
            "scaleTargetRef": {
                "name": naming::deployment("web"),
                "kind": "Deployment",
                "apiVersion": "apps/v1",
                "service": naming::SERVICE,
                "port": 80,
            },
            // One keeps it awake, and wakes it if it is asleep.
            "replicas": { "min": i32::from(env.keep_awake), "max": ceiling },
            "scaledownPeriod": env.idle_threshold_seconds,
        }
    })
}

#[must_use]
pub fn ingress(
    env: &Environment,
    base_domain: &str,
    ingress_class: &str,
    certificate_issuer: &str,
) -> Ingress {
    // Everything except the names that redirect. Those get an Ingress of their own
    // below, because a redirect is a Traefik middleware attached by annotation and
    // annotations apply to a whole Ingress — so a single object cannot serve one
    // name and redirect another.
    let serves: Vec<String> = env.serving_hostnames();

    let host = naming::hostname(
        &env.environment_name,
        &env.project_slug,
        &env.workspace_slug,
        env.environment_id,
        base_domain,
    );

    // The platform's own name, then every custom one this Ingress is for.
    //
    // Unverified names never reach here. An Ingress rule for a name nobody proved
    // they own would have this cluster answering for somebody else's domain the
    // moment its DNS happened to point here.
    let hosts: Vec<String> = std::iter::once(host)
        .chain(serves.iter().cloned())
        .collect();

    // Each custom name needs its own certificate; the platform's own is covered by
    // the wildcard the ingress controller serves by default. One Secret per hostname
    // rather than one for all of them, because they are issued independently and a
    // single Secret would make one slow issuance hold up every other name.
    let tls = (!serves.is_empty()).then(|| {
        serves
            .iter()
            .map(|hostname| IngressTLS {
                hosts: Some(vec![hostname.clone()]),
                secret_name: Some(naming::certificate_secret(hostname)),
            })
            .collect()
    });

    let mut metadata = meta(env, naming::INGRESS);

    // cert-manager's ingress-shim watches for this annotation and creates a
    // Certificate for each `tls` entry itself. Asking it this way rather than writing
    // Certificate objects directly means renewal, retry and backoff are its problem,
    // and this controller never holds a private key.
    //
    // Only when there is something to issue. On every other environment the
    // annotation would ask for a certificate covering a name the wildcard already
    // serves, which is a certificate authority's rate limit spent on nothing.
    if !serves.is_empty() {
        metadata.annotations = Some(BTreeMap::from([(
            "cert-manager.io/cluster-issuer".to_owned(),
            certificate_issuer.to_owned(),
        )]));
    }

    Ingress {
        metadata,
        spec: Some(IngressSpec {
            ingress_class_name: Some(ingress_class.to_owned()),
            // The platform's own name has no `tls` entry on purpose: the wildcard
            // certificate is the ingress controller's default, so nothing has to copy
            // a private key into a tenant namespace to serve it.
            tls,
            rules: hosts
                .into_iter()
                .map(|host| IngressRule {
                    host: Some(host),
                    http: Some(HTTPIngressRuleValue {
                        paths: vec![HTTPIngressPath {
                            path: Some("/".to_owned()),
                            path_type: "Prefix".to_owned(),
                            // A sleeping application is reached through the interceptor,
                            // which holds the request while the first replica starts.
                            // Pointing straight at the Service would mean the first
                            // visitor after an idle period got a 502, which is a bug
                            // rather than a feature.
                            backend: IngressBackend {
                                service: Some(IngressServiceBackend {
                                    name: if env.web_sleeps() {
                                        naming::INTERCEPTOR.to_owned()
                                    } else {
                                        naming::SERVICE.to_owned()
                                    },
                                    port: Some(ServiceBackendPort {
                                        number: Some(if env.web_sleeps() {
                                            INTERCEPTOR_PORT
                                        } else {
                                            80
                                        }),
                                        ..ServiceBackendPort::default()
                                    }),
                                }),
                                ..IngressBackend::default()
                            },
                        }],
                    }),
                })
                .collect::<Vec<_>>()
                .into(),
            ..IngressSpec::default()
        }),
        ..Ingress::default()
    }
}

/// The Traefik middleware that sends a non-canonical name to the canonical one.
///
/// A permanent redirect, preserving the path and the query, because that is what a
/// customer means by "www goes to the apex": somebody who bookmarked
/// `www.example.com/pricing` should land on `example.com/pricing` rather than on a
/// home page.
///
/// Permanent rather than temporary so search engines and browsers stop asking, which
/// is the entire point of choosing a canonical name — a temporary redirect leaves two
/// indexed sites and two cookie origins, which is the problem rather than the fix.
#[must_use]
pub fn redirect_middleware(env: &Environment) -> Option<serde_json::Value> {
    let canonical = env.canonical_hostname()?;

    if env.redirecting_hostnames().is_empty() {
        return None;
    }

    Some(serde_json::json!({
        "apiVersion": "traefik.io/v1alpha1",
        "kind": "Middleware",
        "metadata": {
            "name": naming::REDIRECT_MIDDLEWARE,
            "namespace": naming::namespace(env.environment_id),
            "labels": environment_labels(env),
        },
        "spec": {
            "redirectRegex": {
                // Matches the scheme and authority and keeps everything after it.
                // Anchored at the start so a path that happens to contain `://` is
                // carried through rather than treated as a second authority.
                "regex": "^https?://[^/]+(.*)",
                "replacement": format!("https://{canonical}${{1}}"),
                "permanent": true
            }
        }
    }))
}

/// A second Ingress, for the names that redirect.
///
/// Separate from the main one because a Traefik middleware is attached by annotation
/// and an annotation applies to a whole Ingress — so one object cannot serve one name
/// and redirect another.
///
/// These names still need certificates. A redirect is served over HTTPS or it is a
/// browser warning on the way to the right place, which is worse than not redirecting
/// at all.
#[must_use]
pub fn redirect_ingress(
    env: &Environment,
    ingress_class: &str,
    certificate_issuer: &str,
) -> Option<Ingress> {
    let redirecting = env.redirecting_hostnames();

    if redirecting.is_empty() {
        return None;
    }

    let mut metadata = meta(env, naming::REDIRECT_INGRESS);

    metadata.annotations = Some(BTreeMap::from([
        (
            "cert-manager.io/cluster-issuer".to_owned(),
            certificate_issuer.to_owned(),
        ),
        (
            "traefik.ingress.kubernetes.io/router.middlewares".to_owned(),
            format!(
                "{}-{}@kubernetescrd",
                naming::namespace(env.environment_id),
                naming::REDIRECT_MIDDLEWARE
            ),
        ),
    ]));

    Some(Ingress {
        metadata,
        spec: Some(IngressSpec {
            ingress_class_name: Some(ingress_class.to_owned()),
            tls: Some(
                redirecting
                    .iter()
                    .map(|hostname| IngressTLS {
                        hosts: Some(vec![hostname.clone()]),
                        secret_name: Some(naming::certificate_secret(hostname)),
                    })
                    .collect(),
            ),
            rules: Some(
                redirecting
                    .iter()
                    .map(|hostname| IngressRule {
                        host: Some(hostname.clone()),
                        http: Some(HTTPIngressRuleValue {
                            paths: vec![HTTPIngressPath {
                                path: Some("/".to_owned()),
                                path_type: "Prefix".to_owned(),
                                // A backend is required by the schema and never
                                // reached: the middleware answers first. Pointed at
                                // the environment's own Service rather than the
                                // interceptor, so a redirect never wakes a sleeping
                                // application — nobody should pay a cold start to be
                                // told to go somewhere else.
                                backend: IngressBackend {
                                    service: Some(IngressServiceBackend {
                                        name: naming::SERVICE.to_owned(),
                                        port: Some(ServiceBackendPort {
                                            number: Some(80),
                                            ..ServiceBackendPort::default()
                                        }),
                                    }),
                                    ..IngressBackend::default()
                                },
                            }],
                        }),
                    })
                    .collect(),
            ),
            ..IngressSpec::default()
        }),
        ..Ingress::default()
    })
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;
    use crate::desired::Datastore;
    use k8s_openapi::api::apps::v1::DeploymentStatus;

    const VARIABLES: Uuid = Uuid::from_u128(0x801);

    /// A Deployment as a new release writes it.
    fn released(env: &Environment, process: &Process) -> Deployment {
        deployment(env, process, variables_secret(env, None).as_deref())
    }
    use uuid::Uuid;

    fn env() -> Environment {
        Environment {
            workspace_id: Uuid::parse_str("11111111-1111-4111-8111-111111111111").expect("uuid"),
            workspace_slug: "ama-studio".to_owned(),
            project_slug: "checkout".to_owned(),
            environment_id: Uuid::parse_str("22222222-2222-4222-8222-222222222222").expect("uuid"),
            environment_name: "production".to_owned(),
            revision_id: Uuid::parse_str("33333333-3333-4333-8333-333333333333").expect("uuid"),
            revision_version: 7,
            image_ref: "registry.ryokai.test/ama/checkout@sha256:".to_owned() + &"a".repeat(64),
            custom_hostnames: Vec::new(),
            primary_hostname: None,
            health_check_path: "/healthz".to_owned(),
            sleep_eligible: false,
            suspended: false,
            idle_threshold_seconds: 600,
            processes: vec![
                Process {
                    process_type: "web".to_owned(),
                    command: String::new(),
                    size: "micro".to_owned(),
                    replica_floor: 1,
                    replica_ceiling: 3,
                },
                Process {
                    process_type: "worker".to_owned(),
                    command: "bundle exec sidekiq".to_owned(),
                    size: "nano".to_owned(),
                    replica_floor: 1,
                    replica_ceiling: 1,
                },
            ],
            env_vars: Some(BTreeMap::from([
                ("DATABASE_URL".to_owned(), "postgres://…".to_owned()),
                ("SECRET_KEY".to_owned(), "…".to_owned()),
            ])),
            variables_id: Some(VARIABLES),
            release_check_path: String::new(),
            check: None,
            keep_awake: false,
            datastores: String::new(),
            restart: String::new(),
        }
    }

    fn web() -> Process {
        env().web().expect("fixture has a web process").clone()
    }

    #[test]
    fn namespace_enforces_restricted_pod_security() {
        let labels = namespace(&env()).metadata.labels.expect("labels");

        assert_eq!(
            labels.get("pod-security.kubernetes.io/enforce"),
            Some(&"restricted".to_owned())
        );
        // Audit and warn as well, so a workload that would be refused shows up in the
        // logs even if enforcement were ever relaxed.
        assert_eq!(
            labels.get("pod-security.kubernetes.io/audit"),
            Some(&"restricted".to_owned())
        );
        assert_eq!(
            labels.get("pod-security.kubernetes.io/warn"),
            Some(&"restricted".to_owned())
        );
    }

    #[test]
    fn namespace_is_named_from_the_environment_id() {
        let name = namespace(&env()).metadata.name.expect("name");
        assert_eq!(name, format!("ryokai-env-{}", env().environment_id));
    }

    // The single most consequential detail in this file. A Deployment's selector is
    // immutable, so if it named the revision, every deploy would be a delete and
    // recreate — taking the environment down between the two.
    #[test]
    fn deployment_selector_does_not_mention_the_revision() {
        let deployment = released(&env(), &web());
        let selector = deployment
            .spec
            .expect("spec")
            .selector
            .match_labels
            .expect("match labels");

        assert!(selector.contains_key("ryokai.dev/environment"));
        assert!(selector.contains_key("ryokai.dev/process"));
        assert!(
            !selector.contains_key("ryokai.dev/revision"),
            "the selector names the revision, which makes every deploy a recreate"
        );
    }

    #[test]
    fn a_retry_restarts_the_pods_and_nothing_else_does() {
        let template = |env: &Environment| {
            released(env, &web())
                .spec
                .expect("spec")
                .template
                .metadata
                .expect("metadata")
        };

        // Never retried: exactly what it was before retries existed.
        assert_eq!(template(&env()).annotations, None);

        let mut retried = env();
        retried.restart = "1764441000000000".to_owned();
        let first = template(&retried);
        assert_eq!(first.labels, template(&env()).labels);
        assert_eq!(
            first
                .annotations
                .as_ref()
                .and_then(|all| all.get(RESTART_ANNOTATION)),
            Some(&retried.restart)
        );
        assert_eq!(template(&retried), first, "the same retry, seen again");

        // Beside the other reason to restart, not instead of it.
        retried.datastores = "a-database".to_owned();
        assert_eq!(template(&retried).annotations.expect("both").len(), 2);

        retried.restart = "1764441300000000".to_owned();
        assert_ne!(template(&retried), first, "another retry");
    }

    #[test]
    fn pod_template_does_mention_the_revision() {
        // Which is what rolls the pods when a new revision is activated.
        let deployment = released(&env(), &web());
        let labels = deployment
            .spec
            .expect("spec")
            .template
            .metadata
            .expect("template metadata")
            .labels
            .expect("labels");

        assert_eq!(
            labels.get("ryokai.dev/revision"),
            Some(&env().revision_id.to_string())
        );
    }

    #[test]
    fn pods_are_pinned_to_the_tenant_pool() {
        let spec = released(&env(), &web())
            .spec
            .expect("spec")
            .template
            .spec
            .expect("pod");

        assert_eq!(
            spec.node_selector
                .expect("node selector")
                .get(TENANT_POOL_LABEL),
            Some(&TENANT_POOL.to_owned())
        );
    }

    #[test]
    fn pods_get_no_kubernetes_api_token() {
        let spec = released(&env(), &web())
            .spec
            .expect("spec")
            .template
            .spec
            .expect("pod");
        assert_eq!(spec.automount_service_account_token, Some(false));
    }

    #[test]
    fn containers_drop_every_capability_and_cannot_escalate() {
        let spec = released(&env(), &web())
            .spec
            .expect("spec")
            .template
            .spec
            .expect("pod");
        let security = spec.containers[0]
            .security_context
            .clone()
            .expect("security context");

        assert_eq!(security.allow_privilege_escalation, Some(false));
        assert_eq!(security.privileged, Some(false));
        assert_eq!(
            security.capabilities.expect("capabilities").drop,
            Some(vec!["ALL".to_owned()])
        );
    }

    #[test]
    fn a_rolling_update_never_takes_the_last_pod_away_first() {
        let strategy = released(&env(), &web())
            .spec
            .expect("spec")
            .strategy
            .expect("strategy")
            .rolling_update
            .expect("rolling update");

        assert_eq!(strategy.max_unavailable, Some(IntOrString::Int(0)));
        assert_eq!(strategy.max_surge, Some(IntOrString::Int(1)));
    }

    #[test]
    fn a_web_process_with_no_probe_path_still_gets_a_probe() {
        let mut no_path = env();
        no_path.health_check_path = String::new();

        let probe = released(&no_path, &web())
            .spec
            .expect("spec")
            .template
            .spec
            .expect("pod")
            .containers[0]
            .readiness_probe
            .clone()
            .expect("a readiness probe");

        // Without this, a pod is ready the instant its container starts — some way
        // before it can serve anything — and the readiness-gated cut-over means
        // nothing.
        assert!(probe.tcp_socket.is_some());
        assert!(probe.http_get.is_none());
    }

    #[test]
    fn a_probe_path_is_asked_for_over_http() {
        let probe = released(&env(), &web())
            .spec
            .expect("spec")
            .template
            .spec
            .expect("pod")
            .containers[0]
            .readiness_probe
            .clone()
            .expect("a readiness probe");

        assert_eq!(
            probe.http_get.expect("an http probe").path,
            Some("/healthz".to_owned())
        );
        assert!(probe.tcp_socket.is_none());
    }

    #[test]
    fn only_the_web_process_is_probed() {
        let web_deployment = released(&env(), &web());
        let worker = env().processes[1].clone();
        let worker_deployment = released(&env(), &worker);

        let probe_of = |d: Deployment| {
            d.spec.expect("spec").template.spec.expect("pod").containers[0]
                .readiness_probe
                .clone()
        };

        assert!(probe_of(web_deployment).is_some());
        // A worker has no endpoint to ask, and probing one would kill it for failing
        // to answer a question it was never given.
        assert!(probe_of(worker_deployment).is_none());
    }

    #[test]
    fn a_command_is_only_set_when_one_was_given() {
        let web_container = released(&env(), &web())
            .spec
            .expect("spec")
            .template
            .spec
            .expect("pod")
            .containers[0]
            .clone();
        assert!(
            web_container.command.is_none(),
            "an empty command overrode the image's own"
        );

        let worker = env().processes[1].clone();
        let worker_container = released(&env(), &worker)
            .spec
            .expect("spec")
            .template
            .spec
            .expect("pod")
            .containers[0]
            .clone();
        assert!(worker_container.command.is_some());
    }

    #[test]
    fn the_port_is_injected_rather_than_assumed() {
        let container = released(&env(), &web())
            .spec
            .expect("spec")
            .template
            .spec
            .expect("pod")
            .containers[0]
            .clone();

        let port = container
            .env
            .expect("env")
            .into_iter()
            .find(|v| v.name == "PORT")
            .expect("PORT is injected");

        assert_eq!(port.value, Some(CONTAINER_PORT.to_string()));
        assert_eq!(
            container.ports.expect("ports")[0].container_port,
            CONTAINER_PORT
        );
    }

    #[test]
    fn network_policy_denies_everything_by_default() {
        let policies = network_policies(&env());
        let deny = policies
            .iter()
            .find(|p| p.metadata.name.as_deref() == Some("default-deny"))
            .expect("a default-deny policy");

        let spec = deny.spec.clone().expect("spec");
        assert_eq!(
            spec.policy_types,
            Some(vec!["Ingress".to_owned(), "Egress".to_owned()])
        );
        // No rules at all: the allow policies are separate objects, so this one can
        // be read as "nothing, unless something else says so".
        assert!(spec.ingress.is_none());
        assert!(spec.egress.is_none());
    }

    #[test]
    fn egress_to_the_cloud_metadata_endpoint_is_blocked() {
        let policies = network_policies(&env());
        let internet = policies
            .iter()
            .find(|p| p.metadata.name.as_deref() == Some("allow-internet"))
            .expect("an internet policy");

        let except = internet.spec.clone().expect("spec").egress.expect("egress")[0]
            .to
            .clone()
            .expect("peers")[0]
            .ip_block
            .clone()
            .expect("ip block")
            .except
            .expect("exceptions");

        // Reachable, this hands any tenant pod the node's own instance credentials.
        assert!(except.contains(&"169.254.0.0/16".to_owned()));
        // And the cluster's own ranges, or a tenant could reach another tenant's pod
        // IP directly and walk around every namespace boundary.
        assert!(except.contains(&"10.0.0.0/8".to_owned()));
        assert!(except.contains(&"172.16.0.0/12".to_owned()));
        assert!(except.contains(&"192.168.0.0/16".to_owned()));
    }

    #[test]
    fn dns_is_allowed_explicitly() {
        // It has to be: the internet rule excludes the private ranges the cluster's
        // own DNS service lives in, so without this nothing would resolve.
        let policies = network_policies(&env());
        assert!(
            policies
                .iter()
                .any(|p| p.metadata.name.as_deref() == Some("allow-dns")),
            "no DNS egress policy"
        );
    }

    #[test]
    fn the_sleeper_answers_for_every_name_the_ingress_routes() {
        let mut environment = env();
        environment.custom_hostnames = vec!["shop.example.com".to_owned()];

        let scaled = http_scaled_object(&environment, "ryokai.app");
        let hosts = scaled["spec"]["hosts"].as_array().expect("hosts");

        // Found by trying it: the interceptor routes by Host header and 404s anything
        // it was not told about. A custom domain missing here passes Traefik, reaches
        // the interceptor and gets a 404 instead of waking the application — with a
        // correct certificate and a correct Ingress rule either side of it, which is
        // a thoroughly confusing thing to debug.
        assert_eq!(hosts.len(), 2);
        assert!(hosts.iter().any(|host| host == "shop.example.com"));
    }

    #[test]
    fn an_ingress_serves_the_platform_name_and_every_verified_one() {
        let mut environment = env();
        environment.custom_hostnames =
            vec!["shop.example.com".to_owned(), "www.example.com".to_owned()];

        let rules = ingress(&environment, "ryokai.app", "traefik", "ryokai-ca")
            .spec
            .expect("spec")
            .rules
            .expect("rules");

        let hosts: Vec<String> = rules.iter().filter_map(|rule| rule.host.clone()).collect();

        // The platform's own name stays. A customer who adds a domain has not given
        // up the URL their deploy pipeline and their colleagues already use.
        assert_eq!(hosts.len(), 3);
        assert!(hosts.iter().any(|host| host.ends_with(".ryokai.app")));
        assert!(hosts.contains(&"shop.example.com".to_owned()));
        assert!(hosts.contains(&"www.example.com".to_owned()));
    }

    #[test]
    fn every_custom_name_gets_its_own_certificate() {
        let mut environment = env();
        environment.custom_hostnames =
            vec!["shop.example.com".to_owned(), "www.example.com".to_owned()];

        let tls = ingress(&environment, "ryokai.app", "traefik", "ryokai-ca")
            .spec
            .expect("spec")
            .tls
            .expect("tls");

        // One entry each rather than one covering both. They are issued
        // independently, each waiting on its own DNS reaching the authority, and
        // sharing a Secret would make one slow name hold up the other.
        assert_eq!(tls.len(), 2);

        for entry in &tls {
            assert_eq!(entry.hosts.as_ref().expect("hosts").len(), 1);
        }

        let secrets: Vec<String> = tls
            .iter()
            .filter_map(|entry| entry.secret_name.clone())
            .collect();

        assert_eq!(secrets.len(), 2);
        assert_ne!(secrets[0], secrets[1]);
    }

    #[test]
    fn an_environment_with_no_custom_name_asks_for_no_certificate() {
        // The wildcard the ingress controller already serves covers the platform's
        // own name, so an empty `tls` block would be asking cert-manager for a
        // certificate nobody needs on every environment in the cluster.
        let ingress = ingress(&env(), "ryokai.app", "traefik", "ryokai-ca");

        assert!(ingress.spec.expect("spec").tls.is_none());
    }

    #[test]
    fn ingress_is_only_allowed_from_the_ingress_controller() {
        let policies = network_policies(&env());
        let allow = policies
            .iter()
            .find(|p| p.metadata.name.as_deref() == Some("allow-ingress-controller"))
            .expect("an ingress policy");

        let from = allow.spec.clone().expect("spec").ingress.expect("ingress")[0]
            .from
            .clone()
            .expect("peers");

        // Two peers: the ingress controller, and the sleeper's interceptor — which
        // is where a request for a sleeping application actually comes from.
        assert_eq!(from.len(), 2);
        let namespaces = from[0]
            .namespace_selector
            .clone()
            .expect("namespace selector")
            .match_labels
            .expect("labels");
        assert_eq!(
            namespaces.get("kubernetes.io/metadata.name"),
            Some(&INGRESS_NAMESPACE.to_owned())
        );
    }

    #[test]
    fn no_secret_is_created_when_there_are_no_variables() {
        let mut without = env();
        without.env_vars = None;
        assert!(secret(&without, "name").is_none());

        let mut empty = env();
        empty.env_vars = Some(BTreeMap::new());
        assert!(
            secret(&empty, "name").is_none(),
            "an empty secret was created and mounted"
        );
    }

    /// `released`, as the cluster reports it once `replicas` of it are up.
    fn settled(env: &Environment, replicas: i32) -> Deployment {
        let mut live = released(env, &web());
        live.metadata.generation = Some(4);
        if let Some(spec) = &mut live.spec {
            spec.replicas = Some(replicas);
        }
        live.status = Some(DeploymentStatus {
            observed_generation: Some(4),
            replicas: Some(replicas),
            updated_replicas: Some(replicas),
            available_replicas: Some(replicas),
            ..DeploymentStatus::default()
        });
        live
    }

    fn pod_of(deployment: &Deployment) -> Pod {
        Pod {
            spec: deployment
                .spec
                .as_ref()
                .and_then(|spec| spec.template.spec.clone()),
            ..Pod::default()
        }
    }

    fn with_variables(id: u128, revision: u128) -> Environment {
        let mut other = env();
        other.variables_id = Some(Uuid::from_u128(id));
        other.revision_id = Uuid::from_u128(revision);
        other
    }

    fn reads(deployment: &Deployment) -> Vec<String> {
        deployment
            .spec
            .as_ref()
            .and_then(|spec| spec.template.spec.as_ref())
            .map(|pod| secrets_read(pod).map(str::to_owned).collect())
            .unwrap_or_default()
    }

    /// `env()`, checking `release` for deployment 9.
    fn checking(release: Environment) -> Environment {
        let mut checking = env();
        checking.check = Some(Check {
            deployment_id: Uuid::from_u128(9),
            release: Box::new(release),
            datastores: Vec::new(),
            data_ready: false,
            previous_revision_id: None,
            values: BTreeMap::new(),
        });
        checking
    }

    fn copy(env: &Environment) -> Option<Deployment> {
        check(env).map(|(_, copy)| copy)
    }

    /// `checking(release)`, for an application with a managed database.
    fn checking_with_a_database(ready: bool, variables: &[(&str, &str)]) -> Environment {
        let mut release = with_variables(2, 2);
        release.datastores = "d".to_owned();
        release.env_vars = Some(
            variables
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
        );
        let mut checked = checking(release);
        let check = checked.check.as_mut().unwrap();
        check.data_ready = ready;
        check.datastores = vec![Datastore {
            variable: "MAIN_DATABASE_URL".to_owned(),
            database_name: "db_1a".to_owned(),
            role_name: "app_1a".to_owned(),
        }];
        checked
    }

    #[test]
    fn a_check_runs_what_the_release_would_apart_from_its_data() {
        let release = with_variables(2, 2);
        let (secret, copy) = check(&checking(release.clone())).expect("a check");
        let real = released(&release, &web());
        let pod = |deployment: &Deployment| {
            let mut pod = deployment
                .spec
                .as_ref()
                .and_then(|spec| spec.template.spec.clone())
                .expect("a pod");
            for container in &mut pod.containers {
                container.env_from = None;
                container
                    .env
                    .get_or_insert_default()
                    .retain(|variable| variable.name != "RYOKAI_RELEASE_CHECK");
            }
            pod
        };

        assert_eq!(pod(&copy), pod(&real));
        assert_eq!(secret.string_data, release.env_vars);
        // Its own Secret, and not the real datastores' even if one is added later.
        let name = secret.metadata.name.expect("a name");
        assert_eq!(reads(&copy), std::slice::from_ref(&name));
        assert!(naming::is_variables_secret(&name), "or it is never removed");
        assert_ne!(Some(name), variables_secret(&release, None));
    }

    #[test]
    fn a_check_is_told_it_is_one_and_nothing_else_is() {
        let told = |deployment: &Deployment| {
            deployment
                .spec
                .as_ref()
                .and_then(|spec| spec.template.spec.as_ref())
                .and_then(|pod| pod.containers[0].env.as_ref())
                .is_some_and(|env| env.iter().any(|v| v.name == "RYOKAI_RELEASE_CHECK"))
        };
        let checked = checking(with_variables(2, 2));
        assert!(told(&copy(&checked).expect("a check")));
        assert!(!told(&released(&checked, &web())));
    }

    #[test]
    fn a_check_waits_for_data_of_its_own_and_never_gets_the_real_data() {
        assert_eq!(check(&checking_with_a_database(false, &[])), None);

        let checked = checking_with_a_database(true, &[]);
        let copy = copy(&checked).expect("a check");
        let own = naming::check_datastore_secret(Uuid::from_u128(9));
        assert_eq!(reads(&copy)[0], own);
        assert!(!reads(&copy).contains(&naming::DATASTORE_SECRET.to_owned()));

        // It must not start without it.
        let sources = copy.spec.unwrap().template.spec.unwrap().containers[0]
            .env_from
            .clone()
            .unwrap();
        assert!(
            sources
                .iter()
                .all(|source| source.secret_ref.as_ref().unwrap().optional == Some(false))
        );
    }

    #[test]
    fn a_real_connection_string_in_a_variable_is_not_used_in_a_check() {
        let mut checked = checking_with_a_database(
            true,
            &[
                ("DATABASE_URL", "postgresql://app_1a:pw@host/db_1a?x=1"),
                ("MAIN_DATABASE_URL", "postgresql://app_1a:pw@host/db_1a"),
                ("PGUSER", "app_1a"),
                ("OTHER_URL", "postgresql://me:pw@example.com/mine"),
                ("STRIPE_KEY", "live"),
                ("KEPT", "same"),
            ],
        );
        let set = checked.check.as_mut().unwrap();
        set.values = BTreeMap::from([
            ("STRIPE_KEY".to_owned(), "test".to_owned()),
            // Even one given for checks.
            (
                "READ_URL".to_owned(),
                "postgresql://app_1a@host/x".to_owned(),
            ),
        ]);

        let (secret, copy) = check(&checked).expect("a check");
        assert_eq!(
            secret.string_data.unwrap(),
            BTreeMap::from(
                [
                    ("KEPT", "same"),
                    ("OTHER_URL", "postgresql://me:pw@example.com/mine"),
                    ("STRIPE_KEY", "test"),
                ]
                .map(|(name, value)| (name.to_owned(), value.to_owned()))
            )
        );

        let own = naming::check_datastore_secret(Uuid::from_u128(9));
        let copied: Vec<_> = copy.spec.unwrap().template.spec.unwrap().containers[0]
            .env
            .iter()
            .flatten()
            .filter_map(|variable| {
                let key = variable.value_from.as_ref()?.secret_key_ref.as_ref()?;
                assert_eq!(key.name, own);
                Some((variable.name.clone(), key.key.clone()))
            })
            .collect();
        assert_eq!(
            copied,
            ["DATABASE_URL", "READ_URL"]
                .map(|name| (name.to_owned(), "MAIN_DATABASE_URL".to_owned()))
        );
    }

    #[test]
    fn a_check_must_answer_the_revisions_own_page_and_serving_pods_need_not() {
        let mut release = with_variables(2, 2);
        release.release_check_path = "/ready?deep=1".to_owned();
        let mut checked = checking(release.clone());
        // What the environment is running has another, which is not this one's.
        checked.release_check_path = "/other".to_owned();

        let probes = |deployment: &Deployment| {
            let container = deployment
                .spec
                .as_ref()
                .and_then(|spec| spec.template.spec.as_ref())
                .map(|pod| pod.containers[0].clone())
                .expect("a container");
            let path = |probe: Option<Probe>| probe.and_then(|probe| probe.http_get?.path);
            (
                path(container.startup_probe),
                path(container.readiness_probe),
            )
        };
        let ordinary = probes(&released(&env(), &web()));

        let copy = copy(&checked).expect("a check");
        assert_eq!(probes(&copy).0, ordinary.0, "it must still start");
        assert_eq!(probes(&copy).1.as_deref(), Some("/ready?deep=1"));
        // Once switched to, and what is running meanwhile.
        assert_eq!(probes(&released(&release, &web())), ordinary);
        assert_eq!(probes(&released(&checked, &web())), ordinary);
    }

    #[test]
    fn a_check_gets_no_traffic_and_is_nobody_elses_pod() {
        let checked = checking(with_variables(2, 2));
        let copy = copy(&checked).expect("a check").spec.expect("spec");
        let labels = copy
            .template
            .metadata
            .and_then(|metadata| metadata.labels)
            .expect("labels");
        let selects = |selector: &BTreeMap<String, String>| {
            selector
                .iter()
                .all(|(key, value)| labels.get(key) == Some(value))
        };

        // Its own Deployment does select it, or it would never be adopted.
        assert!(selects(&copy.selector.match_labels.expect("a selector")));

        let service = service(&checked, &web())
            .spec
            .and_then(|spec| spec.selector);
        assert!(!selects(&service.expect("a selector")));
        for process in &checked.processes {
            assert!(!selects(&process_selector(&checked, process)));
        }
        assert_eq!(
            labels.get(CHECKING_LABEL),
            Some(&Uuid::from_u128(9).to_string())
        );
    }

    #[test]
    fn each_deployment_is_checked_by_a_pod_of_its_own() {
        let first = checking(with_variables(2, 2));
        let mut second = first.clone();
        second.check.as_mut().unwrap().deployment_id = Uuid::from_u128(10);

        let spec = |env: &Environment| copy(env).and_then(|copy| copy.spec).expect("spec");
        assert_ne!(spec(&first).template, spec(&second).template);
        // The old one goes first, and the selector, which cannot change, does not.
        assert_eq!(
            spec(&first).strategy.and_then(|strategy| strategy.type_),
            Some("Recreate".to_owned())
        );
        assert_eq!(spec(&first).selector, spec(&second).selector);
    }

    #[test]
    fn a_check_changes_nothing_about_what_is_running() {
        let checked = checking(with_variables(2, 2));
        assert_eq!(released(&checked, &web()), released(&env(), &web()));
        assert_eq!(check(&env()), None);
    }

    #[test]
    fn nothing_is_checked_while_suspended() {
        let mut suspended = checking(with_variables(2, 2));
        suspended.suspended = true;
        let copy = copy(&suspended).and_then(|copy| copy.spec);
        assert_eq!(copy.and_then(|spec| spec.replicas), Some(0));
    }

    #[test]
    fn the_quota_has_room_to_switch_while_the_check_is_still_stopping() {
        // The check is over, so it is no longer asked for. But its pod has up to thirty
        // seconds to stop, and counts until it has. So does the serving pod, which
        // cannot go until the new one is ready.
        let mut switched = env();
        for process in &mut switched.processes {
            process.replica_ceiling = 1;
        }
        switched
            .processes
            .retain(|process| process.process_type == "web");
        let web = sizes::resolve(&switched.web().expect("a web process").size);
        let hard = resource_quota(&switched)
            .spec
            .and_then(|spec| spec.hard)
            .expect("a quota");
        let amount = |name: &str, unit: &str| {
            hard.get(name)
                .and_then(|quantity| quantity.0.strip_suffix(unit)?.parse::<u32>().ok())
                .expect("an amount")
        };

        for (name, unit, each) in [
            ("limits.memory", "Mi", web.memory_mi),
            ("requests.memory", "Mi", web.memory_mi),
            ("limits.cpu", "m", web.cpu_milli),
            ("requests.cpu", "m", web.cpu_milli),
        ] {
            let pods = amount(name, unit) / each;
            assert!(pods >= 3, "{name} has room for only {pods}");
        }
    }

    #[test]
    fn the_quota_has_room_for_a_check_of_a_larger_size() {
        let mut release = with_variables(2, 2);
        for process in &mut release.processes {
            process.size = "large".to_owned();
        }
        let memory = |env: &Environment| {
            resource_quota(env)
                .spec
                .and_then(|spec| spec.hard)
                .and_then(|hard| hard.get("limits.memory").cloned())
                .and_then(|quantity| quantity.0.strip_suffix("Mi")?.parse::<u32>().ok())
                .expect("a memory quota")
        };

        let large = sizes::resolve("large").memory_mi;
        assert!(memory(&checking(release)) >= memory(&env()) + large);
    }

    #[test]
    fn an_environment_kept_awake_never_goes_to_zero() {
        let mut sleeper = env();
        for (keep_awake, min) in [(false, 0), (true, 1)] {
            sleeper.keep_awake = keep_awake;
            let scaled = http_scaled_object(&sleeper, "ryokai.test");
            assert_eq!(scaled["spec"]["replicas"]["min"], min);
            assert!(scaled["spec"]["replicas"]["max"].as_i64() >= Some(min));
        }
    }

    #[test]
    fn a_release_does_not_change_what_the_earlier_pods_read() {
        let before = released(&with_variables(1, 1), &web());
        let after = released(&with_variables(2, 2), &web());
        assert_ne!(reads(&before), reads(&after));

        // The same set is the same Secret, whichever revision has it.
        let again = released(&with_variables(1, 3), &web());
        assert_eq!(reads(&before), reads(&again));
    }

    #[test]
    fn pods_already_on_the_shared_secret_are_not_restarted_by_it_going() {
        let current = with_variables(1, 1);
        let live = deployment(&current, &web(), Some(naming::SHARED_SECRET));

        let kept = variables_secret(&current, Some(&live));
        assert_eq!(kept.as_deref(), Some(naming::SHARED_SECRET));
        assert_eq!(
            deployment(&current, &web(), kept.as_deref()).spec,
            live.spec,
            "nothing about the pods may change"
        );

        // The next release leaves it, and so leaves it alone: the pods still reading
        // it must not get the new revision's variables.
        let next = variables_secret(&with_variables(2, 2), Some(&live));
        assert_eq!(next, Some(naming::variables_secret(Uuid::from_u128(2))));
    }

    #[test]
    fn a_revision_with_no_variables_asks_for_no_secret() {
        let mut none = env();
        none.variables_id = None;
        none.env_vars = None;

        // Every one of them removed, which is a set too.
        let mut removed = env();
        removed.env_vars = Some(BTreeMap::new());
        let shared = deployment(&removed, &web(), Some(naming::SHARED_SECRET));

        for (revision, live) in [(&none, None), (&removed, None), (&removed, Some(&shared))] {
            let name = variables_secret(revision, live);
            assert_eq!(name, None);
            assert_eq!(
                reads(&deployment(revision, &web(), name.as_deref())),
                [naming::DATASTORE_SECRET]
            );
        }
    }

    #[test]
    fn variables_are_kept_until_the_rollout_that_replaces_them_is_over() {
        let old = released(&with_variables(1, 1), &web());
        let new = with_variables(2, 2);
        let secrets = [1, 2].map(|id| naming::variables_secret(Uuid::from_u128(id)));

        // Even with no old pod to be seen: one may have just been lost, and the
        // cluster about to replace it.
        let mut unseen = settled(&new, 1);
        unseen.metadata.generation = Some(5);
        let mut unready = settled(&new, 1);
        unready.status.as_mut().unwrap().available_replicas = Some(0);
        let mut beside = settled(&new, 1);
        beside.status.as_mut().unwrap().replicas = Some(2);
        let mut unreported = settled(&new, 1);
        unreported.status = None;
        for live in [unseen, unready, beside, unreported] {
            assert!(unused_variables_secrets(&secrets, &[live], &[]).is_empty());
        }

        // Nor while any other process is, or an old pod is still stopping.
        let mut worker = settled(&new, 1);
        worker.status = None;
        assert!(unused_variables_secrets(&secrets, &[settled(&new, 1), worker], &[]).is_empty());
        assert!(
            unused_variables_secrets(&secrets, &[settled(&new, 1)], &[pod_of(&old)]).is_empty()
        );

        // Then only the replaced ones, whether the new version is up or asleep.
        for replicas in [1, 0] {
            let live = settled(&new, replicas);
            let pods = [pod_of(&live)];
            assert_eq!(
                unused_variables_secrets(&secrets, &[live], &pods),
                secrets[..1]
            );
        }
    }

    #[test]
    fn only_variables_are_ever_removed() {
        let live = settled(&with_variables(2, 2), 1);
        let secrets = [
            naming::SHARED_SECRET,
            naming::DATASTORE_SECRET,
            "env-vars-backup",
            "env-vars2",
            "tls-example",
        ]
        .map(str::to_owned);

        assert_eq!(
            unused_variables_secrets(&secrets, &[live], &[]),
            [naming::SHARED_SECRET]
        );
    }

    #[test]
    fn the_secret_carries_the_variables() {
        let secret = secret(&env(), "name").expect("a secret");
        let data = secret.string_data.expect("string data");

        assert_eq!(data.len(), 2);
        assert!(data.contains_key("DATABASE_URL"));
    }

    #[test]
    fn ingress_names_no_tls_secret() {
        let ingress = ingress(&env(), "ryokai.test", "traefik", "ryokai-ca");
        let spec = ingress.spec.expect("spec");

        // The wildcard is the ingress controller's default certificate, so nothing
        // copies a private key into a tenant namespace.
        assert!(spec.tls.is_none());
        assert_eq!(spec.ingress_class_name, Some("traefik".to_owned()));

        let host = spec.rules.expect("rules")[0].host.clone().expect("host");
        assert!(host.starts_with("production-checkout-ama-studio-"));
        assert!(host.ends_with(".ryokai.test"));
    }

    #[test]
    fn the_service_targets_the_container_port() {
        let service = service(&env(), &web());
        let port = service.spec.expect("spec").ports.expect("ports")[0].clone();

        assert_eq!(port.port, 80);
        assert_eq!(port.target_port, Some(IntOrString::Int(CONTAINER_PORT)));
    }

    #[test]
    fn the_quota_covers_every_process_at_its_ceiling() {
        let quota = resource_quota(&env())
            .spec
            .expect("spec")
            .hard
            .expect("hard limits");

        // web at micro × 3 ceiling = 1536Mi, worker at nano × 1 = 256Mi, and a check of
        // web = 512Mi, doubled for rolling-update headroom.
        assert_eq!(
            quota.get("requests.memory"),
            Some(&Quantity("4608Mi".to_owned()))
        );
        assert_eq!(quota.get("pods"), Some(&Quantity("12".to_owned())));
    }

    #[test]
    fn a_sleeping_process_has_no_replica_count_of_its_own() {
        let mut sleeping = env();
        sleeping.sleep_eligible = true;
        sleeping.processes[0].replica_floor = 0;

        // KEDA's autoscaler owns the number. A controller that wrote one here would
        // take ownership of the field under server-side apply and then spend every
        // pass undoing the scale to zero.
        assert_eq!(sleeping.replicas_for(&sleeping.processes[0]), None);
        assert!(sleeping.web_sleeps());

        let built = released(&sleeping, &sleeping.processes[0].clone());
        assert_eq!(
            built.spec.as_ref().expect("spec").replicas,
            None,
            "the field must be absent, not zero"
        );
    }

    #[test]
    fn a_worker_keeps_its_replicas_whatever_the_profile_says() {
        let mut sleeping = env();
        sleeping.sleep_eligible = true;
        sleeping.processes[0].process_type = "worker".to_owned();
        sleeping.processes[0].replica_floor = 0;

        // No request can wake a worker, so leaving its count to a request-driven
        // autoscaler would be deploying it into permanent silence.
        assert_eq!(sleeping.replicas_for(&sleeping.processes[0]), Some(1));
        assert!(!sleeping.web_sleeps());
    }

    #[test]
    fn a_suspended_environment_runs_nothing_and_keeps_everything() {
        let mut suspended = env();
        suspended.sleep_eligible = true;
        suspended.processes[0].replica_floor = 0;
        suspended.suspended = true;

        // Zero, explicitly, rather than left to an autoscaler: a suspended
        // application must not be woken by traffic, because being woken is precisely
        // what an unpaid wallet should not pay for.
        assert_eq!(suspended.replicas_for(&suspended.processes[0]), Some(0));
        assert!(!suspended.web_sleeps());

        // And the namespace and its secrets are still described, because a
        // suspension must cost a customer nothing but their running pods.
        assert!(namespace(&suspended).metadata.name.is_some());
        assert!(secret(&suspended, "name").is_some());
    }

    #[test]
    fn a_datastore_becoming_ready_rolls_the_pods() {
        let process = &env().processes[0];
        let annotation = |env: &Environment| {
            released(env, process)
                .spec
                .and_then(|spec| spec.template.metadata)
                .and_then(|meta| meta.annotations)
                .and_then(|annotations| annotations.get(DATASTORES_ANNOTATION).cloned())
        };

        // None ready: nothing on the template, so an environment without a database
        // is written exactly as before.
        assert_eq!(annotation(&env()), None);

        let mut with = env();
        with.datastores = "a@2026-11-24 08:00:00+00".to_owned();
        let first = annotation(&with);
        assert!(first.is_some());

        // A second database ready is a different template, which is a rollout.
        with.datastores.push_str(",b@2026-11-24 09:00:00+00");
        assert_ne!(annotation(&with), first);
    }
}
