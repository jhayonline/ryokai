//! The warden.
//!
//! Decides what may sleep, records every sleep, and measures what each wake cost.
//!
//! KEDA holds the request and takes the Deployment from zero to one; this owns the
//! policy and the evidence. Keeping policy out of KEDA means replacing it later is a
//! component swap rather than an architecture change.
//!
//! It observes and records. The controller remains the only thing that writes to the
//! cluster, because two writers would be two opinions about what should be running.
//!
//! Compute accounting needs nothing from here. The meter bills replica minutes and
//! the controller stamps a replica stopped when its pod goes away, so an environment
//! that sleeps stops accruing by construction — and the meter arriving at that
//! independently is the check on this process rather than a duplicate of it.

use anyhow::{Context, Result};
use ryokai_warden::metrics;
use ryokai_warden::store::Store;
use std::time::Duration as StdDuration;
use tokio::signal::unix::{SignalKind, signal};

/// How many days of wakes the published numbers are computed over.
const LATENCY_WINDOW_DAYS: i32 = 7;

/// How long a started pod may take to answer before the wake is written off.
///
/// Measured from the pod's own birth rather than from the start of the sleep: a
/// fortnight asleep says nothing about how long this wake is taking. Generous,
/// because a cold image pull on a small node plus a runtime boot is not fast. Past
/// this the pod is not waking, it is broken, and leaving the window open would mean
/// the next genuine wake had nowhere to be recorded.
const WAKE_TIMEOUT_SECONDS: i64 = 180;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ryokai_warden=info,warn".into()),
        )
        .init();

    let database_url = std::env::var("RYOKAI_WARDEN_DATABASE_URL")
        .context("RYOKAI_WARDEN_DATABASE_URL is not set")?;
    let region = std::env::var("RYOKAI_REGION").unwrap_or_else(|_| "accra-1".to_owned());

    let interval: u64 = std::env::var("RYOKAI_POLL_SECONDS")
        .unwrap_or_else(|_| "10".to_owned())
        .parse()
        .context("RYOKAI_POLL_SECONDS must be a whole number of seconds")?;

    let mut store = Store::connect(&database_url).await?;

    let gauges = std::sync::Arc::new(metrics::Metrics::default());
    metrics::serve(
        std::sync::Arc::clone(&gauges),
        std::env::var("RYOKAI_METRICS_LISTEN").unwrap_or_else(|_| "0.0.0.0:9106".to_owned()),
    );

    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut ticker = tokio::time::interval(StdDuration::from_secs(interval));

    tracing::info!(interval, region = %region, "warden started");

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if let Err(error) = pass(&mut store, &gauges, &region).await {
                    tracing::error!(%error, "a warden pass failed");
                }
            }
            _ = terminate.recv() => break,
            _ = interrupt.recv() => break,
        }
    }

    tracing::info!("warden stopped");
    Ok(())
}

async fn pass(store: &mut Store, gauges: &metrics::Metrics, region: &str) -> Result<()> {
    let mut sleeping = 0_u64;

    for watched in store.watched(region).await? {
        // Recorded first, so the dashboard can explain itself whether or not anything
        // sleeps this pass.
        store.record_blocker(&watched).await?;

        let asleep = watched.live_replicas == 0;

        match (asleep, watched.open_window) {
            // Gone to zero with nothing recorded: a sleep has just begun.
            (true, None) => {
                // Only for something allowed to sleep. An eligible-looking
                // environment at zero replicas for any other reason — a failed
                // rollout, a deploy in flight — is not asleep, it is broken or busy,
                // and recording it as a sleep would put a wake latency on a failure.
                if watched.blocker.sleeps() && !watched.deploying {
                    store.record_sleep(&watched).await?;
                    gauges.sleeps.add(1);
                    sleeping += 1;

                    tracing::info!(
                        environment = %watched.environment_id,
                        idle_threshold = watched.idle_threshold_seconds,
                        "asleep; compute accrual has stopped"
                    );
                }
            }

            // Still at zero with a window open. The status is re-asserted rather
            // than left alone: the controller observes no ready pods and would
            // otherwise call this "deploying" forever, and a column with two writers
            // who disagree is a column nobody can trust.
            (true, Some(_)) => {
                store.record_sleep(&watched).await?;
                sleeping += 1;
            }

            // A replica is back and a window is open. The wake is not over when a pod
            // exists, though: it is over when the pod can answer. Closing on the first
            // sighting recorded a cold start of 0ms for something a visitor had just
            // waited seven seconds through.
            (false, Some(window)) => {
                let answering = watched.ready_replicas > 0;

                let stuck = match watched.newest_replica_started {
                    Some(born) => (chrono::Utc::now() - born).num_seconds() > WAKE_TIMEOUT_SECONDS,
                    // Nothing to measure from, so waiting would not produce a number.
                    None => true,
                };

                if !answering && !stuck {
                    // Started, not yet serving. The window stays open, because the
                    // part still to come is the part the visitor is still waiting on.
                    continue;
                }

                let trigger = if watched.deploying {
                    "deploy"
                } else {
                    "request"
                };

                let latency = store.record_wake(&watched, window, trigger).await?;
                gauges.wakes.add(1);

                match latency {
                    Some(ms) => tracing::info!(
                        environment = %watched.environment_id,
                        trigger,
                        latency_ms = ms,
                        "awake"
                    ),
                    None => {
                        // Given up on: the pod came back and never answered its probe.
                        // Counted rather than recorded as a fast wake, because a wake
                        // nobody could use is the opposite of a good number, and these
                        // figures get published.
                        gauges.unmeasured_wakes.add(1);
                        tracing::warn!(
                            environment = %watched.environment_id,
                            trigger,
                            "woke but never became ready; latency not measured"
                        );
                    }
                }
            }

            // Running, nothing recorded. The ordinary case.
            (false, None) => {}
        }
    }

    gauges.sleeping_environments.set(sleeping);

    // Published rather than estimated. Request wakes only — a deploy wake is one
    // nobody waited on, and counting it would improve the figure without improving
    // anything a customer felt.
    let latencies = store.wake_latencies(LATENCY_WINDOW_DAYS).await?;
    gauges.wake_p50_ms.set(metrics::quantile(&latencies, 0.5));
    gauges.wake_p95_ms.set(metrics::quantile(&latencies, 0.95));

    // The same measurements, split by framework, written where the dashboard and the
    // public pages can both read them. One source for a number that appears in two
    // places, because two sources would eventually disagree and the marketing one
    // would be the flattering one.
    let by_framework = store
        .wake_latencies_by_framework(LATENCY_WINDOW_DAYS)
        .await?;

    let published: Vec<(String, u64, u64, usize)> = by_framework
        .into_iter()
        .map(|(framework, sorted)| {
            let p50 = metrics::quantile(&sorted, 0.5);
            let p95 = metrics::quantile(&sorted, 0.95);
            (framework, p50, p95, sorted.len())
        })
        .collect();

    store
        .publish_wake_latencies(LATENCY_WINDOW_DAYS, &published)
        .await?;

    gauges.last_pass.touch();
    Ok(())
}
