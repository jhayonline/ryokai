//! The release step.
//!
//! Binds a built artifact to an environment as a revision, then watches whether that
//! revision actually serves — and takes it back when it does not.
//!
//! It holds no Kubernetes credentials. Everything it does is a write to Postgres, and
//! the controller is what notices. That separation is the point: deciding what
//! production should be does not require the ability to change the cluster, so this
//! process does not have it.

mod metrics;
mod store;

use anyhow::{Context, Result};
use chrono::Utc;
use std::time::Duration;
use store::{Awaiting, Store};
use tokio::signal::unix::{SignalKind, signal};

/// How long a revision gets to start serving before it is taken back, by default.
///
/// Generous: a cold image pull on a small node plus a framework boot is not fast, and
/// rolling back a deploy that was about to work is worse than waiting a little. Short
/// enough that a broken deploy does not leave an environment down for an afternoon.
///
/// Configurable because the right number is a property of the cluster — its node
/// sizes, its registry, its network — and not of this code.
const DEFAULT_READINESS_SECONDS: i64 = 300;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ryokai_releaser=info,warn".into()),
        )
        .init();

    let database_url = std::env::var("RYOKAI_RELEASER_DATABASE_URL")
        .context("RYOKAI_RELEASER_DATABASE_URL is not set")?;
    let region = std::env::var("RYOKAI_REGION").unwrap_or_else(|_| "accra-1".to_owned());
    let interval: u64 = std::env::var("RYOKAI_POLL_SECONDS")
        .unwrap_or_else(|_| "5".to_owned())
        .parse()
        .context("RYOKAI_POLL_SECONDS must be a whole number of seconds")?;

    let readiness_deadline = chrono::Duration::seconds(
        std::env::var("RYOKAI_READINESS_SECONDS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(DEFAULT_READINESS_SECONDS),
    );

    let mut store = Store::connect(&database_url).await?;

    let gauges = std::sync::Arc::new(metrics::Metrics::default());
    metrics::serve(
        std::sync::Arc::clone(&gauges),
        std::env::var("RYOKAI_METRICS_LISTEN").unwrap_or_else(|_| "0.0.0.0:9103".to_owned()),
    );

    tracing::info!(
        %region,
        readiness_seconds = readiness_deadline.num_seconds(),
        "releaser starting"
    );

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut ticker = tokio::time::interval(Duration::from_secs(interval));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if !store.is_usable() {
                    tracing::warn!("database connection lost, reconnecting");
                    match Store::connect(&database_url).await {
                        Ok(reconnected) => store = reconnected,
                        Err(error) => {
                            tracing::error!("could not reconnect: {error:#}");
                            continue;
                        }
                    }
                }

                if let Err(error) = promote_ready(&mut store, &region, &gauges).await {
                    tracing::error!("promotion pass failed: {error:#}");
                }
                if let Err(error) =
                    confirm_or_roll_back(&mut store, &region, readiness_deadline, &gauges).await
                {
                    tracing::error!("readiness pass failed: {error:#}");
                }

                gauges.last_pass.touch();
            }
            _ = interrupt.recv() => break,
            _ = terminate.recv() => break,
        }
    }

    tracing::info!("stopping");
    Ok(())
}

async fn promote_ready(store: &mut Store, region: &str, gauges: &metrics::Metrics) -> Result<()> {
    for work in store.promotable(region).await? {
        match store.promote(&work).await {
            Ok((revision_id, version)) => {
                tracing::info!(
                    deployment = %work.deployment_id,
                    revision = %revision_id,
                    version,
                    "promoted"
                );
                gauges.promotions.increment();
                store
                    .log(
                        work.workspace_id,
                        work.deployment_id,
                        &format!("Released as revision {version}. Starting it up."),
                    )
                    .await?;
            }
            Err(error) => {
                // Left in `releasing` rather than failed: the artifact exists and the
                // next pass can try again. Failing a deployment whose image is
                // perfectly good would throw away a build somebody paid for.
                tracing::error!(deployment = %work.deployment_id, "could not promote: {error:#}");
            }
        }
    }

    Ok(())
}

async fn confirm_or_roll_back(
    store: &mut Store,
    region: &str,
    deadline: chrono::Duration,
    gauges: &metrics::Metrics,
) -> Result<()> {
    let waiting = store.awaiting(region).await?;
    gauges.awaiting_readiness.set(waiting.len() as u64);

    for work in waiting {
        if is_serving(&work) {
            store.mark_live(work.deployment_id).await?;
            store
                .log(
                    work.workspace_id,
                    work.deployment_id,
                    &format!("Revision {} is serving.", work.revision_version),
                )
                .await?;
            gauges.confirmations.increment();
            tracing::info!(deployment = %work.deployment_id, "live");
            continue;
        }

        // Somebody else moved the environment on — a newer deploy, or a rollback by
        // hand. This deployment is no longer what production is meant to be, and
        // rolling anything back on its behalf would undo their decision.
        if work.active_revision_id != Some(work.revision_id) {
            store
                .log(
                    work.workspace_id,
                    work.deployment_id,
                    "Superseded by a newer release.",
                )
                .await?;
            store
                .roll_back(
                    &work,
                    work.active_revision_id,
                    "Superseded by a newer release.",
                )
                .await?;
            continue;
        }

        if Utc::now() - work.promoted_at < deadline {
            continue;
        }

        let previous = store
            .previous_revision(work.environment_id, work.revision_version)
            .await?;
        let detail = store.failure_detail(work.revision_id).await?;

        // The reason names what Kubernetes said, when it said anything. "Did not
        // become ready" on its own tells a developer only that something is wrong.
        let reason = match (&detail, previous) {
            (Some(detail), Some(_)) => format!(
                "Revision {} did not start: {detail}. Rolled back to the previous revision.",
                work.revision_version
            ),
            (Some(detail), None) => format!(
                "Revision {} did not start: {detail}. There was no earlier revision to \
                 fall back to, so the environment is stopped.",
                work.revision_version
            ),
            (None, Some(_)) => format!(
                "Revision {} did not become ready within {} seconds. Rolled back to the \
                 previous revision.",
                work.revision_version,
                deadline.num_seconds()
            ),
            (None, None) => format!(
                "Revision {} did not become ready within {} seconds, and there was no \
                 earlier revision to fall back to.",
                work.revision_version,
                deadline.num_seconds()
            ),
        };

        store
            .log(work.workspace_id, work.deployment_id, &reason)
            .await?;
        store.roll_back(&work, previous, &reason).await?;

        tracing::warn!(
            deployment = %work.deployment_id,
            rolled_back_to = ?previous,
            "rolled back"
        );
    }

    Ok(())
}

/// Whether this deployment's revision is the one serving.
///
/// Both halves matter: the controller reporting the environment running, and the
/// environment still pointing at *this* revision. Running alone would call a
/// deployment live when a newer one had already replaced it.
fn is_serving(work: &Awaiting) -> bool {
    work.environment_status == "running" && work.active_revision_id == Some(work.revision_id)
}
