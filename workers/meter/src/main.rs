//! Metering.
//!
//! Counts minutes of running compute and building, and writes one row per minute. It
//! charges nothing: this produces the numbers a wallet will later be debited against,
//! and running it against real traffic before any money moves is how pricing
//! assumptions get corrected for free.
//!
//! It holds no Kubernetes credentials. Compute usage comes from the `replicas` table
//! the controller observes the cluster into, so the meter and the cluster are never
//! two sources of truth that can disagree — and a controller that has stopped
//! reconciling stops the accrual rather than billing minutes nobody confirmed.

mod metrics;

use anyhow::{Context, Result};
use chrono::{Duration, Utc};
use ryokai_meter::store::{Store, last_closed_minute, window_start};
use ryokai_shared::domain::BillableResource;
use std::time::Duration as StdDuration;
use tokio::signal::unix::{SignalKind, signal};

/// How far before the watermark each pass starts reading.
///
/// The controller can insert a replica row whose `started_at` is already a minute or
/// two old, so a window beginning exactly at the watermark would skip those minutes
/// permanently. Fifteen minutes is far more slack than that needs and costs nothing,
/// because re-reading an accrued minute writes no row.
const OVERLAP_MINUTES: i64 = 15;

/// The furthest back a pass will ever read.
///
/// A meter down for a week should not come back and scan a week. It accrues what it
/// can reach and reports the lag, rather than taking the database down trying to be
/// complete about minutes that are already lost.
const MAX_LOOKBACK_HOURS: i64 = 6;

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ryokai_meter=info,warn".into()),
        )
        .init();

    let database_url = std::env::var("RYOKAI_METER_DATABASE_URL")
        .context("RYOKAI_METER_DATABASE_URL is not set")?;

    let interval: u64 = std::env::var("RYOKAI_POLL_SECONDS")
        .unwrap_or_else(|_| "30".to_owned())
        .parse()
        .context("RYOKAI_POLL_SECONDS must be a whole number of seconds")?;

    let overlap = Duration::minutes(
        std::env::var("RYOKAI_METER_OVERLAP_MINUTES")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(OVERLAP_MINUTES),
    );

    let max_lookback = Duration::hours(
        std::env::var("RYOKAI_METER_LOOKBACK_HOURS")
            .ok()
            .and_then(|value| value.parse().ok())
            .unwrap_or(MAX_LOOKBACK_HOURS),
    );

    let store = Store::connect(&database_url).await?;

    let gauges = std::sync::Arc::new(metrics::Metrics::default());
    metrics::serve(
        std::sync::Arc::clone(&gauges),
        std::env::var("RYOKAI_METRICS_LISTEN").unwrap_or_else(|_| "0.0.0.0:9104".to_owned()),
    );

    let mut terminate = signal(SignalKind::terminate())?;
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut ticker = tokio::time::interval(StdDuration::from_secs(interval));

    tracing::info!(
        interval,
        overlap_minutes = overlap.num_minutes(),
        lookback_hours = max_lookback.num_hours(),
        "meter started"
    );

    loop {
        tokio::select! {
            _ = ticker.tick() => {
                if let Err(error) = pass(&store, &gauges, overlap, max_lookback).await {
                    // Logged and retried. A pass that failed accrued nothing, and the
                    // next pass reads the same window again — which is the point of
                    // deriving the window from the ticks rather than from a cursor.
                    // The whole chain, not just its outermost context. "reading the
                    // accrual watermark" without the database error underneath sends
                    // somebody looking at the query instead of at the enum value the
                    // contract had and the schema did not.
                    tracing::error!(error = format!("{error:#}"), "a metering pass failed");
                }
            }
            _ = terminate.recv() => break,
            _ = interrupt.recv() => break,
        }
    }

    tracing::info!("meter stopped");
    Ok(())
}

async fn pass(
    store: &Store,
    gauges: &metrics::Metrics,
    overlap: Duration,
    max_lookback: Duration,
) -> Result<()> {
    let now = Utc::now();
    let through = last_closed_minute(now);

    // Compute and reserved capacity are written by one statement over one range, so
    // either one's newest minute proves the pass reached that minute. The later of
    // the two it is: taking the earlier would re-scan from the beginning of the
    // lookback for anyone who runs only always-warm processes, or only sleeping ones.
    let compute_mark = store.watermark(BillableResource::ProcessCompute).await?;
    let reserved_mark = store.watermark(BillableResource::ReservedCapacity).await?;
    let replica_mark = compute_mark.max(reserved_mark);

    // Datastores are written by their own statements over the same range, so the same
    // rule applies to the pair: the later of the two proves the pass reached it.
    let database_mark = store.watermark(BillableResource::ManagedDatabase).await?;
    let cache_mark = store.watermark(BillableResource::ManagedCache).await?;
    let datastore_mark = database_mark.max(cache_mark);

    // Across statements the opposite rule holds: the earlier of the two, so neither is
    // skipped when one has been quiet. Builds are intermittent, so the build watermark
    // is routinely much older than the replica one, and taking the replica watermark
    // would silently stop accruing the builds in between.
    let build_mark = store.watermark(BillableResource::BuildMinutes).await?;

    // Across statements, the earliest: a quiet week for one resource must not stop the
    // others being accrued. A workspace with no database at all leaves that watermark
    // null, which is `None` and therefore already the earliest — so the window is
    // pinned to the lookback until the first datastore exists, which is a short-lived
    // inefficiency and never a missed minute.
    let from = window_start(
        replica_mark.min(datastore_mark).min(build_mark),
        now,
        overlap,
        max_lookback,
    );

    let accrued = store.accrue(from, through).await?;

    gauges.compute_ticks.add(accrued.compute_ticks);
    gauges.reserved_ticks.add(accrued.reserved_ticks);
    gauges.datastore_ticks.add(accrued.datastore_ticks);
    gauges.build_ticks.add(accrued.build_ticks);
    gauges.last_pass.touch();

    // Measured after the pass, so it reflects what this pass achieved rather than
    // what it set out to do.
    let newest = store.watermark(BillableResource::ProcessCompute).await?;
    let lag = newest.map_or_else(
        || max_lookback.num_seconds(),
        |minute| (now - minute).num_seconds().max(0),
    );
    gauges.lag_seconds.set(u64::try_from(lag).unwrap_or(0));

    if accrued.compute_ticks > 0
        || accrued.reserved_ticks > 0
        || accrued.datastore_ticks > 0
        || accrued.build_ticks > 0
    {
        tracing::info!(
            compute_ticks = accrued.compute_ticks,
            reserved_ticks = accrued.reserved_ticks,
            datastore_ticks = accrued.datastore_ticks,
            build_ticks = accrued.build_ticks,
            from = %from,
            through = %through,
            "accrued"
        );
    }

    Ok(())
}
