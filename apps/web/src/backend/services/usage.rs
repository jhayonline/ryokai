//! What a workspace has used this month, and what the month is on course to cost.
//!
//! Read from `usage_ticks`, which `meter` writes one row per resource-minute with the
//! rate captured at the time. Nothing here prices anything: a tick's amount is what
//! that minute cost, and this only adds them up. The projection is the one estimate
//! on the page, and it is labelled as one.

use std::collections::BTreeMap;

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};

use super::{Refused, workspaces::role_in};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
};

/// One kind of resource, summed over the month so far.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceTotal {
    /// `process_compute`, `build_minutes`, `managed_database`, …
    pub resource: String,
    /// Minutes, or GB-minutes for storage: whatever the tick's unit is.
    pub quantity: i64,
    pub micropesewas: i64,
}

/// One project, so far and projected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProjectTotal {
    pub slug: String,
    pub name: String,
    pub so_far: i64,
    pub projected: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MonthUsage {
    pub month_start: chrono::DateTime<chrono::Utc>,
    pub so_far: i64,
    pub projected: i64,
    pub resources: Vec<ResourceTotal>,
    pub projects: Vec<ProjectTotal>,
    /// The first minute metered this month, when that is after the month began: the
    /// page says the month is incomplete rather than presenting a partial total as
    /// a whole one.
    pub measured_since: Option<DateTimeWithTimeZone>,
}

/// Resources charged for as long as something exists. Their last hour, carried to
/// the end of the month, is the best guess at the rest of it.
const STEADY: [&str; 5] = [
    "process_compute",
    "reserved_capacity",
    "managed_database",
    "managed_cache",
    "persistent_volume",
];

/// The start of the calendar month `now` is in, UTC (which is Accra's time).
#[must_use]
pub fn month_start(now: chrono::DateTime<chrono::Utc>) -> chrono::DateTime<chrono::Utc> {
    use chrono::{Datelike as _, TimeZone as _};
    chrono::Utc
        .with_ymd_and_hms(now.year(), now.month(), 1, 0, 0, 0)
        .single()
        .unwrap_or(now)
}

/// The start of the month after the one `now` is in.
fn next_month_start(now: chrono::DateTime<chrono::Utc>) -> chrono::DateTime<chrono::Utc> {
    use chrono::{Datelike as _, TimeZone as _};
    let (year, month) = if now.month() == 12 {
        (now.year() + 1, 1)
    } else {
        (now.year(), now.month() + 1)
    };
    chrono::Utc
        .with_ymd_and_hms(year, month, 1, 0, 0, 0)
        .single()
        .unwrap_or(now)
}

/// The month projected from what is known: steady resources at their last hour's
/// rate for every minute left, and builds at this month's daily average for every day
/// left. Integer micropesewas throughout.
#[must_use]
pub fn project(
    so_far: i64,
    steady_last_hour: i64,
    builds_so_far: i64,
    now: chrono::DateTime<chrono::Utc>,
) -> i64 {
    let start = month_start(now);
    let end = next_month_start(now);
    let minutes_left = (end - now).num_minutes().max(0);
    let elapsed_minutes = (now - start).num_minutes().max(1);
    let total_minutes = (end - start).num_minutes().max(1);
    let steady = steady_last_hour.saturating_mul(minutes_left) / 60;
    // Builds happen in bursts, so the month's own average is a steadier guide than the
    // last hour: one build in the last hour would otherwise project hundreds.
    let builds = builds_so_far.saturating_mul(total_minutes - elapsed_minutes) / elapsed_minutes;
    so_far.saturating_add(steady).saturating_add(builds)
}

/// This month's usage for the workspace.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn this_month(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    now: chrono::DateTime<chrono::Utc>,
) -> loco_rs::Result<Result<MonthUsage, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::BillingView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let start = month_start(now);
    let hour_ago = now - chrono::Duration::hours(1);

    // A build is counted against its deployment, which names the environment; every
    // other tick names its environment itself.
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT t.resource::text AS resource,
                    p.slug, p.name,
                    sum(t.quantity)::bigint AS quantity,
                    sum(t.amount_micropesewas)::bigint AS amount,
                    coalesce(sum(t.amount_micropesewas)
                             FILTER (WHERE t.minute_start >= $3), 0)::bigint AS last_hour,
                    min(t.minute_start) AS first_minute
               FROM usage_ticks t
               LEFT JOIN deployments d
                      ON t.subject_kind = 'deployment' AND d.id = t.subject_id
               LEFT JOIN environments e ON e.id = coalesce(t.environment_id, d.environment_id)
               LEFT JOIN projects p ON p.id = e.project_id
              WHERE t.workspace_id = $1 AND t.minute_start >= $2
              GROUP BY t.resource, p.slug, p.name",
            [workspace_id.into(), start.into(), hour_ago.into()],
        ))
        .await?;
    tx.commit().await?;

    let mut resources: BTreeMap<String, ResourceTotal> = BTreeMap::new();
    // (slug, name) -> (so far, steady last hour, builds so far)
    let mut projects: BTreeMap<(String, String), (i64, i64, i64)> = BTreeMap::new();
    let mut first: Option<DateTimeWithTimeZone> = None;
    for row in &rows {
        let resource: String = row.try_get("", "resource")?;
        let quantity: i64 = row.try_get("", "quantity")?;
        let amount: i64 = row.try_get("", "amount")?;
        let last_hour: i64 = row.try_get("", "last_hour")?;
        let first_minute: DateTimeWithTimeZone = row.try_get("", "first_minute")?;
        first = Some(first.map_or(first_minute, |seen| seen.min(first_minute)));

        let total = resources
            .entry(resource.clone())
            .or_insert_with(|| ResourceTotal {
                resource: resource.clone(),
                quantity: 0,
                micropesewas: 0,
            });
        total.quantity += quantity;
        total.micropesewas += amount;

        let slug: Option<String> = row.try_get("", "slug")?;
        let name: Option<String> = row.try_get("", "name")?;
        let key = (
            slug.unwrap_or_default(),
            name.unwrap_or_else(|| "A removed project".to_owned()),
        );
        let entry = projects.entry(key).or_default();
        entry.0 += amount;
        if STEADY.contains(&resource.as_str()) {
            entry.1 += last_hour;
        } else {
            entry.2 += amount;
        }
    }

    let mut projects: Vec<ProjectTotal> = projects
        .into_iter()
        .map(|((slug, name), (so_far, steady, builds))| ProjectTotal {
            slug,
            name,
            so_far,
            projected: project(so_far, steady, builds, now),
        })
        .collect();
    projects.sort_by(|a, b| b.projected.cmp(&a.projected).then(a.name.cmp(&b.name)));
    let mut resources: Vec<ResourceTotal> = resources.into_values().collect();
    resources.sort_by(|a, b| b.micropesewas.cmp(&a.micropesewas));

    let so_far = projects.iter().map(|project| project.so_far).sum();
    let projected = projects.iter().map(|project| project.projected).sum();
    // Usage counted from partway through the month is said to be partial.
    let measured_since = first.filter(|at| at.to_utc() > start + chrono::Duration::minutes(1));

    Ok(Ok(MonthUsage {
        month_start: start,
        so_far,
        projected,
        resources,
        projects,
        measured_since,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone as _;

    fn at(day: u32, hour: u32) -> chrono::DateTime<chrono::Utc> {
        chrono::Utc
            .with_ymd_and_hms(2026, 11, day, hour, 0, 0)
            .single()
            .unwrap_or_else(|| unreachable!())
    }

    #[test]
    fn the_month_is_the_calendar_month() {
        assert_eq!(month_start(at(24, 14)), at(1, 0));
        assert_eq!(
            next_month_start(at(24, 14)).to_rfc3339(),
            "2026-12-01T00:00:00+00:00"
        );
    }

    #[test]
    fn a_steady_site_projects_to_a_full_month() {
        // A nano process: 69,444 micropesewas a minute, so 4,166,640 an hour. Halfway
        // through a 30-day month it has cost half, and projects to the whole.
        let hourly = 69_444 * 60;
        let half = 69_444 * 60 * 24 * 15;
        let projected = project(half, hourly, 0, at(16, 0));
        assert_eq!(projected, 69_444 * 60 * 24 * 30);
    }

    #[test]
    fn builds_project_at_the_daily_average_not_the_last_hour() {
        // ₵0.12 of builds in the first 10 days becomes ₵0.36 for a 30-day month.
        let builds = 120_000_000;
        assert_eq!(project(builds, 0, builds, at(11, 0)), builds * 3);
    }

    #[test]
    fn nothing_used_projects_nothing() {
        assert_eq!(project(0, 0, 0, at(24, 14)), 0);
    }
}
