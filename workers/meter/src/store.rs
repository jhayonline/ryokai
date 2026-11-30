//! Accrual, expressed as two statements.
//!
//! Both are `INSERT ... SELECT ... ON CONFLICT DO NOTHING` over `generate_series`,
//! which is deliberate. Generating the minutes in Postgres rather than in Rust means
//! one round trip, one transaction, and — the part that matters — the unique
//! constraint decides what has already been accrued. A meter that worked out in
//! memory which minutes it had written would have to be right about its own history;
//! this one only has to be right about the window it is asking for.

use anyhow::{Context, Result};
use chrono::{DateTime, Duration, DurationRound as _, Utc};
use ryokai_shared::BUILD_DEADLINE_SECONDS;
use ryokai_shared::domain::{BillableResource, RATES};
use tokio_postgres::{Client, NoTls};

/// How the rates reach the query.
///
/// Built from the generated price list rather than written out here, so a reprice is
/// one edit to the contract and cannot leave the meter accruing at an old rate while
/// the dashboard projects at a new one.
///
/// Per resource rather than once, because reserved capacity and process compute are
/// priced identically today and that is a decision rather than a law. Reading both
/// from the contract means a day when they differ needs no change here.
fn rate_values(resource: BillableResource) -> String {
    let rows: Vec<String> = RATES
        .iter()
        .filter(|rate| rate.resource == resource && rate.metered)
        .filter_map(|rate| {
            rate.shape
                .map(|shape| format!("('{shape}', {}::bigint)", rate.micropesewas))
        })
        .collect();

    rows.join(", ")
}

/// The one rate build minutes are charged at.
fn build_rate() -> Option<i64> {
    RATES
        .iter()
        .find(|rate| rate.resource == BillableResource::BuildMinutes && rate.metered)
        .map(|rate| rate.micropesewas)
}

#[derive(Debug)]
pub struct Store {
    client: Client,
    compute_rates: String,
    reserved_rates: String,
    database_rates: String,
    cache_rates: String,
    build_rate: i64,
}

/// What one pass accrued, for the metrics endpoint.
#[derive(Debug, Default, Clone, Copy)]
pub struct Accrued {
    pub compute_ticks: u64,
    /// Minutes charged to managed databases and caches, counted together.
    ///
    /// One number because the question an operator asks is whether datastores are
    /// accruing at all; the invoice keeps them apart, which is where it matters.
    pub datastore_ticks: u64,
    /// Minutes charged to an always-warm floor.
    ///
    /// Counted apart from compute even though the rate is the same, because the
    /// question a customer asks about reserved capacity is how much of the bill it
    /// accounts for. A number folded into compute cannot answer that.
    pub reserved_ticks: u64,
    pub build_ticks: u64,
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let (client, connection) = tokio_postgres::connect(database_url, NoTls)
            .await
            .context("connecting to Postgres")?;

        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::error!(%error, "database connection closed");
            }
        });

        let compute_rates = rate_values(BillableResource::ProcessCompute);
        anyhow::ensure!(
            !compute_rates.is_empty(),
            "the price list has no metered process_compute rates, so nothing would accrue"
        );

        let reserved_rates = rate_values(BillableResource::ReservedCapacity);
        anyhow::ensure!(
            !reserved_rates.is_empty(),
            "the price list has no metered reserved_capacity rates, so always-warm would be free"
        );

        let database_rates = rate_values(BillableResource::ManagedDatabase);
        anyhow::ensure!(
            !database_rates.is_empty(),
            "the price list has no metered managed_database rates, so databases would be free"
        );

        let cache_rates = rate_values(BillableResource::ManagedCache);
        anyhow::ensure!(
            !cache_rates.is_empty(),
            "the price list has no metered managed_cache rates, so caches would be free"
        );

        let build_rate = build_rate()
            .context("the price list has no metered build_minutes rate, so builds would be free")?;

        Ok(Self {
            client,
            compute_rates,
            reserved_rates,
            database_rates,
            cache_rates,
            build_rate,
        })
    }

    /// The newest minute already accrued for one resource.
    ///
    /// This is the whole restart story: the meter asks the ticks where it got to
    /// rather than keeping a cursor of its own, so there is no state to lose and
    /// nothing to reconcile after a crash.
    pub async fn watermark(&self, resource: BillableResource) -> Result<Option<DateTime<Utc>>> {
        let row = self
            .client
            .query_one(
                "SELECT max(minute_start) AS newest FROM usage_ticks
                 WHERE resource = $1::text::billable_resource",
                &[&resource.as_str()],
            )
            .await
            .context("reading the accrual watermark")?;

        Ok(row.get("newest"))
    }

    /// Accrues one minute per replica per minute it was running.
    ///
    /// A minute is charged when the replica overlapped any part of it, so a pod alive
    /// for ten seconds costs a minute. That is what minute resolution means, and
    /// rounding the other way would make a pod that lived entirely inside one minute
    /// free.
    ///
    /// The end of a running replica's window is `last_seen_at`, not now: the platform
    /// bills what the controller observed, so a controller that has stopped
    /// reconciling stops accruing rather than billing minutes nobody confirmed.
    ///
    /// `pending` is excluded. It is scheduled but has no container running, so no
    /// compute has been consumed — unlike a crash-looping pod, which is holding the
    /// capacity it was given and is charged for it.
    ///
    /// Called twice a pass, once for ordinary processes and once for the always-warm
    /// ones. Same minutes, same per-shape money, different line on the bill: a
    /// customer who pays to never be cold should be able to see what that cost
    /// without subtracting one number from another.
    pub async fn accrue_replicas(
        &self,
        from: DateTime<Utc>,
        through: DateTime<Utc>,
        reserved: bool,
    ) -> Result<u64> {
        let (resource, rates) = if reserved {
            ("reserved_capacity", &self.reserved_rates)
        } else {
            ("process_compute", &self.compute_rates)
        };

        let statement = format!(
            "INSERT INTO usage_ticks (
                 workspace_id, subject_kind, subject_id, environment_id, resource,
                 minute_start, quantity, unit, rate_micropesewas, amount_micropesewas, shape
             )
             SELECT r.workspace_id,
                    'replica'::usage_subject,
                    r.id,
                    r.environment_id,
                    '{resource}'::billable_resource,
                    m.minute,
                    1,
                    'minute',
                    rate.micropesewas,
                    rate.micropesewas,
                    ps.size::text
             FROM replicas r
             JOIN revisions rev ON rev.id = r.revision_id
             JOIN process_specs ps
                 ON ps.runtime_profile_id = rev.runtime_profile_id
                AND ps.process_type = r.process_type
             JOIN (VALUES {rates}) AS rate(size, micropesewas) ON rate.size = ps.size::text
             CROSS JOIN LATERAL generate_series(
                 greatest(date_trunc('minute', r.started_at), $1::timestamptz),
                 least(
                     date_trunc('minute', coalesce(r.stopped_at, r.last_seen_at)),
                     $2::timestamptz
                 ),
                 interval '1 minute'
             ) AS m(minute)
             WHERE r.phase <> 'pending'
               AND ps.reserved = $3
               -- A copy started to check a release is free for now. It gets no
               -- traffic, and is recorded only so that the release step can see it.
               AND r.checking_deployment_id IS NULL
               -- A static site is files: no compute charge, as detection tells the
               -- customer when it builds one. It may still be served from a pod, which
               -- is the platform's cost, not theirs.
               AND NOT EXISTS (
                   SELECT 1 FROM deployments built
                    WHERE built.revision_id = rev.id AND built.framework = 'static'
               )
               AND coalesce(r.stopped_at, r.last_seen_at) >= $1::timestamptz
               AND r.started_at <= $2::timestamptz + interval '1 minute'
             ON CONFLICT DO NOTHING",
        );

        self.client
            .execute(statement.as_str(), &[&from, &through, &reserved])
            .await
            .with_context(|| format!("accruing {resource}"))
    }

    /// Accrues one minute per managed datastore, per minute it was reachable.
    ///
    /// Billed from `available_at` rather than from when it was asked for: a database
    /// nobody can connect to yet is not one a customer has. And billed while the
    /// application in front of it sleeps, which is the uncomfortable half of
    /// scale-to-zero and is said plainly on the pricing page — a sleeping database is
    /// still holding the data.
    ///
    /// The end of the window is the moment it stopped being available. That is
    /// `updated_at` on a row no longer `available`, because the steward writes both
    /// in the same statement when it tears a datastore down.
    pub async fn accrue_datastores(
        &self,
        from: DateTime<Utc>,
        through: DateTime<Utc>,
        engine: &str,
    ) -> Result<u64> {
        let (resource, rates) = if engine == "valkey" {
            ("managed_cache", &self.cache_rates)
        } else {
            ("managed_database", &self.database_rates)
        };

        let statement = format!(
            "INSERT INTO usage_ticks (
                 workspace_id, subject_kind, subject_id, environment_id, resource,
                 minute_start, quantity, unit, rate_micropesewas, amount_micropesewas, shape
             )
             SELECT d.workspace_id,
                    'datastore'::usage_subject,
                    d.id,
                    d.environment_id,
                    '{resource}'::billable_resource,
                    m.minute,
                    1,
                    'minute',
                    rate.micropesewas,
                    rate.micropesewas,
                    d.size::text
             FROM datastores d
             JOIN (VALUES {rates}) AS rate(size, micropesewas) ON rate.size = d.size::text
             CROSS JOIN LATERAL generate_series(
                 greatest(date_trunc('minute', d.available_at), $1::timestamptz),
                 least(
                     CASE
                       WHEN d.status = 'available' AND d.deleted_at IS NULL
                         THEN $2::timestamptz
                       ELSE date_trunc('minute', coalesce(d.deleted_at, d.updated_at))
                     END,
                     $2::timestamptz
                 ),
                 interval '1 minute'
             ) AS m(minute)
             WHERE d.available_at IS NOT NULL
               AND d.engine::text = $3
               AND d.available_at <= $2::timestamptz + interval '1 minute'
             ON CONFLICT DO NOTHING",
        );

        self.client
            .execute(statement.as_str(), &[&from, &through, &engine])
            .await
            .with_context(|| format!("accruing {resource}"))
    }

    /// Accrues one minute per build minute.
    ///
    /// Metered on the build Job's own window rather than the deployment's, so the
    /// release step's wait on a readiness probe is not charged at build rates.
    ///
    /// A build still running is accrued up to the last closed minute, which is how the
    /// dashboard shows a build costing money while it runs. A failed build is accrued
    /// too: it consumed the same capacity as one that worked.
    ///
    /// Never past the Job's deadline. A missing finish time can also mean the builder
    /// could not record one, and the cluster stops every build at the deadline, so
    /// there is nothing after it to charge for. Ticks cannot be taken back, so the
    /// limit has to be here rather than in whatever repairs the finish time later.
    pub async fn accrue_builds(&self, from: DateTime<Utc>, through: DateTime<Utc>) -> Result<u64> {
        self.client
            .execute(
                "INSERT INTO usage_ticks (
                     workspace_id, subject_kind, subject_id, environment_id, resource,
                     minute_start, quantity, unit, rate_micropesewas, amount_micropesewas
                 )
                 SELECT d.workspace_id,
                        'deployment'::usage_subject,
                        d.id,
                        d.environment_id,
                        'build_minutes'::billable_resource,
                        m.minute,
                        1,
                        'minute',
                        $3::bigint,
                        $3::bigint
                 FROM deployments d
                 CROSS JOIN LATERAL (
                     SELECT least(
                         coalesce(d.build_finished_at, now()),
                         d.build_started_at + $4::bigint * interval '1 second'
                     ) AS ended_at
                 ) AS build
                 CROSS JOIN LATERAL generate_series(
                     greatest(date_trunc('minute', d.build_started_at), $1::timestamptz),
                     least(date_trunc('minute', build.ended_at), $2::timestamptz),
                     interval '1 minute'
                 ) AS m(minute)
                 WHERE d.build_started_at IS NOT NULL
                   AND build.ended_at >= $1::timestamptz
                   AND d.build_started_at <= $2::timestamptz + interval '1 minute'
                 ON CONFLICT DO NOTHING",
                &[&from, &through, &self.build_rate, &BUILD_DEADLINE_SECONDS],
            )
            .await
            .context("accruing build minutes")
    }

    /// One pass over both resources.
    pub async fn accrue(&self, from: DateTime<Utc>, through: DateTime<Utc>) -> Result<Accrued> {
        Ok(Accrued {
            compute_ticks: self.accrue_replicas(from, through, false).await?,
            reserved_ticks: self.accrue_replicas(from, through, true).await?,
            datastore_ticks: self.accrue_datastores(from, through, "postgres").await?
                + self.accrue_datastores(from, through, "valkey").await?,
            build_ticks: self.accrue_builds(from, through).await?,
        })
    }
}

/// Where a pass should start reading from.
///
/// Normally a short step back from the newest tick, which keeps each pass cheap. The
/// step back matters: the controller can insert a replica row whose `started_at` is
/// already a minute or two old, and a window that began exactly at the watermark
/// would skip those minutes forever.
///
/// Clamped to a maximum lookback so a meter that has been down for a week does not
/// come back and scan a week — it accrues what it can reach and says what it skipped,
/// rather than taking the database down trying to be complete.
#[must_use]
pub fn window_start(
    watermark: Option<DateTime<Utc>>,
    now: DateTime<Utc>,
    overlap: Duration,
    max_lookback: Duration,
) -> DateTime<Utc> {
    // Truncated to the minute, and not as a tidiness measure: this value becomes the
    // first argument to generate_series, so every minute the series produces inherits
    // its seconds. usage_ticks requires minute_start to be a whole minute, so an
    // untruncated floor fails every insert in the pass.
    //
    // For a resource that has never been accrued the watermark is null, which pins the
    // window to the floor — so the failure does not clear on the next pass either. A
    // workspace's first managed database was never billed at all.
    let floor = (now - max_lookback)
        .duration_trunc(Duration::minutes(1))
        .unwrap_or(now - max_lookback);

    match watermark {
        Some(newest) => {
            let wanted = newest - overlap;
            if wanted < floor { floor } else { wanted }
        }
        // Nothing has ever been accrued: start at the floor rather than at the
        // beginning of time.
        None => floor,
    }
}

/// The last minute that has fully elapsed.
///
/// A minute still in progress is not accrued. It would be written with a whole
/// minute's quantity — correct under the overlap rule, but it would mean a dashboard
/// figure that jumps a minute ahead of reality, and an in-progress minute is the one
/// number a customer would check against a clock.
#[must_use]
pub fn last_closed_minute(now: DateTime<Utc>) -> DateTime<Utc> {
    now.duration_trunc(Duration::minutes(1))
        .unwrap_or(now)
        .checked_sub_signed(Duration::minutes(1))
        .unwrap_or(now)
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use chrono::TimeZone as _;

    fn at(hour: u32, minute: u32, second: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 10, 28, hour, minute, second)
            .unwrap()
    }

    #[test]
    fn the_price_list_reaches_the_query() {
        let values = rate_values(BillableResource::ProcessCompute);

        // Every size, and the rate from the contract rather than a number typed here.
        for size in ["nano", "micro", "small", "medium", "large"] {
            assert!(values.contains(&format!("('{size}'")), "{size} is missing");
        }
        assert!(
            values.contains("69444"),
            "the nano rate is not the contract's"
        );
    }

    #[test]
    fn unmetered_rates_are_left_out() {
        // persistent_volume and the rest are published but not accrued. Including
        // them here would bill for something the meter cannot measure.
        let values = rate_values(BillableResource::ProcessCompute);
        assert!(!values.contains("3472"));
        assert!(build_rate().is_some());
    }

    #[test]
    fn a_pass_starts_a_little_before_the_watermark() {
        // The overlap is not decoration: a replica row can arrive with a started_at
        // already a minute old, and a window beginning exactly at the watermark would
        // never accrue those minutes.
        let start = window_start(
            Some(at(10, 30, 0)),
            at(10, 35, 0),
            Duration::minutes(15),
            Duration::hours(6),
        );

        assert_eq!(start, at(10, 15, 0));
    }

    #[test]
    fn a_long_outage_is_bounded_rather_than_complete() {
        // Down for a week. It accrues what it can reach instead of scanning a week.
        let start = window_start(
            Some(at(10, 0, 0) - Duration::days(7)),
            at(10, 0, 0),
            Duration::minutes(15),
            Duration::hours(6),
        );

        assert_eq!(start, at(4, 0, 0));
    }

    #[test]
    fn a_meter_that_has_never_run_starts_at_the_floor() {
        let start = window_start(
            None,
            at(10, 0, 0),
            Duration::minutes(15),
            Duration::hours(6),
        );
        assert_eq!(start, at(4, 0, 0));
    }

    #[test]
    fn the_floor_is_a_whole_minute() {
        // Every other test here passes a `now` already on a minute boundary, which is
        // the one thing Utc::now() never is. With 45 seconds on the clock an
        // untruncated floor carried them into generate_series and every tick it
        // produced was rejected by usage_ticks_minute_truncated.
        let start = window_start(
            None,
            at(10, 0, 45),
            Duration::minutes(15),
            Duration::hours(6),
        );

        assert_eq!(start, at(4, 0, 0));
    }

    #[test]
    fn a_bounded_outage_floor_is_also_a_whole_minute() {
        // The same floor, reached by the other route: a watermark so old that the
        // lookback wins.
        let start = window_start(
            Some(at(10, 0, 0) - Duration::days(7)),
            at(10, 0, 45),
            Duration::minutes(15),
            Duration::hours(6),
        );

        assert_eq!(start, at(4, 0, 0));
    }

    #[test]
    fn the_minute_in_progress_is_not_accrued() {
        // 10:30:45 means 10:29 is the last minute that has fully elapsed. Accruing
        // 10:30 would put the dashboard a minute ahead of the clock.
        assert_eq!(last_closed_minute(at(10, 30, 45)), at(10, 29, 0));
        assert_eq!(last_closed_minute(at(10, 30, 0)), at(10, 29, 0));
    }
}
