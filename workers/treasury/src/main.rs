//! The treasury.
//!
//! The only component that may move money. It settles accrued usage into debits,
//! credits payments a verified webhook confirmed, enforces the spending limit, and
//! suspends a workspace whose balance has run out — then starts it again when the
//! balance comes back.
//!
//! Enforcement lives here rather than in the API because it has to happen whether or
//! not anyone is logged in: a wallet runs dry at three in the morning just as easily
//! as at noon.
//!
//! It holds no Kubernetes credentials and no payment credentials. Everything it does
//! is a write to Postgres; the controller follows, and the provider is only ever
//! spoken to by the web tier.

use anyhow::{Context, Result};
use ryokai_treasury::{metrics, pass, store::Store};
use std::time::Duration as StdDuration;
use tokio::signal::unix::{SignalKind, signal};

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ryokai_treasury=info,warn".into()),
        )
        .init();

    let database_url = std::env::var("RYOKAI_TREASURY_DATABASE_URL")
        .context("RYOKAI_TREASURY_DATABASE_URL is not set")?;

    let interval: u64 = std::env::var("RYOKAI_POLL_SECONDS")
        .unwrap_or_else(|_| "20".to_owned())
        .parse()
        .context("RYOKAI_POLL_SECONDS must be a whole number of seconds")?;

    let mut store = Store::connect(&database_url).await?;

    let gauges = std::sync::Arc::new(metrics::Metrics::default());
    metrics::serve(
        std::sync::Arc::clone(&gauges),
        std::env::var("RYOKAI_METRICS_LISTEN").unwrap_or_else(|_| "0.0.0.0:9105".to_owned()),
    );

    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut ticker = tokio::time::interval(StdDuration::from_secs(interval));

    tracing::info!(interval, "treasury started");

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if let Err(error) = pass(&mut store, &gauges).await {
                    // Logged and retried. A failed pass moved nothing: every statement
                    // in it is a transaction, so there is no half-settled state to
                    // unpick before the next one.
                    tracing::error!(%error, "a treasury pass failed");
                }
            }
            _ = terminate.recv() => break,
            _ = interrupt.recv() => break,
        }
    }

    tracing::info!("treasury stopped");
    Ok(())
}
