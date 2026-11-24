//! The Kubernetes controller.
//!
//! Reads desired state from Postgres and makes the cluster match it, then reads the
//! cluster back and records what it saw. Postgres stays authoritative: this process
//! holds no state of its own, so it can be restarted at any point in a reconcile
//! without losing or duplicating anything.
//!
//! It holds the only credentials that can write to the cluster. Nothing in the web
//! tier does, which is why a dashboard vulnerability cannot become a cluster
//! compromise.

mod certificates;
mod config;
mod desired;
mod hostnames;
mod metrics;
mod naming;
mod objects;
mod reconcile;
mod secrets;
mod sizes;
mod store;

use anyhow::{Context, Result};
use config::Config;
use reconcile::Reconciler;
use std::time::Duration;
use store::Store;
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main]
async fn main() -> Result<()> {
    // rustls refuses to pick a cryptography backend for you when more than one could
    // apply, and the failure is a panic on the first TLS handshake — which is the
    // first call to the Kubernetes API, several seconds into a process that otherwise
    // looked healthy. Chosen here, at startup, where a mistake is immediate.
    rustls::crypto::ring::default_provider()
        .install_default()
        .map_err(|_| anyhow::anyhow!("a TLS backend was already installed"))?;

    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ryokai_conductor=info,warn".into()),
        )
        .init();

    let config = Config::from_env().context("reading configuration")?;

    let client = kube::Client::try_default()
        .await
        .context("connecting to the Kubernetes API")?;

    tracing::info!(
        region = %config.region,
        base_domain = %config.base_domain,
        interval = config.reconcile_interval_seconds,
        "conductor starting"
    );

    let metrics = std::sync::Arc::new(metrics::Metrics::default());
    metrics::serve(
        std::sync::Arc::clone(&metrics),
        std::env::var("RYOKAI_METRICS_LISTEN").unwrap_or_else(|_| "0.0.0.0:9101".to_owned()),
    );

    // Explicit resolvers when given, the host's own configuration otherwise. In the
    // cluster the pod's resolver is CoreDNS, which answers for internal names first
    // and caches — neither of which is wanted when the question is about a customer's
    // public zone.
    let resolver = hostnames::resolver(&config.dns_resolvers)?;

    let reconciler = Reconciler::new(client, config.clone());
    let mut store = Store::connect(&config.database_url).await?;

    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut ticker = tokio::time::interval(Duration::from_secs(config.reconcile_interval_seconds));
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                // A dead connection is reconnected rather than fatal: a database blip
                // should not stop a controller from reconciling a cluster that is
                // otherwise fine.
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

                // Hostname proofs before reconciling, so a name verified this pass
                // gets its Ingress rule in the same pass rather than the next one. A
                // failure here is logged and does not stop the reconcile: DNS being
                // unreachable should not stop the cluster being made to match the
                // database.
                if let Err(error) =
                    verify_hostnames(&store, &resolver, &config.region, &metrics).await
                {
                    tracing::error!("hostname verification failed: {error:#}");
                }

                // One failed pass is logged and retried on the next tick. Exiting
                // would leave the cluster at whatever the last partial pass managed.
                match reconciler.tick(&store).await {
                    Ok(report) => {
                        metrics.passes_completed.increment();
                        metrics.environments.set(report.environments);
                        metrics.environment_failures.set(report.failures);
                        metrics.namespaces_removed.add(report.namespaces_removed);
                        // Last, so the timestamp only moves on a pass that finished.
                        metrics.last_pass.touch();
                    }
                    Err(error) => {
                        metrics.passes_failed.increment();
                        tracing::error!("reconcile pass failed: {error:#}");
                    }
                }
            }

            // Nothing to drain: a pass is either complete or will be repeated, so
            // stopping between passes needs no cleanup.
            _ = interrupt.recv() => {
                tracing::info!("interrupted, stopping");
                break;
            }
            _ = terminate.recv() => {
                tracing::info!("terminated, stopping");
                break;
            }
        }
    }

    Ok(())
}

/// Looks for the proof on every hostname still waiting for one.
///
/// Each claim is independent: a lookup that times out for one domain must not stop
/// the others being checked, because one customer's unreachable nameserver would
/// otherwise hold up everybody's verification.
async fn verify_hostnames(
    store: &Store,
    resolver: &hickory_resolver::TokioResolver,
    region: &str,
    metrics: &metrics::Metrics,
) -> anyhow::Result<()> {
    let claims = store.unverified_hostnames(region).await?;

    metrics.hostnames_awaiting.set(claims.len() as u64);

    for claim in claims {
        let challenge = hostnames::challenge_name(&claim.hostname);

        let found = match hostnames::lookup_txt(resolver, &challenge).await {
            Ok(found) => found,
            Err(error) => {
                // A resolver failure is not the customer's answer. It is recorded as
                // a look that happened — so the dashboard's "last checked" stays
                // honest — and nothing is concluded from it.
                tracing::warn!(hostname = %claim.hostname, "could not resolve: {error:#}");
                store.hostname_checked(claim.id).await?;
                continue;
            }
        };

        let looked_for = (chrono::Utc::now() - claim.claimed_at)
            .to_std()
            .unwrap_or_default();

        match hostnames::assess(&found, &claim.token, looked_for, &challenge) {
            hostnames::Verdict::Verified => {
                store.hostname_verified(claim.id).await?;
                metrics.hostnames_verified.add(1);
                tracing::info!(hostname = %claim.hostname, "ownership proved");
            }
            hostnames::Verdict::StillLooking => {
                store.hostname_checked(claim.id).await?;
            }
            hostnames::Verdict::GaveUp(reason) => {
                store.hostname_failed(claim.id, &reason).await?;
                metrics.hostnames_abandoned.add(1);
                tracing::warn!(hostname = %claim.hostname, %reason, "stopped looking");
            }
        }
    }

    Ok(())
}
