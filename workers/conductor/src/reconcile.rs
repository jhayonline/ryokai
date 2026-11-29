//! The reconcile loop.
//!
//! One pass reads every environment this region should be running, makes the cluster
//! match each one, reads the pods back, and then removes namespaces belonging to
//! environments that have gone away. It is deliberately a full sweep rather than an
//! event stream: a pass that starts from the database and ends at the cluster has no
//! state of its own, so this process can be killed at any instant and the next pass
//! reaches the same place.

use crate::config::Config;
use crate::desired::Environment;
use crate::naming;
use crate::objects;
use crate::store::{self, Observed, Store};
use anyhow::{Context, Result};
use k8s_openapi::api::apps::v1::Deployment;
use k8s_openapi::api::core::v1::{LimitRange, Namespace, Pod, ResourceQuota, Secret, Service};
use k8s_openapi::api::networking::v1::{Ingress, NetworkPolicy};
use kube::api::{Api, DeleteParams, ListParams, Patch, PatchParams};
use kube::core::{ApiResource, DynamicObject, GroupVersionKind};
use kube::{Client, ResourceExt};
use std::collections::HashSet;
use uuid::Uuid;

/// Identifies this controller as the owner of the fields it sets.
///
/// Server-side apply uses it to track field ownership, which is what lets the
/// controller remove a field it previously set — a plain patch would leave it behind
/// forever.
const FIELD_MANAGER: &str = "ryokai-conductor";

/// What a pass did, for the metrics the operator watches.
#[derive(Debug, Default, Clone, Copy)]
pub struct Report {
    pub environments: u64,
    pub failures: u64,
    pub namespaces_removed: u64,
}

#[expect(
    missing_debug_implementations,
    reason = "its configuration holds the secret key, which must not be printable"
)]
pub struct Reconciler {
    client: Client,
    config: Config,
}

impl Reconciler {
    pub const fn new(client: Client, config: Config) -> Self {
        Self { client, config }
    }

    /// One full pass.
    ///
    /// An environment that fails is logged and skipped rather than aborting the pass:
    /// one customer's broken image must not stop every other customer's environment
    /// from being reconciled.
    pub async fn tick(&self, store: &Store) -> Result<Report> {
        let desired = store
            .desired_environments(&self.config.region, &self.config.secret_key)
            .await?;

        let mut reconciled = HashSet::with_capacity(desired.len());
        let mut report = Report {
            environments: desired.len() as u64,
            ..Report::default()
        };

        for environment in &desired {
            reconciled.insert(environment.environment_id);

            if let Err(error) = self.apply(store, environment).await {
                report.failures += 1;
                tracing::error!(
                    environment = %environment.environment_id,
                    revision = environment.revision_version,
                    "reconcile failed: {error:#}"
                );
                let _ = store
                    .set_environment_status(
                        environment.environment_id,
                        environment.revision_id,
                        "failed",
                    )
                    .await;
            }
        }

        report.namespaces_removed = self.sweep(store, &reconciled).await?;

        Ok(report)
    }

    async fn apply(&self, store: &Store, env: &Environment) -> Result<()> {
        let namespace = naming::namespace(env.environment_id);
        let apply = PatchParams::apply(FIELD_MANAGER).force();

        let namespaces: Api<Namespace> = Api::all(self.client.clone());
        namespaces
            .patch(&namespace, &apply, &Patch::Apply(objects::namespace(env)))
            .await
            .context("applying the namespace")?;

        // Quota and limits before any workload: created after, a pod could be
        // admitted unbounded in the window between.
        Api::<ResourceQuota>::namespaced(self.client.clone(), &namespace)
            .patch(
                "environment",
                &apply,
                &Patch::Apply(objects::resource_quota(env)),
            )
            .await
            .context("applying the resource quota")?;

        Api::<LimitRange>::namespaced(self.client.clone(), &namespace)
            .patch(
                "container-defaults",
                &apply,
                &Patch::Apply(objects::limit_range(env)),
            )
            .await
            .context("applying the limit range")?;

        // And the network policies before the workload too, so a pod is never
        // reachable or able to reach out during its first moments.
        let policies: Api<NetworkPolicy> = Api::namespaced(self.client.clone(), &namespace);
        for policy in objects::network_policies(env) {
            let name = policy.name_any();
            policies
                .patch(&name, &apply, &Patch::Apply(&policy))
                .await
                .with_context(|| format!("applying network policy {name}"))?;
        }

        let secrets: Api<Secret> = Api::namespaced(self.client.clone(), &namespace);
        let deployments: Api<Deployment> = Api::namespaced(self.client.clone(), &namespace);

        // Before the new version is applied. Once it is, an environment that went to
        // sleep could only wake as the new version. Not for a first release, when
        // there is nothing yet to keep awake.
        if env.keep_awake
            && env.web_sleeps()
            && deployments
                .get_opt(&naming::deployment("web"))
                .await
                .context("reading the web deployment")?
                .is_some()
        {
            self.reconcile_sleeping(env, &namespace).await?;
        }

        for process in &env.processes {
            let name = naming::deployment(&process.process_type);
            let live = deployments
                .get_opt(&name)
                .await
                .with_context(|| format!("reading the {name} deployment"))?;
            let variables = objects::variables_secret(env, live.as_ref());

            // Before the Deployment that reads it.
            if let Some(variables) = &variables
                && let Some(secret) = objects::secret(env, variables)
            {
                secrets
                    .patch(variables, &apply, &Patch::Apply(&secret))
                    .await
                    .context("applying the revision's variables")?;
            }

            deployments
                .patch(
                    &name,
                    &apply,
                    &Patch::Apply(objects::deployment(env, process, variables.as_deref())),
                )
                .await
                .with_context(|| format!("applying the {name} deployment"))?;
        }

        // Best effort. A check that cannot be started is a release that does not pass,
        // and says nothing about what is running: failing here would call that failed.
        if let Err(error) = self.reconcile_check(env, &namespace).await {
            tracing::warn!(
                environment = %env.environment_id,
                "could not reconcile a release's check: {error:#}"
            );
        }

        // A Service and an Ingress only make sense for something that serves HTTP.
        if let Some(web) = env.web() {
            let host = naming::hostname(
                &env.environment_name,
                &env.project_slug,
                &env.workspace_slug,
                env.environment_id,
                &self.config.base_domain,
            );
            // Recorded so the dashboard shows the URL this Ingress answers on, rather
            // than deriving the same rule a second time in another language.
            store
                .set_environment_hostname(env.environment_id, &host)
                .await?;

            Api::<Service>::namespaced(self.client.clone(), &namespace)
                .patch(
                    naming::SERVICE,
                    &apply,
                    &Patch::Apply(objects::service(env, web)),
                )
                .await
                .context("applying the service")?;

            // Before the Ingress, because the Ingress will point at it. An Ingress
            // naming a Service that does not exist yet is a few seconds of 503 for a
            // deploy that was otherwise fine.
            if env.web_sleeps() {
                Api::<Service>::namespaced(self.client.clone(), &namespace)
                    .patch(
                        naming::INTERCEPTOR,
                        &apply,
                        &Patch::Apply(objects::interceptor_service(env)),
                    )
                    .await
                    .context("applying the interceptor alias")?;
            }

            Api::<Ingress>::namespaced(self.client.clone(), &namespace)
                .patch(
                    naming::INGRESS,
                    &apply,
                    &Patch::Apply(objects::ingress(
                        env,
                        &self.config.base_domain,
                        &self.config.ingress_class,
                        &self.config.certificate_issuer,
                    )),
                )
                .await
                .context("applying the ingress")?;

            self.reconcile_redirects(env, &namespace).await?;
            self.reconcile_sleeping(env, &namespace).await?;
            self.observe_certificates(store, env, &namespace).await;
        }

        // Best effort: a Secret left behind for now must not fail the environment.
        if let Err(error) = self.remove_unused_variables(&namespace).await {
            tracing::warn!(
                environment = %env.environment_id,
                "could not remove unused variables: {error:#}"
            );
        }

        self.observe(store, env, &namespace).await
    }

    /// Runs the release being checked, or removes the last check if there is none.
    async fn reconcile_check(&self, env: &Environment, namespace: &str) -> Result<()> {
        let deployments: Api<Deployment> = Api::namespaced(self.client.clone(), namespace);

        let (Some((_, release)), Some(copy)) = (&env.check, objects::check(env)) else {
            return match deployments
                .delete(naming::CHECK, &DeleteParams::default())
                .await
            {
                Ok(_) => Ok(()),
                Err(kube::Error::Api(error)) if error.code == 404 => Ok(()),
                Err(error) => Err(error).context("removing a release's check"),
            };
        };

        let apply = PatchParams::apply(FIELD_MANAGER).force();
        if let Some(variables) = objects::variables_secret(release, None)
            && let Some(secret) = objects::secret(release, &variables)
        {
            Api::<Secret>::namespaced(self.client.clone(), namespace)
                .patch(&variables, &apply, &Patch::Apply(&secret))
                .await
                .context("applying the variables of the release being checked")?;
        }
        deployments
            .patch(naming::CHECK, &apply, &Patch::Apply(&copy))
            .await
            .context("applying a release's check")?;
        Ok(())
    }

    /// Deletes the Secrets of variables nothing can need again, so that a replaced
    /// password does not stay in the cluster for good.
    async fn remove_unused_variables(&self, namespace: &str) -> Result<()> {
        let secrets: Api<Secret> = Api::namespaced(self.client.clone(), namespace);
        let deployments: Api<Deployment> = Api::namespaced(self.client.clone(), namespace);
        let pods: Api<Pod> = Api::namespaced(self.client.clone(), namespace);
        let all = ListParams::default();

        let names: Vec<String> = secrets
            .list_metadata(&all)
            .await
            .context("listing secrets")?
            .items
            .iter()
            .map(ResourceExt::name_any)
            .collect();
        if !names.iter().any(|name| naming::is_variables_secret(name)) {
            return Ok(());
        }

        // Pods before Deployments. A pod missed because it started in between belongs
        // to a Deployment that is then either still rolling out or reads the same one.
        let pods = pods.list(&all).await.context("listing pods")?.items;
        let deployments = deployments
            .list(&all)
            .await
            .context("listing deployments")?
            .items;

        for name in objects::unused_variables_secrets(&names, &deployments, &pods) {
            match secrets.delete(&name, &DeleteParams::default()).await {
                Ok(_) => tracing::info!(namespace, secret = %name, "removed unused variables"),
                Err(kube::Error::Api(error)) if error.code == 404 => {}
                Err(error) => {
                    return Err(error).with_context(|| format!("deleting secret {name}"));
                }
            }
        }
        Ok(())
    }

    /// Records where each custom hostname's certificate has got to.
    ///
    /// cert-manager issues them from the Ingress annotation, naming each Certificate
    /// after its Secret. Read back here so the dashboard can say "issuing", "issued"
    /// or why it failed, rather than nothing. Best effort: a certificate that cannot
    /// be read this pass is read on the next, and must not fail the environment.
    async fn observe_certificates(&self, store: &Store, env: &Environment, namespace: &str) {
        let resource = ApiResource::from_gvk(&GroupVersionKind::gvk(
            "cert-manager.io",
            "v1",
            "Certificate",
        ));
        let certificates: Api<DynamicObject> =
            Api::namespaced_with(self.client.clone(), namespace, &resource);

        for hostname in &env.custom_hostnames {
            let name = naming::certificate_secret(hostname);
            let state = match certificates.get_opt(&name).await {
                Ok(Some(certificate)) => crate::certificates::state(certificate.data.get("status")),
                // Not created yet: cert-manager picks up the Ingress within seconds.
                Ok(None) => crate::certificates::State::Issuing,
                Err(error) => {
                    tracing::debug!(%hostname, "could not read the certificate: {error:#}");
                    continue;
                }
            };
            if let Err(error) = store.set_certificate(hostname, &state).await {
                tracing::warn!(%hostname, "could not record the certificate state: {error:#}");
            }
        }
    }

    /// Tells the sleeper which Deployment a hostname belongs to, or takes it back.
    ///
    /// Removed rather than left behind when an environment stops being eligible — a
    /// stale scaled object would keep an autoscaler pointed at a Deployment whose
    /// replica count the controller has taken back, and the two would fight.
    /// The middleware and the Ingress that send non-canonical names to the canonical
    /// one — or removes both when there is nothing to redirect.
    ///
    /// Removal matters as much as creation. A customer who changes which name is
    /// canonical would otherwise leave the old redirect standing, pointing their new
    /// canonical name at the old one, which is a loop.
    async fn reconcile_redirects(&self, env: &Environment, namespace: &str) -> Result<()> {
        let apply = PatchParams::apply(FIELD_MANAGER).force();

        let middleware_resource = ApiResource::from_gvk(&GroupVersionKind::gvk(
            "traefik.io",
            "v1alpha1",
            "Middleware",
        ));

        let middlewares: Api<DynamicObject> =
            Api::namespaced_with(self.client.clone(), namespace, &middleware_resource);

        let ingresses: Api<Ingress> = Api::namespaced(self.client.clone(), namespace);

        match objects::redirect_middleware(env) {
            Some(middleware) => {
                let object: DynamicObject = serde_json::from_value(middleware)
                    .context("building the canonical redirect middleware")?;

                middlewares
                    .patch(naming::REDIRECT_MIDDLEWARE, &apply, &Patch::Apply(&object))
                    .await
                    .context("applying the canonical redirect middleware")?;
            }
            None => {
                already_gone_is_fine(
                    middlewares
                        .delete(naming::REDIRECT_MIDDLEWARE, &DeleteParams::default())
                        .await,
                )
                .context("removing the canonical redirect middleware")?;
            }
        }

        match objects::redirect_ingress(
            env,
            &self.config.ingress_class,
            &self.config.certificate_issuer,
        ) {
            Some(ingress) => {
                ingresses
                    .patch(naming::REDIRECT_INGRESS, &apply, &Patch::Apply(&ingress))
                    .await
                    .context("applying the redirect ingress")?;
            }
            None => {
                already_gone_is_fine(
                    ingresses
                        .delete(naming::REDIRECT_INGRESS, &DeleteParams::default())
                        .await,
                )
                .context("removing the redirect ingress")?;
            }
        }

        Ok(())
    }

    async fn reconcile_sleeping(&self, env: &Environment, namespace: &str) -> Result<()> {
        let resource = ApiResource::from_gvk(&GroupVersionKind::gvk(
            "http.keda.sh",
            "v1alpha1",
            "HTTPScaledObject",
        ));

        let api: Api<DynamicObject> =
            Api::namespaced_with(self.client.clone(), namespace, &resource);

        if !env.web_sleeps() {
            match api
                .delete(naming::SCALED_OBJECT, &DeleteParams::default())
                .await
            {
                Ok(_) => {}
                // Never created, or the add-on is not installed. Neither is a reason
                // to fail a reconcile that has otherwise worked.
                Err(kube::Error::Api(error)) if error.code == 404 => {}
                Err(error) => {
                    return Err(error).context("removing a scaled object");
                }
            }
            return Ok(());
        }

        let desired = objects::http_scaled_object(env, &self.config.base_domain);

        api.patch(
            naming::SCALED_OBJECT,
            &PatchParams::apply(FIELD_MANAGER).force(),
            &Patch::Apply(&desired),
        )
        .await
        .context("applying a scaled object")?;

        Ok(())
    }

    /// Reads the pods back and records them.
    async fn observe(&self, store: &Store, env: &Environment, namespace: &str) -> Result<()> {
        let pods: Api<Pod> = Api::namespaced(self.client.clone(), namespace);
        let listed = pods
            .list(
                &ListParams::default()
                    .labels(&format!("ryokai.dev/environment={}", env.environment_id)),
            )
            .await
            .context("listing the environment's pods")?;

        let mut seen = Vec::with_capacity(listed.items.len());

        // Counted for the active revision only.
        //
        // A zero-downtime rollout keeps the previous revision's pods serving until the
        // new one is ready, so "any pod in this namespace is ready" is true throughout
        // a deploy that is in fact failing. Reporting the environment running on that
        // basis told the release step a broken revision was serving, and it marked the
        // deployment live.
        let mut active_ready = false;
        let mut active_unhealthy = false;
        let mut running = false;

        for pod in listed.items {
            let Some(uid) = pod.metadata.uid.clone() else {
                continue;
            };

            let labels = pod.labels().clone();
            let process_type = labels
                .get("ryokai.dev/process")
                .cloned()
                .unwrap_or_else(|| "web".to_owned());

            // A check's pod is recorded, so that it is metered and the release step can
            // see how it did, but says nothing about the environment itself.
            let is_check = process_type == naming::CHECK;
            let process_type = if is_check {
                "web".to_owned()
            } else {
                process_type
            };
            let checking = labels
                .get(objects::CHECKING_LABEL)
                .and_then(|value| Uuid::parse_str(value).ok());
            if is_check && checking.is_none() {
                continue;
            }
            running |= !is_check;

            // The revision the pod actually belongs to, from its own label rather
            // than from the environment: during a rolling update both the outgoing
            // and incoming revisions are running, and attributing the old pod's
            // minutes to the new revision would misreport both.
            let revision_id = labels
                .get("ryokai.dev/revision")
                .and_then(|value| Uuid::parse_str(value).ok())
                .unwrap_or(env.revision_id);

            let status = pod.status.clone().unwrap_or_default();
            let k8s_phase = status.phase.clone().unwrap_or_else(|| "Unknown".to_owned());

            // The Ready condition, and the moment it last flipped. Kubernetes keeps
            // that transition time itself, which is the only honest answer to "when
            // did this pod start serving": `now()` at the moment this loop noticed
            // would fold the poll interval into every published cold start.
            let ready_condition = status.conditions.as_ref().and_then(|conditions| {
                conditions
                    .iter()
                    .find(|c| c.type_ == "Ready" && c.status == "True")
            });

            let ready = ready_condition.is_some();

            let ready_at = ready_condition
                .and_then(|c| c.last_transition_time.as_ref())
                .map(|time| time.0);

            let restarting = status
                .container_statuses
                .as_ref()
                .is_some_and(|containers| {
                    containers.iter().any(|container| {
                        container.restart_count > 0
                            || container
                                .state
                                .as_ref()
                                .and_then(|state| state.waiting.as_ref())
                                .and_then(|waiting| waiting.reason.as_deref())
                                .is_some_and(|reason| {
                                    reason.contains("BackOff") || reason.contains("Err")
                                })
                    })
                });

            let deleting = pod.metadata.deletion_timestamp.is_some();
            let phase = store::phase_of(&k8s_phase, ready, restarting, deleting);
            let detail = container_detail(&status);

            if revision_id == env.revision_id && !is_check {
                if phase == "ready" {
                    active_ready = true;
                }
                if phase == "unhealthy" {
                    active_unhealthy = true;
                }
            }

            // Kubernetes' own timestamp, not this loop's. A poll can be seconds late,
            // and the difference is what separates a measured cold start from a
            // reported zero.
            let created_at = pod.metadata.creation_timestamp.as_ref().map(|time| time.0);

            store
                .record_replica(&Observed {
                    workspace_id: env.workspace_id,
                    environment_id: env.environment_id,
                    revision_id,
                    checking,
                    pod_uid: uid.clone(),
                    namespace: namespace.to_owned(),
                    pod_name: pod.name_any(),
                    process_type,
                    phase: phase.to_owned(),
                    node_name: pod.spec.and_then(|spec| spec.node_name),
                    detail,
                    created_at,
                    ready_at,
                })
                .await?;

            seen.push(uid);
        }

        store
            .stop_unseen_replicas(env.environment_id, &seen)
            .await?;

        // Ready beats unhealthy within the active revision: if it is serving, the
        // environment is running, whatever is crash-looping beside it. Saying "failed"
        // while the site is up would make the dashboard disagree with the customer's
        // own browser.
        //
        // "deploying" while the previous revision is still serving is correct and
        // deliberate: the site is up, and what the status describes is whether the
        // revision the environment points at has taken over.
        // An environment that is allowed to sleep and currently has no pods is not
        // mid-deploy — it is asleep, which the warden owns and records. Writing
        // "deploying" here would overwrite that every few seconds, and a column with
        // two writers that disagree is a column nobody can trust.
        if env.web_sleeps() && !running {
            return Ok(());
        }

        let status = if active_ready {
            "running"
        } else if active_unhealthy {
            "failed"
        } else {
            "deploying"
        };

        store
            .set_environment_status(env.environment_id, env.revision_id, status)
            .await
    }

    /// Removes namespaces whose environment has gone away.
    ///
    /// Only when the row is gone or soft-deleted. An environment that is merely
    /// paused keeps its namespace, because deleting it would take its persistent
    /// volumes too, and a controller that destroys data to tidy up is worse than an
    /// untidy cluster.
    /// Scales every Deployment in a namespace to zero, leaving everything else alone.
    async fn stop_workloads(&self, namespace: &str, environment_id: Uuid) -> Result<()> {
        let deployments: Api<Deployment> = Api::namespaced(self.client.clone(), namespace);
        let found = deployments
            .list(&ListParams::default())
            .await
            .with_context(|| format!("listing workloads in {namespace}"))?;

        for deployment in found.items {
            let running = deployment
                .spec
                .as_ref()
                .and_then(|spec| spec.replicas)
                .unwrap_or(0);

            if running == 0 {
                continue;
            }

            let name = deployment.name_any();
            tracing::info!(environment = %environment_id, %name, "stopping workload");

            // A scale patch rather than a full apply: this must not become a path that
            // rewrites a pod template from a revision the environment is no longer
            // pointing at.
            deployments
                .patch_scale(
                    &name,
                    &PatchParams::apply(FIELD_MANAGER).force(),
                    &Patch::Apply(serde_json::json!({
                        "apiVersion": "autoscaling/v1",
                        "kind": "Scale",
                        "metadata": { "name": name, "namespace": namespace },
                        "spec": { "replicas": 0 }
                    })),
                )
                .await
                .with_context(|| format!("scaling {name} to zero"))?;
        }

        Ok(())
    }

    async fn sweep(&self, store: &Store, reconciled: &HashSet<Uuid>) -> Result<u64> {
        let namespaces: Api<Namespace> = Api::all(self.client.clone());
        let managed = namespaces
            .list(&ListParams::default().labels("app.kubernetes.io/managed-by=ryokai-conductor"))
            .await
            .context("listing managed namespaces")?;

        let mut removed = 0u64;

        for namespace in managed.items {
            let Some(id) = namespace
                .labels()
                .get("ryokai.dev/environment")
                .and_then(|value| Uuid::parse_str(value).ok())
            else {
                continue;
            };

            if reconciled.contains(&id) || namespace.metadata.deletion_timestamp.is_some() {
                continue;
            }

            if !store.environment_is_removable(id).await? {
                // The environment exists and is live but points at no revision: paused
                // by hand, or rolled back with nothing to fall back to. Its workloads
                // are stopped rather than left running, because what they would
                // otherwise do is crash-loop indefinitely against a revision nobody
                // asked for — but the namespace, its volumes and its secrets stay,
                // because "paused" must never mean "data destroyed".
                self.stop_workloads(&namespace.name_any(), id).await?;
                continue;
            }

            let name = namespace.name_any();
            tracing::info!(environment = %id, namespace = %name, "removing namespace");

            namespaces
                .delete(&name, &DeleteParams::default())
                .await
                .with_context(|| format!("deleting namespace {name}"))?;

            store.stop_all_replicas(id).await?;
            removed += 1;
        }

        Ok(removed)
    }
}

/// What Kubernetes says about why a pod is where it is.
///
/// The waiting reason and message, or the exit of a container that stopped. Without
/// this a deploy that will not go ready leaves a developer with a status and nothing
/// to act on — and "CrashLoopBackOff: back-off 5m0s restarting failed container" is
/// most of the answer most of the time.
fn container_detail(status: &k8s_openapi::api::core::v1::PodStatus) -> Option<String> {
    let containers = status.container_statuses.as_ref()?;

    for container in containers {
        let state = container.state.as_ref()?;

        if let Some(waiting) = state.waiting.as_ref() {
            let reason = waiting.reason.as_deref().unwrap_or("Waiting");
            // Ignored: the ordinary state of a container that is simply starting, and
            // recording it would overwrite a real reason with noise on the next pass.
            if reason == "ContainerCreating" || reason == "PodInitializing" {
                continue;
            }
            return Some(match waiting.message.as_deref() {
                Some(message) => format!("{reason}: {message}"),
                None => reason.to_owned(),
            });
        }

        if let Some(terminated) = state.terminated.as_ref() {
            if terminated.exit_code != 0 {
                let reason = terminated.reason.as_deref().unwrap_or("Error");
                return Some(format!("exited {} ({reason})", terminated.exit_code));
            }
        }
    }

    None
}

/// Treats "it was not there" as the outcome a delete was asking for.
///
/// Reconciling towards absence should be idempotent: an object the last pass already
/// removed is the state wanted, and failing on it would make every subsequent pass
/// fail for having succeeded once.
fn already_gone_is_fine<T>(result: Result<T, kube::Error>) -> Result<(), kube::Error> {
    match result {
        Ok(_) => Ok(()),
        Err(kube::Error::Api(error)) if error.code == 404 => Ok(()),
        Err(error) => Err(error),
    }
}
