//! The release step.
//!
//! Binds a built artifact to an environment as a revision, then watches whether that
//! revision actually serves — and takes it back when it does not.
//!
//! It holds no Kubernetes credentials. Everything it does is a write to Postgres, and
//! the controller is what notices. That separation is the point: deciding what
//! production should be does not require the ability to change the cluster, so this
//! process does not have it.

use anyhow::{Context, Result};
use ryokai_releaser::{confirm_or_roll_back, metrics, promote_ready, store::Store};
use std::time::Duration;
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
