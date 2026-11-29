//! The build worker.
//!
//! Claims a queued deployment, reads the repository to work out how it builds, runs
//! the build as a Kubernetes Job, copies the log into Postgres with secrets removed,
//! and records the artifact. It stops there: it cannot create the revision that would
//! make the image live, so a build can never put something into production on its own.

mod config;
mod detect;
mod github;
mod job;
mod metrics;
mod output;
mod registry;
mod source;
mod steps;
mod takeover;

use anyhow::{Context, Result};
use config::Config;
use futures::{AsyncBufReadExt as _, StreamExt as _};
use k8s_openapi::api::batch::v1::Job;
use k8s_openapi::api::core::v1::Pod;
use kube::ResourceExt;
use kube::api::{Api, DeleteParams, ListParams, LogParams, PostParams, PropagationPolicy};
use output::Output;
use ryokai_forge::store::{Abandoned, Store, Work};
use ryokai_shared::domain::{Builder, Framework};
use source::Checkout;
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::signal::unix::{SignalKind, signal};

/// How long to wait for the build pod to appear before giving up on it.
const POD_APPEARANCE_TIMEOUT: Duration = Duration::from_secs(300);

/// How long a step may wait for the ones before it. As long as the Job may run: the
/// step before can be a long build, or the first pull of a large image.
const STEP_START_TIMEOUT: Duration = Duration::from_secs(1800);

/// How often a running build checks whether it has been cancelled.
const CANCELLATION_INTERVAL: Duration = Duration::from_secs(2);

/// How a claimed deployment ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Built,
    Failed,
    /// Replaced by a newer deploy or a rollback while it was being built. Neither a
    /// success nor a failure, and already recorded by whoever cancelled it.
    Cancelled,
}

#[tokio::main]
async fn main() -> Result<()> {
    rustls::crypto::ring::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("a TLS backend was already installed"))?;

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ryokai_forge=info,warn".into()),
        )
        .init();

    let config = Config::from_env().context("reading configuration")?;
    let kube = kube::Client::try_default()
        .await
        .context("connecting to the Kubernetes API")?;
    let registry = registry::Registry::new(&config.registry_api)?;
    let github = github::App::from_env().context("reading the GitHub App settings")?;
    if github.is_none() {
        tracing::warn!("GITHUB_APP_ID is not set: only public repositories can be built");
    }
    let mut store = Store::connect(&config.database_url).await?;

    let gauges = std::sync::Arc::new(metrics::Metrics::default());
    metrics::serve(
        std::sync::Arc::clone(&gauges),
        std::env::var("RYOKAI_METRICS_LISTEN").unwrap_or_else(|_| "0.0.0.0:9102".to_owned()),
    );

    tracing::info!(
        region = %config.region,
        builder = %config.builder_image,
        "forge starting"
    );

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut ticker = tokio::time::interval(Duration::from_secs(config.poll_seconds));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    let work = async {
        loop {
            ticker.tick().await;
            if !store.is_usable() {
                tracing::warn!("database connection lost, reconnecting");
                match Store::connect(&config.database_url).await {
                    Ok(reconnected) => store = reconnected,
                    Err(error) => {
                        tracing::error!("could not reconnect: {error:#}");
                        continue;
                    }
                }
            }

            // Before anything is claimed, since an abandoned build holds up its
            // environment's queue.
            match recover_abandoned(&store, &kube, &config.region).await {
                Ok(recovered) => {
                    gauges.builds_failed.add(recovered.failed);
                    if let Some(build) = recovered.resumed {
                        count(
                            &gauges,
                            resume(&store, &kube, &registry, &config, build).await,
                        );
                    }
                }
                Err(error) => tracing::error!("could not recover abandoned builds: {error:#}"),
            }

            // Before claiming, so a build interrupted by a crash or a lost
            // database connection is closed before this process starts another.
            if let Err(error) = close_ended_builds(&store, &kube, &config.region).await {
                tracing::error!("could not close ended builds: {error:#}");
            }

            // One deployment per tick. A builder that drained the queue in a loop
            // would hold every slot in the quota and starve the other builders.
            // Pushes become deployments before any are claimed, so a commit that
            // arrived during the last build is picked up on this tick rather than
            // the next one.
            match store.process_git_events().await {
                Ok(queued) => {
                    if queued > 0 {
                        tracing::info!(queued, "queued from pushes");
                        gauges.queued_from_pushes.add(queued as u64);
                    }
                }
                Err(error) => tracing::error!("could not process git events: {error:#}"),
            }

            if let Ok(waiting) = store.queue_depth(&config.region).await {
                gauges.queue_depth.set(waiting);
            }

            count(
                &gauges,
                take_one(&store, &kube, &registry, github.as_ref(), &config).await,
            );

            gauges.last_pass.touch();
        }
    };

    // At once, even in the middle of a build. The build carries on in its own Job, and
    // the next builder takes it over; waiting for it here would only delay that until
    // the cluster gave up and killed this process.
    tokio::select! {
        () = work => {}
        _ = interrupt.recv() => {}
        _ = terminate.recv() => {}
    }

    tracing::info!("stopping");
    Ok(())
}

fn count(gauges: &metrics::Metrics, result: Result<Option<Outcome>>) {
    match result {
        Ok(Some(Outcome::Built)) => gauges.builds_succeeded.increment(),
        Ok(Some(Outcome::Failed)) => gauges.builds_failed.increment(),
        // Nothing was claimed, which is the usual case.
        Ok(Some(Outcome::Cancelled) | None) => {}
        Err(error) => tracing::error!("build attempt failed: {error:#}"),
    }
}

/// A build that has started, and how much of it is left to do.
struct Started {
    commit: String,
    /// Whether the Job still has to be followed to its end. Otherwise it is known to
    /// have succeeded, and only publishing is left.
    follow: bool,
    /// Whether the Job has the step that prepares a static site.
    prepared: bool,
}

/// What became of the deployments whose builders stopped partway.
#[derive(Default)]
struct Recovered {
    failed: u64,
    /// One for this builder to finish.
    resumed: Option<(Work, Started)>,
}

enum Recovery {
    Resume(Box<(Work, Started)>),
    Queued,
    Failed,
    /// Finished or cancelled before it could be recovered.
    Finished,
}

/// Sorts out deployments whose builder stopped partway.
///
/// At most one is returned to be finished, because following a build can take as long
/// as the build does. The others are released for another builder, or the next pass.
async fn recover_abandoned(store: &Store, kube: &kube::Client, region: &str) -> Result<Recovered> {
    let jobs: Api<Job> = Api::namespaced(kube.clone(), job::NAMESPACE);
    let mut recovered = Recovered::default();

    for deployment_id in store.take_abandoned(region).await? {
        let can_resume = recovered.resumed.is_none();

        // Tried again on the next pass. One that cannot be recovered must not hold up
        // the others.
        match recover_one(store, &jobs, deployment_id, can_resume).await {
            Ok(Some(Recovery::Resume(build))) => {
                tracing::info!(deployment = %deployment_id, "taking over a build");
                recovered.resumed = Some(*build);
                // Its lock is kept until it is finished.
                continue;
            }
            Ok(Some(Recovery::Queued)) => {
                tracing::info!(deployment = %deployment_id, "queued an interrupted build again");
            }
            Ok(Some(Recovery::Failed)) => {
                recovered.failed += 1;
                tracing::warn!(deployment = %deployment_id, "failed an abandoned build");
            }
            Ok(Some(Recovery::Finished) | None) => {}
            Err(error) => {
                tracing::error!(deployment = %deployment_id, "could not recover an abandoned build: {error:#}");
            }
        }

        store.release(deployment_id).await?;
    }

    Ok(recovered)
}

/// Returns nothing if the build should be resumed and `can_resume` is false.
async fn recover_one(
    store: &Store,
    jobs: &Api<Job>,
    deployment_id: uuid::Uuid,
    can_resume: bool,
) -> Result<Option<Recovery>> {
    let Some(Abandoned {
        work,
        status,
        commit,
        build_started,
    }) = store.abandoned(deployment_id).await?
    else {
        return Ok(Some(Recovery::Finished));
    };

    let name = job::job_name(deployment_id);
    let found = jobs.get_opt(&name).await.context("reading the build job")?;
    let matches = match &found {
        Some(job) if job::builds_commit(job, &commit) => takeover::JobFound::Matching,
        Some(_) => takeover::JobFound::Other,
        None => takeover::JobFound::Missing,
    };

    let next = takeover::next(&status, build_started, matches);
    match next {
        takeover::Next::Follow | takeover::Next::Publish => {
            if !can_resume {
                return Ok(None);
            }
            if store.take_over(deployment_id).await? {
                let follow = next == takeover::Next::Follow;
                if follow {
                    // In case the last builder stopped between creating the Job and
                    // recording that it had.
                    store.mark_build_started(deployment_id).await?;
                }
                let started = Started {
                    commit,
                    follow,
                    prepared: found.as_ref().is_some_and(job::prepares_site),
                };
                return Ok(Some(Recovery::Resume(Box::new((work, started)))));
            }
        }
        // Any Job left from an earlier attempt is removed when this is claimed.
        takeover::Next::Queue => {
            if store.requeue(deployment_id).await? {
                return Ok(Some(Recovery::Queued));
            }
        }
        takeover::Next::Fail => {}
    }

    // The status changes last, so an interrupted recovery is picked up again, and the
    // environment's next build cannot start while this one's Job is still running.
    let ended_at = found.as_ref().and_then(job::ended_at);
    if found.is_some() && ended_at.is_none() {
        remove_job(jobs, &name).await?;
    }
    store.close_build_window(deployment_id, ended_at).await?;

    Ok(Some(if store.fail_abandoned(deployment_id).await? {
        Recovery::Failed
    } else {
        Recovery::Finished
    }))
}

/// Finishes a build another builder started.
async fn resume(
    store: &Store,
    kube: &kube::Client,
    registry: &registry::Registry,
    config: &Config,
    (work, started): (Work, Started),
) -> Result<Option<Outcome>> {
    let mut log = LogWriter::open(store, &work).await?;
    log.platform(store, "The builder restarted. Continuing this build.")
        .await;

    let result = finish(store, kube, registry, config, &work, &mut log, &started).await;
    conclude(store, &work, &mut log, result).await.map(Some)
}

/// Records the end of builds that ended with nobody there to write it down.
///
/// Also stops the Job of a cancelled build, whose builder may have died, or failed to
/// stop it, after the cancellation.
///
/// Safe beside another builder still watching one of these: only a Job that has ended,
/// is gone or is unwanted is closed, as the watcher would itself.
async fn close_ended_builds(store: &Store, kube: &kube::Client, region: &str) -> Result<()> {
    let jobs: Api<Job> = Api::namespaced(kube.clone(), job::NAMESPACE);

    for build in store.open_build_windows(region).await? {
        let deployment_id = build.deployment_id;
        let name = job::job_name(deployment_id);

        // One Job that cannot be read must not keep the others open.
        let found = match jobs.get_opt(&name).await {
            Ok(found) => found,
            Err(error) => {
                tracing::warn!(deployment = %deployment_id, "could not read a build job: {error:#}");
                continue;
            }
        };

        // A Job that is gone has no end left to read; the store bounds it by the
        // deadline.
        let ended_at = match &found {
            Some(found) => match job::ended_at(found) {
                Some(ended_at) => Some(ended_at),
                None if build.cancelled => {
                    if let Err(error) = remove_job(&jobs, &name).await {
                        tracing::warn!(deployment = %deployment_id, "could not stop a cancelled build: {error:#}");
                        continue;
                    }
                    None
                }
                None => continue,
            },
            None => None,
        };

        store.close_build_window(deployment_id, ended_at).await?;
        tracing::info!(deployment = %deployment_id, "closed the window of a build that had ended");
    }

    Ok(())
}

/// Builds the next deployment, if there is one, and returns how it ended.
async fn take_one(
    store: &Store,
    kube: &kube::Client,
    registry: &registry::Registry,
    github: Option<&github::App>,
    config: &Config,
) -> Result<Option<Outcome>> {
    let Some(work) = store.claim(&config.region).await? else {
        return Ok(None);
    };

    tracing::info!(deployment = %work.deployment_id, repository = %work.repository_full_name, "claimed");

    let mut log = LogWriter::open(store, &work).await?;

    let result = build(store, kube, registry, github, config, &work, &mut log).await;
    conclude(store, &work, &mut log, result).await.map(Some)
}

/// Records how a build ended.
///
/// Every failure reports a reason written for the developer. The underlying error goes
/// to the platform's own logs, because it frequently names internals that would mean
/// nothing to them.
async fn conclude(
    store: &Store,
    work: &Work,
    log: &mut LogWriter,
    result: Result<Outcome>,
) -> Result<Outcome> {
    let outcome = match result {
        Ok(outcome) => outcome,
        // Cancelling can itself cause an error, and is not a failed build. If that
        // cannot be checked, the error is reported as any other is.
        Err(error) if matches!(store.is_unfinished(work.deployment_id).await, Ok(false)) => {
            tracing::warn!(deployment = %work.deployment_id, "cancelled build stopped with: {error:#}");
            Outcome::Cancelled
        }
        Err(error) => {
            tracing::error!(deployment = %work.deployment_id, "build failed: {error:#}");
            log.platform(store, &format!("Build failed: {error}")).await;
            if store
                .fail(work.deployment_id, &first_line(&error.to_string()))
                .await?
            {
                Outcome::Failed
            } else {
                Outcome::Cancelled
            }
        }
    };

    if outcome == Outcome::Cancelled {
        tracing::info!(deployment = %work.deployment_id, "cancelled");
        log.platform(store, "This deployment was cancelled.").await;
    }

    Ok(outcome)
}

async fn build(
    store: &Store,
    kube: &kube::Client,
    registry: &registry::Registry,
    github: Option<&github::App>,
    config: &Config,
    work: &Work,
    log: &mut LogWriter,
) -> Result<Outcome> {
    if work.provider != "github" {
        anyhow::bail!("{} repositories are not supported yet", work.provider);
    }

    let clone_url = format!("https://github.com/{}.git", work.repository_full_name);

    log.platform(
        store,
        &format!("Reading {} on {}", work.repository_full_name, work.branch),
    )
    .await;

    // Asked for on every build, public or private: whether a repository is private
    // can change, and a token for a public one costs one request. Without the app,
    // only public repositories can be read.
    let auth = match github {
        Some(app) => Some(
            app.read_access(&work.installation_id, &work.repository_full_name)
                .await
                .with_context(|| {
                    format!(
                        "Ryokai's GitHub App cannot read {}. Check that it is still installed and has access to this repository",
                        work.repository_full_name
                    )
                })?,
        ),
        None => None,
    };

    let checkout = Checkout::fetch(
        &clone_url,
        auth.as_ref(),
        &work.branch,
        &work.root_directory,
    )
    .await
    .with_context(|| {
        format!(
            "could not read {} on branch {}",
            work.repository_full_name, work.branch
        )
    })?;

    let detection = detect::detect(&checkout.repository);
    let commit = checkout.commit.clone();
    let subject = checkout.subject.clone();
    checkout.discard().await;

    log.platform(
        store,
        &format!("Commit {} — {}", &commit[..commit.len().min(12)], subject),
    )
    .await;
    for note in &detection.notes {
        log.platform(store, note).await;
    }

    // Before anything is created in the cluster: a build we already know will fail
    // should cost the developer ten seconds, not a slot in the build queue.
    if let Some(blocker) = detection.blocker {
        anyhow::bail!("{blocker}");
    }

    if detection.framework == Framework::Unknown {
        anyhow::bail!("we could not work out how to build this repository");
    }

    if detection.builder == Builder::Dockerfile {
        // Said plainly rather than silently building with buildpacks, which would
        // ignore a Dockerfile the developer wrote on purpose.
        anyhow::bail!("Dockerfile builds are not available yet; buildpack builds are");
    }

    let (image_repository, tag) = image(work, &commit);
    let image_ref = format!("{}/{image_repository}:{tag}", config.registry_push_host);

    // One cache image per project rather than one per lockfile hash. The lifecycle
    // already keys each cached layer by its own content, so a tag that changed with
    // the lockfile would throw away a usable cache on every dependency bump instead of
    // letting the lifecycle decide what is still valid.
    let cache_image_ref = format!(
        "{}/{image_repository}-cache:latest",
        config.registry_push_host
    );

    let request_has_site = detection.site.is_some();
    let request = job::BuildRequest {
        deployment_id: work.deployment_id,
        workspace_id: work.workspace_id,
        clone_url,
        auth,
        commit: commit.clone(),
        root_directory: work.root_directory.clone(),
        image_ref: image_ref.clone(),
        cache_image_ref,
        builder_image: config.builder_image.clone(),
        builder_user: config.builder_user,
        insecure_registries: config.insecure_registries.clone(),
        build_env: detection
            .build_env
            .clone()
            .into_iter()
            .collect::<BTreeMap<_, _>>(),
        site: detection.site.as_ref().map(|site| job::SiteStep {
            bun_image: config.bun_image.clone(),
            build: site.build,
            folder: site.folder.clone(),
        }),
    };

    // Recorded before the build: a failed build still leaves behind what was
    // detected, which is most of what anyone wants when asking why it failed.
    store
        .record_runtime_profile(
            work,
            work.deployment_id,
            &detection.health_check_path,
            "web",
            detection.start_command.as_deref().unwrap_or_default(),
            detection.size,
        )
        .await?;

    let job_name = job::job_name(work.deployment_id);
    let unfinished = store
        .record_detection(
            work.deployment_id,
            framework_name(detection.framework),
            builder_name(detection.builder),
            &commit,
            &subject,
            &job_name,
        )
        .await?;
    if !unfinished {
        return Ok(Outcome::Cancelled);
    }

    let jobs: Api<Job> = Api::namespaced(kube.clone(), job::NAMESPACE);

    // A deployment retried by hand collides with its own previous Job, so the old one
    // is removed first — and waited for. Deletion is asynchronous: without the wait,
    // create races it and fails with "already exists", which then looks like a
    // platform fault rather than a retry.
    remove_job(&jobs, &job_name).await?;

    jobs.create(&PostParams::default(), &job::build_job(&request))
        .await
        .context("creating the build job")?;

    // The metered window opens here and closes when the Job stops, rather than
    // spanning the whole deployment — the release step waits on a readiness probe and
    // a customer should not pay build rates for the platform waiting.
    store.mark_build_started(work.deployment_id).await?;

    log.platform(store, "Building").await;

    let started = Started {
        commit,
        follow: true,
        prepared: request_has_site,
    };
    finish(store, kube, registry, config, work, log, &started).await
}

/// The repository and tag a deployment's image is pushed to.
///
/// Made only from what never changes during a deployment, so a builder that takes one
/// over looks for the image where the Job was told to push it.
fn image(work: &Work, commit: &str) -> (String, String) {
    (
        format!("{}/{}", work.workspace_slug, work.project_slug),
        format!(
            "{}-{}",
            &commit[..commit.len().min(12)],
            &work.deployment_id.to_string()[..8]
        ),
    )
}

/// Takes a build that has started to its end: follows its Job, then records its image.
async fn finish(
    store: &Store,
    kube: &kube::Client,
    registry: &registry::Registry,
    config: &Config,
    work: &Work,
    log: &mut LogWriter,
    started: &Started,
) -> Result<Outcome> {
    if started.follow {
        match follow(store, kube, work, log, started.prepared).await? {
            Some(true) => {}
            Some(false) => anyhow::bail!("the build did not complete successfully"),
            None => return Ok(Outcome::Cancelled),
        }
    }

    if !store.set_status(work.deployment_id, "publishing").await? {
        return Ok(Outcome::Cancelled);
    }

    let (image_repository, tag) = image(work, &started.commit);
    let digest = registry
        .digest(&image_repository, &tag)
        .await
        .context("the image was built but the registry did not report a digest")?;

    let pinned = format!("{}/{image_repository}@{digest}", config.registry_push_host);
    let Some(artifact_id) = store
        .record_artifact(work, &pinned, &digest, &started.commit)
        .await?
    else {
        return Ok(Outcome::Cancelled);
    };

    log.platform(store, &format!("Published {digest}")).await;
    tracing::info!(deployment = %work.deployment_id, artifact = %artifact_id, "built");

    Ok(Outcome::Built)
}

/// Follows a build's Job to its end and closes its metered window. Returns whether it
/// succeeded, or nothing if it was cancelled.
async fn follow(
    store: &Store,
    kube: &kube::Client,
    work: &Work,
    log: &mut LogWriter,
    prepared: bool,
) -> Result<Option<bool>> {
    let jobs: Api<Job> = Api::namespaced(kube.clone(), job::NAMESPACE);
    let job_name = job::job_name(work.deployment_id);

    // Beside the watch rather than inside it: following a step's output can wait for
    // as long as the step runs. Whatever the watch was doing is safe to abandon.
    let watched = tokio::select! {
        result = watch_build(kube, store, work, log, &job_name, prepared) => Some(result),
        () = store.until_cancelled(work.deployment_id, CANCELLATION_INTERVAL) => None,
    };

    let Some(succeeded) = watched else {
        // Stopped before its window is closed, so the window covers all it used. If it
        // cannot be stopped now, the window stays open and the next pass tries again.
        remove_job(&jobs, &job_name).await?;
        store.close_build_window(work.deployment_id, None).await?;
        return Ok(None);
    };

    // Closed before the result is examined, so a failed build is metered for the
    // capacity it used rather than slipping through unbilled. At the Job's own end when
    // it says one: a build taken over may have ended while there was no builder.
    let ended_at = match jobs.get_opt(&job_name).await {
        Ok(found) => found.as_ref().and_then(job::ended_at),
        Err(error) => {
            tracing::warn!(deployment = %work.deployment_id, "could not read when the build ended: {error:#}");
            None
        }
    };
    store
        .close_build_window(work.deployment_id, ended_at)
        .await?;

    succeeded.map(Some)
}

/// Follows the build's containers in order, copying their output into Postgres.
///
/// In order because they run in order: a failure in `fetch` means the repository could
/// not be read and `build` never starts, and a log that interleaved them would make
/// that harder to see rather than easier.
async fn watch_build(
    kube: &kube::Client,
    store: &Store,
    work: &Work,
    log: &mut LogWriter,
    job_name: &str,
    prepared: bool,
) -> Result<bool> {
    let pods: Api<Pod> = Api::namespaced(kube.clone(), job::NAMESPACE);
    let selector = format!("ryokai.dev/deployment={}", work.deployment_id);

    let jobs: Api<Job> = Api::namespaced(kube.clone(), job::NAMESPACE);
    let pod_name = wait_for_pod(&pods, &selector, &jobs, job_name).await?;

    // `prepare` exists only for a static site. Asking for its log otherwise would wait
    // out the retries for a container that will never start.
    let containers: &[&str] = if prepared {
        &["fetch", "configure", "prepare", "build"]
    } else {
        &["fetch", "configure", "build"]
    };
    for container in containers.iter().copied() {
        // The Job ended and its pod is gone, and its output with it.
        let Some(pod_name) = &pod_name else { break };
        if let Err(error) = stream_container(&pods, pod_name, container, store, log).await {
            // A container that never started has no log, which is not itself a
            // failure — the Job's own status decides that.
            tracing::debug!(container, "no log: {error:#}");
        }
    }

    loop {
        let job = jobs.get(job_name).await.context("reading the build job")?;
        let status = job.status.unwrap_or_default();

        if status.succeeded.unwrap_or(0) > 0 {
            return Ok(true);
        }
        if status.failed.unwrap_or(0) > 0 {
            let out_of_time = status
                .conditions
                .unwrap_or_default()
                .iter()
                .any(|condition| condition.reason.as_deref() == Some("DeadlineExceeded"));
            if out_of_time {
                log.platform(
                    store,
                    &format!(
                        "The build ran out of time: it may take at most {} minutes.",
                        job::DEADLINE_SECONDS / 60
                    ),
                )
                .await;
            }
            if let Some(pod_name) = &pod_name {
                explain_failure(&pods, pod_name, store, log).await;
            }
            return Ok(false);
        }

        // A step that can never start leaves the pod pending until the deadline.
        if let Some(pod_name) = &pod_name
            && let Ok(pod) = pods.get(pod_name).await
            && let Some(line) = steps::stuck(&pod)
        {
            log.platform(store, &line).await;
            if let Err(error) = remove_job(&jobs, job_name).await {
                tracing::warn!("could not remove a stuck build job: {error:#}");
            }
            return Ok(false);
        }

        tokio::time::sleep(Duration::from_secs(2)).await;
    }
}

/// Writes why the build's steps stopped, from the pod's status, after their output.
///
/// The part of a failure that has no output: a step the runtime could not start, or
/// one killed for its memory. Without it a log that failed in seconds just stops.
async fn explain_failure(pods: &Api<Pod>, pod_name: &str, store: &Store, log: &mut LogWriter) {
    let pod = match pods.get(pod_name).await {
        Ok(pod) => pod,
        Err(error) => {
            tracing::warn!("could not read the failed build pod: {error:#}");
            return;
        }
    };
    for line in steps::failures(&pod) {
        log.platform(store, &line).await;
    }
}

/// Deletes a Job if it exists, and waits until the API stops reporting it.
async fn remove_job(jobs: &Api<Job>, name: &str) -> Result<()> {
    // Foreground propagation so the pods go with it; an orphaned build pod would keep
    // running, keep its slot in the quota, and keep writing to a log nobody reads.
    let deleted = jobs
        .delete(
            name,
            &DeleteParams {
                propagation_policy: Some(PropagationPolicy::Foreground),
                ..DeleteParams::default()
            },
        )
        .await;

    match deleted {
        Ok(_) => {}
        // The normal case: there was no old Job.
        Err(kube::Error::Api(response)) if response.code == 404 => return Ok(()),
        // Anything else may have left it running.
        Err(error) => return Err(error).context("removing the old build job"),
    }

    for _ in 0..60 {
        if jobs
            .get_opt(name)
            .await
            .context("checking the old job")?
            .is_none()
        {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    anyhow::bail!("the previous build job for this deployment is still being removed")
}

/// Waits for the build's pod. Returns nothing if its Job has ended and the pod is gone:
/// the cluster removes it when a Job runs out of time, and a builder taking the build
/// over may arrive after that.
async fn wait_for_pod(
    pods: &Api<Pod>,
    selector: &str,
    jobs: &Api<Job>,
    job_name: &str,
) -> Result<Option<String>> {
    let deadline = tokio::time::Instant::now() + POD_APPEARANCE_TIMEOUT;

    while tokio::time::Instant::now() < deadline {
        let found = pods
            .list(&ListParams::default().labels(selector))
            .await
            .context("listing build pods")?;

        if let Some(pod) = found.items.first() {
            return Ok(Some(pod.name_any()));
        }

        let job = jobs.get(job_name).await.context("reading the build job")?;
        if job::ended_at(&job).is_some() {
            return Ok(None);
        }

        tokio::time::sleep(Duration::from_secs(2)).await;
    }

    anyhow::bail!("the build pod never started")
}

async fn stream_container(
    pods: &Api<Pod>,
    pod_name: &str,
    container: &str,
    store: &Store,
    log: &mut LogWriter,
) -> Result<()> {
    let params = LogParams {
        container: Some(container.to_owned()),
        follow: true,
        ..LogParams::default()
    };

    // A step has no log until it starts, and it starts only once every step before it
    // has finished, which can be many minutes. One that never will (an earlier step
    // failed, or its image cannot be pulled) is skipped at once rather than waited for.
    let deadline = tokio::time::Instant::now() + STEP_START_TIMEOUT;
    loop {
        let pod = pods.get(pod_name).await.context("reading the build pod")?;
        if steps::stuck(&pod).is_some() {
            return Ok(());
        }
        match steps::step(&pod, container) {
            steps::Step::Started => break,
            steps::Step::Never(_) => return Ok(()),
            steps::Step::Pending => {}
        }
        if tokio::time::Instant::now() >= deadline {
            anyhow::bail!("{container} never started");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
    }

    // Retried briefly: the log can lag the status that says the step started.
    let mut stream = None;
    for _ in 0..10 {
        match pods.log_stream(pod_name, &params).await {
            Ok(opened) => {
                stream = Some(opened);
                break;
            }
            Err(_) => tokio::time::sleep(Duration::from_secs(1)).await,
        }
    }

    let Some(stream) = stream else {
        anyhow::bail!("could not open the log for {container}");
    };

    // futures-io rather than tokio-io: kube hands back the former, and the two have
    // separate AsyncBufRead traits.
    let mut lines = stream.lines();
    while let Some(line) = lines.next().await {
        let line = line.context("reading the build log")?;
        log.output(store, &line).await;
    }

    Ok(())
}

/// Writes log lines, redacted, with a sequence that survives restarts of the stream.
struct LogWriter {
    workspace_id: uuid::Uuid,
    deployment_id: uuid::Uuid,
    sequence: i32,
    output: Output,
}

impl LogWriter {
    /// Continues the deployment's log, which an earlier builder may have started.
    async fn open(store: &Store, work: &Work) -> Result<Self> {
        let position = store.log_position(work.deployment_id).await?;
        Ok(Self {
            workspace_id: work.workspace_id,
            deployment_id: work.deployment_id,
            sequence: position.next_sequence,
            output: Output::new(position.output_lines),
        })
    }

    /// Ryokai's own commentary, marked as such so a developer can tell it from their
    /// build tool's output.
    async fn platform(&mut self, store: &Store, message: &str) {
        self.write(store, "platform", message).await;
    }

    async fn output(&mut self, store: &Store, message: &str) {
        // Redacted here, before it reaches the database, so the stored log never
        // contained the secret.
        let Some(line) = self.output.next(message) else {
            return;
        };

        self.write(store, "stdout", &line).await;
    }

    async fn write(&mut self, store: &Store, stream: &str, message: &str) {
        let sequence = self.sequence;
        self.sequence += 1;

        // A log line that cannot be stored must not fail the build. The build is the
        // thing the customer asked for.
        if let Err(error) = store
            .append_log(
                self.workspace_id,
                self.deployment_id,
                sequence,
                stream,
                message,
            )
            .await
        {
            tracing::warn!("could not store a log line: {error:#}");
        }
    }
}

const fn framework_name(framework: Framework) -> &'static str {
    framework.as_str()
}

const fn builder_name(builder: Builder) -> &'static str {
    builder.as_str()
}

/// Failure reasons are one line. A wall of text in a status field is not read.
fn first_line(message: &str) -> String {
    message.lines().next().unwrap_or(message).trim().to_owned()
}
