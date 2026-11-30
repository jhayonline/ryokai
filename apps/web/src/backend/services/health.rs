//! What each project's visitors get now, and what happened to its latest change.
//!
//! Kept apart, because they are different questions: a deploy can fail and leave the
//! site exactly as it was.
//!
//! Nothing here says more than is known. An environment's status describes the revision
//! it points at, so an older one may still be serving while that says `deploying` or
//! `failed`, and it stays as it was if the controller stops. So what is live comes from
//! the pods, and only those the controller has seen lately.

use chrono::{DateTime, Duration, Utc};
use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, QueryResult, Statement, prelude::Uuid,
};

use super::{Refused, workspaces::role_in};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
};

/// How long after the controller last saw a pod it can still be relied on. It looks
/// every ten seconds by default, so this is about twelve looks: one slow pass is not a
/// problem to report.
pub const FRESH: Duration = Duration::minutes(2);

/// How long a pod may take to be ready before it counts as not working. The release
/// step gives a release the same.
const STARTING: Duration = Duration::minutes(5);

/// What visitors get now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Live {
    /// Nothing is set to be live.
    Nothing,
    /// Stopped by billing. Its data is kept.
    Paused,
    /// The live revision is ready.
    Running { version: i32, seen: DateTime<Utc> },
    /// The revision it is set to is not ready, and an older one is.
    RunningOlder {
        version: i32,
        wanted: i32,
        seen: DateTime<Utc>,
    },
    /// Nothing is ready yet, and it has not had long enough to call that a failure.
    Starting { version: i32 },
    /// Nothing is ready, and something should be.
    NotRunning { version: i32 },
    /// It has no pods, as it may when idle. Nothing is running to show that it will
    /// wake.
    Asleep { version: i32 },
    /// It should be running, but has not been seen lately.
    Unconfirmed {
        version: i32,
        seen: Option<DateTime<Utc>>,
    },
}

/// What is recorded about an environment and its pods. Only the pods that serve it:
/// not a check's, and not a worker's if it has a web process.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Observed {
    pub suspended: bool,
    /// The version of the revision it is set to.
    pub version: Option<i32>,
    pub can_sleep: bool,
    /// Whether it was switched to a release that is still being decided.
    pub releasing: bool,
    /// When a ready pod of that revision was last seen.
    pub ready: Option<DateTime<Utc>>,
    /// The newest other revision with a ready pod, and when it was last seen.
    pub older: Option<(i32, DateTime<Utc>)>,
    /// When a pod of that revision that is not ready was last seen.
    pub waiting: Option<DateTime<Utc>>,
    /// When the first of those started.
    pub waiting_since: Option<DateTime<Utc>>,
    /// Whether any of those has crashed.
    pub unhealthy: bool,
    /// When any pod, stopped or not, was last seen.
    pub last: Option<DateTime<Utc>>,
}

impl Observed {
    /// What visitors get, as far as is known at `now`.
    #[must_use]
    pub fn live(&self, now: DateTime<Utc>) -> Live {
        let fresh = |seen: DateTime<Utc>| now - seen < FRESH;

        if self.suspended {
            return Live::Paused;
        }
        let Some(version) = self.version else {
            return Live::Nothing;
        };
        if let Some(seen) = self.ready.filter(|seen| fresh(*seen)) {
            return Live::Running { version, seen };
        }
        if let Some((older, seen)) = self.older.filter(|(_, seen)| fresh(*seen)) {
            return Live::RunningOlder {
                version: older,
                wanted: version,
                seen,
            };
        }
        if self.waiting.is_some_and(fresh) {
            let overdue = self
                .waiting_since
                .is_some_and(|since| now - since >= STARTING);
            return if self.unhealthy || overdue {
                Live::NotRunning { version }
            } else {
                Live::Starting { version }
            };
        }
        // Pods that were never seen to stop, but have not been seen lately either.
        if self.ready.is_some() || self.older.is_some() || self.waiting.is_some() {
            return Live::Unconfirmed {
                version,
                seen: self.last,
            };
        }
        if self.releasing {
            return Live::Starting { version };
        }
        if self.can_sleep {
            return Live::Asleep { version };
        }
        Live::Unconfirmed {
            version,
            seen: self.last,
        }
    }
}

/// A deployment, as far as a project's health needs it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deployment {
    pub id: Uuid,
    pub status: String,
    /// What it failed at, if it failed since that has been recorded.
    pub failure_kind: Option<String>,
    pub failure_reason: Option<String>,
    pub commit: String,
    pub message: String,
    pub queued_at: DateTime<Utc>,
    pub revision_id: Option<Uuid>,
}

impl Deployment {
    #[must_use]
    pub fn in_flight(&self) -> bool {
        matches!(
            self.status.as_str(),
            "queued" | "detecting" | "building" | "publishing" | "releasing"
        )
    }
}

/// One project's production environment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Health {
    pub project: String,
    pub name: String,
    pub environment_id: Uuid,
    pub branch: String,
    pub live: Live,
    /// The newest deployment that was not cancelled, whoever started it.
    pub latest: Option<Deployment>,
    /// The newest failure still to be fixed. See [`FAILURE`].
    pub failure: Option<Deployment>,
}

/// The condition on a deployment `d` of environment `e` that it failed and is still to be
/// fixed: nothing newer that a person released has gone live.
///
/// Neither being replaced, nor a return to earlier code that Ryokai started itself, is
/// something to fix. Nor does that return going live fix what came before it: the
/// customer's change is still not live.
const FAILURE: &str = "d.status = 'failed' AND NOT d.automatic
     AND d.failure_kind IS DISTINCT FROM 'superseded'
     AND (d.failure_kind IS NOT NULL
          OR d.failure_reason <> 'Superseded by a newer release.')
     AND NOT EXISTS (SELECT 1 FROM deployments fixed
                      WHERE fixed.environment_id = e.id AND fixed.status = 'live'
                        AND NOT fixed.automatic
                        AND (fixed.queued_at, fixed.id) > (d.queued_at, d.id))";

/// The health of every project in the workspace, by name, or of one.
///
/// # Errors
///
/// Returns the database error if the query fails.
pub async fn list(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    project: Option<&str>,
) -> loco_rs::Result<Result<Vec<Health>, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    for capability in [Capability::ProjectView, Capability::EnvironmentView] {
        if let Err(forbidden) = rbac::require(role, capability) {
            return Ok(Err(Refused::Forbidden(forbidden.0)));
        }
    }

    let deployment = |name: &str, condition: &str| {
        format!(
            "LEFT JOIN LATERAL (
                 SELECT to_jsonb(found) AS {name} FROM (
                     SELECT d.id, d.status, d.failure_kind, d.failure_reason,
                            d.source_commit, d.source_message, d.queued_at, d.revision_id
                     FROM deployments d
                     WHERE d.environment_id = e.id AND {condition}
                     ORDER BY d.queued_at DESC, d.id DESC
                     LIMIT 1
                 ) found
             ) {name} ON true"
        )
    };
    let sql = format!(
        "SELECT p.slug, p.name, e.id AS environment_id, e.branch,
                e.status = 'suspended' AS suspended, e.active_revision_id,
                r.version,
                coalesce(shape.sleep_eligible AND web.replica_floor = 0, false) AS can_sleep,
                EXISTS (SELECT 1 FROM deployments d
                         WHERE d.environment_id = e.id AND d.status = 'releasing'
                           AND d.revision_id = e.active_revision_id
                           AND d.switched_at IS NOT NULL) AS releasing,
                pods.ready, pods.waiting, pods.waiting_since, pods.unhealthy, pods.last,
                older.version AS older_version, older.seen AS older_seen,
                latest.latest, failure.failure
         FROM projects p
         JOIN environments e ON e.project_id = p.id
              AND e.kind = 'production' AND e.deleted_at IS NULL
         LEFT JOIN revisions r ON r.id = e.active_revision_id
         LEFT JOIN runtime_profiles shape ON shape.id = r.runtime_profile_id
         LEFT JOIN process_specs web ON web.runtime_profile_id = shape.id
              AND web.process_type = 'web'
         LEFT JOIN LATERAL (
             SELECT max(c.last_seen_at) FILTER (WHERE up AND c.phase = 'ready') AS ready,
                    max(c.last_seen_at) FILTER (WHERE up AND c.phase <> 'ready') AS waiting,
                    min(c.started_at) FILTER (WHERE up AND c.phase <> 'ready') AS waiting_since,
                    coalesce(bool_or(up AND c.phase = 'unhealthy'), false) AS unhealthy,
                    max(c.last_seen_at) AS last
             FROM (SELECT c.*, c.stopped_at IS NULL AS up FROM replicas c) c
             WHERE c.environment_id = e.id AND c.revision_id = e.active_revision_id
               AND c.checking_deployment_id IS NULL
               AND (web.id IS NULL OR c.process_type = 'web')
         ) pods ON true
         LEFT JOIN LATERAL (
             SELECT other.version, max(c.last_seen_at) AS seen
             FROM replicas c
             JOIN revisions other ON other.id = c.revision_id
             WHERE c.environment_id = e.id AND c.revision_id <> e.active_revision_id
               AND c.checking_deployment_id IS NULL AND c.stopped_at IS NULL
               AND c.phase = 'ready' AND (web.id IS NULL OR c.process_type = 'web')
             GROUP BY other.version
             ORDER BY seen DESC, other.version DESC
             LIMIT 1
         ) older ON true
         {latest}
         {failure}
         WHERE p.workspace_id = $1 AND p.deleted_at IS NULL
           AND ($2::text IS NULL OR p.slug = $2)
         ORDER BY lower(p.name), p.slug",
        latest = deployment("latest", "d.status <> 'cancelled'"),
        failure = deployment("failure", FAILURE),
    );
    let rows = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [workspace_id.into(), project.map(str::to_owned).into()],
        ))
        .await?;
    tx.commit().await?;

    let now = Utc::now();
    let health = rows
        .iter()
        .map(|row| read(row, now))
        .collect::<loco_rs::Result<_>>()?;
    Ok(Ok(health))
}

fn read(row: &QueryResult, now: DateTime<Utc>) -> loco_rs::Result<Health> {
    let time =
        |name: &str| -> Result<Option<DateTime<Utc>>, sea_orm::DbErr> { row.try_get("", name) };
    let active: Option<Uuid> = row.try_get("", "active_revision_id")?;
    let older: Option<i32> = row.try_get("", "older_version")?;
    let observed = Observed {
        suspended: row.try_get("", "suspended")?,
        version: row.try_get("", "version")?,
        can_sleep: row.try_get("", "can_sleep")?,
        releasing: row.try_get("", "releasing")?,
        ready: time("ready")?,
        older: older.zip(time("older_seen")?),
        waiting: time("waiting")?,
        waiting_since: time("waiting_since")?,
        unhealthy: row
            .try_get::<Option<bool>>("", "unhealthy")?
            .unwrap_or_default(),
        last: time("last")?,
    };
    let live = observed.live(now);

    // One that took too long and was failed, but is running after all.
    let started_late = |failed: &Deployment| {
        matches!(live, Live::Running { .. })
            && failed.revision_id.is_some()
            && failed.revision_id == active
    };
    Ok(Health {
        project: row.try_get("", "slug")?,
        name: row.try_get("", "name")?,
        environment_id: row.try_get("", "environment_id")?,
        branch: row.try_get("", "branch")?,
        latest: deployment(row, "latest")?,
        failure: deployment(row, "failure")?.filter(|failed| !started_late(failed)),
        live,
    })
}

fn deployment(row: &QueryResult, column: &str) -> loco_rs::Result<Option<Deployment>> {
    #[derive(serde::Deserialize)]
    struct Found {
        id: Uuid,
        status: String,
        failure_kind: Option<String>,
        failure_reason: Option<String>,
        source_commit: String,
        source_message: String,
        queued_at: DateTime<Utc>,
        revision_id: Option<Uuid>,
    }

    row.try_get::<Option<serde_json::Value>>("", column)?
        .map(|value| {
            let found: Found = serde_json::from_value(value)?;
            Ok(Deployment {
                id: found.id,
                status: found.status,
                failure_kind: found.failure_kind,
                failure_reason: found.failure_reason,
                commit: found.source_commit,
                message: found.source_message,
                queued_at: found.queued_at,
                revision_id: found.revision_id,
            })
        })
        .transpose()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn now() -> DateTime<Utc> {
        DateTime::from_timestamp(1_800_000_000, 0).unwrap_or_default()
    }

    fn ago(seconds: i64) -> Option<DateTime<Utc>> {
        Some(now() - Duration::seconds(seconds))
    }

    /// Set to revision 3, with no pods.
    fn set() -> Observed {
        Observed {
            version: Some(3),
            ..Observed::default()
        }
    }

    #[test]
    fn it_is_running_only_while_it_is_seen_to_be() {
        let seen = |seconds| {
            Observed {
                ready: ago(seconds),
                last: ago(seconds),
                ..set()
            }
            .live(now())
        };
        assert!(matches!(seen(119), Live::Running { version: 3, .. }));
        assert_eq!(
            seen(120),
            Live::Unconfirmed {
                version: 3,
                seen: ago(120)
            }
        );
    }

    #[test]
    fn an_older_version_still_serving_is_not_an_outage() {
        let mut observed = Observed {
            older: Some((2, now())),
            waiting: ago(0),
            waiting_since: ago(3600),
            unhealthy: true,
            ..set()
        };
        assert_eq!(
            observed.live(now()),
            Live::RunningOlder {
                version: 2,
                wanted: 3,
                seen: now()
            }
        );

        // Once it has not been seen lately, it is the new one's state that is known.
        observed.older = Some((2, now() - FRESH));
        assert_eq!(observed.live(now()), Live::NotRunning { version: 3 });
    }

    #[test]
    fn what_is_not_ready_is_starting_until_it_crashes_or_takes_too_long() {
        let waiting = |since, unhealthy| {
            Observed {
                waiting: ago(5),
                waiting_since: ago(since),
                unhealthy,
                ..set()
            }
            .live(now())
        };
        assert_eq!(waiting(299, false), Live::Starting { version: 3 });
        assert_eq!(waiting(300, false), Live::NotRunning { version: 3 });
        assert_eq!(waiting(10, true), Live::NotRunning { version: 3 });
    }

    #[test]
    fn nothing_running_is_sleep_only_when_it_may_sleep_and_was_seen_to_stop() {
        let asleep = Observed {
            can_sleep: true,
            last: ago(40_000),
            ..set()
        };
        assert_eq!(asleep.live(now()), Live::Asleep { version: 3 });

        // A pod never seen to stop is one that cannot be vouched for.
        for lost in [
            Observed {
                ready: ago(600),
                ..asleep.clone()
            },
            Observed {
                waiting: ago(600),
                ..asleep.clone()
            },
            Observed {
                can_sleep: false,
                ..asleep.clone()
            },
        ] {
            assert!(matches!(
                lost.live(now()),
                Live::Unconfirmed { version: 3, .. }
            ));
        }

        let releasing = Observed {
            releasing: true,
            ..asleep
        };
        assert_eq!(releasing.live(now()), Live::Starting { version: 3 });
    }

    #[test]
    fn paused_and_nothing_live_come_before_anything_its_pods_say() {
        let paused = Observed {
            suspended: true,
            ready: ago(1),
            ..set()
        };
        assert_eq!(paused.live(now()), Live::Paused);
        let nothing = Observed {
            version: None,
            can_sleep: true,
            ..paused
        };
        assert_eq!(
            Observed {
                suspended: false,
                ..nothing
            }
            .live(now()),
            Live::Nothing
        );
    }
}
