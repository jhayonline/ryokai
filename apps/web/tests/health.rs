//! What is live and what needs fixing, read from real pods and deployments as
//! `ryokai_app`. The rules are tested in the service; this is that the query feeds them.

mod support;

use ryokai_web_ui::backend::services::{
    Refused,
    health::{self, Health, Live},
};
use sea_orm::{ConnectionTrait, prelude::Uuid};
use support::TestApp;

const OWNER: Uuid = Uuid::from_u128(0x1A);
const STRANGER: Uuid = Uuid::from_u128(0x1B);
const MINE: Uuid = Uuid::from_u128(0xA);
const WEB: Uuid = Uuid::from_u128(0x100);
const ENV: Uuid = Uuid::from_u128(0x200);
const PREVIEW: Uuid = Uuid::from_u128(0x201);
const PROFILE: Uuid = Uuid::from_u128(0x500);
const CHECK: Uuid = Uuid::from_u128(0x600);

fn revision(n: u128) -> Uuid {
    Uuid::from_u128(0x300 + n)
}

/// A project set to revision 2 of 3, which may sleep and has a web process and a worker.
async fn boot() -> TestApp {
    let app = TestApp::boot().await;
    let digest = format!("sha256:{}", "a".repeat(64));
    run(&app, &format!(
        "INSERT INTO users (id, email, name) VALUES ('{OWNER}', 'o@example.com', 'O'), ('{STRANGER}', 's@example.com', 'S');
         INSERT INTO workspaces (id, name, slug) VALUES ('{MINE}', 'Mine', 'mine');
         INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES ('{MINE}', '{OWNER}', 'owner', now());
         INSERT INTO projects (id, workspace_id, name, slug) VALUES ('{WEB}', '{MINE}', 'Web', 'web');
         INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, region, status)
             VALUES ('{ENV}', '{WEB}', '{MINE}', 'production', 'production', 'main', 'accra-1', 'running'),
                    ('{PREVIEW}', '{WEB}', '{MINE}', 'pr-1', 'preview', 'fix', 'accra-1', 'failed');
         INSERT INTO runtime_profiles (id, workspace_id, health_check_path, sleep_eligible) VALUES ('{PROFILE}', '{MINE}', '/', true);
         INSERT INTO process_specs (workspace_id, runtime_profile_id, process_type, command, size, replica_floor, replica_ceiling)
             VALUES ('{MINE}', '{PROFILE}', 'web', '', 'nano', 0, 1), ('{MINE}', '{PROFILE}', 'worker', 'work', 'nano', 1, 1);
         WITH artifact AS (
             INSERT INTO artifacts (workspace_id, project_id, image_ref, image_digest)
             VALUES ('{MINE}', '{WEB}', 'r/web@{digest}', '{digest}') RETURNING id
         )
         INSERT INTO revisions (id, workspace_id, environment_id, artifact_id, runtime_profile_id, version)
             SELECT v.id, '{MINE}', '{ENV}', artifact.id, '{PROFILE}', v.version
             FROM artifact, (VALUES ('{}'::uuid, 1), ('{}'::uuid, 2), ('{}'::uuid, 3)) AS v(id, version);
         UPDATE environments SET active_revision_id = '{}' WHERE id = '{ENV}'",
        revision(1), revision(2), revision(3), revision(2)
    ))
    .await;
    app
}

async fn run(app: &TestApp, sql: &str) {
    app.owner()
        .execute_unprepared(sql)
        .await
        .unwrap_or_else(|error| panic!("{sql}: {error}"));
}

/// A pod of revision `n`, last seen and started `seen` and `started` ago.
async fn pod(app: &TestApp, n: u128, process: &str, phase: &str, seen: &str, more: (&str, &str)) {
    let (column, value) = more;
    run(app, &format!(
        "INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, started_at, last_seen_at{column})
         VALUES ('{MINE}', '{ENV}', '{}', gen_random_uuid()::text, 'ns', 'pod', '{process}', '{phase}', now() - interval '{seen}', now() - interval '{seen}'{value})",
        revision(n)
    ))
    .await;
}

/// A deployment, `order` minutes after the first.
async fn deployed(app: &TestApp, order: i32, status: &str, set: &str) -> Uuid {
    let id = Uuid::new_v4();
    let reason = if status == "failed" {
        "'It broke'"
    } else {
        "NULL"
    };
    run(app, &format!(
        "INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, started_at, failure_reason, queued_at)
             VALUES ('{id}', '{MINE}', '{ENV}', 'push', '{status}', 'main', now(), {reason}, now() - interval '1 day' + {order} * interval '1 minute');
         UPDATE deployments SET updated_at = now(){set} WHERE id = '{id}'"
    ))
    .await;
    id
}

async fn read(app: &TestApp) -> Health {
    let mut all = health::list(app.app_db(), MINE, OWNER, Some("web"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(all.len(), 1, "a preview is not an app of its own");
    all.remove(0)
}

async fn no_pods(app: &TestApp) {
    run(app, "DELETE FROM replicas").await;
}

const NOTHING_MORE: (&str, &str) = ("", "");

#[tokio::test]
#[serial_test::file_serial]
async fn what_is_live_comes_from_the_pods_that_serve_it() {
    let app = boot().await;

    // Its status says running, but nothing serves it and it may sleep.
    assert_eq!(read(&app).await.live, Live::Asleep { version: 2 });

    // A worker, a check, and one that has stopped do not serve it.
    pod(&app, 2, "worker", "ready", "1 second", NOTHING_MORE).await;
    let check = format!(", '{CHECK}'");
    pod(
        &app,
        2,
        "web",
        "ready",
        "1 second",
        (", checking_deployment_id", &check),
    )
    .await;
    pod(
        &app,
        2,
        "web",
        "ready",
        "1 second",
        (", stopped_at", ", now()"),
    )
    .await;
    assert_eq!(read(&app).await.live, Live::Asleep { version: 2 });

    pod(&app, 2, "web", "ready", "1 second", NOTHING_MORE).await;
    assert!(matches!(
        read(&app).await.live,
        Live::Running { version: 2, .. }
    ));

    // Not seen for longer than the controller ever takes.
    no_pods(&app).await;
    pod(&app, 2, "web", "ready", "10 minutes", NOTHING_MORE).await;
    assert!(matches!(
        read(&app).await.live,
        Live::Unconfirmed {
            version: 2,
            seen: Some(_)
        }
    ));

    // The new one has crashed, and the newest seen of the others serves.
    no_pods(&app).await;
    pod(&app, 2, "web", "unhealthy", "1 second", NOTHING_MORE).await;
    assert_eq!(read(&app).await.live, Live::NotRunning { version: 2 });
    pod(&app, 1, "web", "ready", "1 second", NOTHING_MORE).await;
    assert!(matches!(
        read(&app).await.live,
        Live::RunningOlder {
            version: 1,
            wanted: 2,
            ..
        }
    ));

    run(
        &app,
        &format!("UPDATE environments SET status = 'suspended' WHERE id = '{ENV}'"),
    )
    .await;
    assert_eq!(read(&app).await.live, Live::Paused);
    run(&app, &format!("UPDATE environments SET status = 'failed', active_revision_id = NULL WHERE id = '{ENV}'")).await;
    assert_eq!(read(&app).await.live, Live::Nothing);
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_app_with_no_web_process_is_running_when_its_worker_is() {
    let app = boot().await;
    run(&app, "DELETE FROM process_specs WHERE process_type = 'web'").await;
    pod(&app, 2, "worker", "ready", "1 second", NOTHING_MORE).await;
    assert!(matches!(
        read(&app).await.live,
        Live::Running { version: 2, .. }
    ));

    // And it cannot be asleep.
    no_pods(&app).await;
    assert!(matches!(read(&app).await.live, Live::Unconfirmed { .. }));
}

#[tokio::test]
#[serial_test::file_serial]
async fn one_just_switched_to_is_starting_rather_than_asleep() {
    let app = boot().await;
    deployed(
        &app,
        1,
        "releasing",
        &format!(", revision_id = '{}', switched_at = now()", revision(2)),
    )
    .await;
    assert_eq!(read(&app).await.live, Live::Starting { version: 2 });
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_failure_stays_until_someone_releases_something_newer() {
    let app = boot().await;
    deployed(&app, 1, "live", "").await;
    let failed = deployed(&app, 2, "failed", ", failure_kind = 'checking'").await;
    let open = || async { read(&app).await.failure.map(|failure| failure.id) };
    assert_eq!(
        open().await,
        Some(failed),
        "an older success does not fix it"
    );

    // Being replaced is nothing to fix, whenever it was recorded. Nor does it, being
    // cancelled, still being built, or Ryokai's own return to earlier code fix this.
    deployed(&app, 3, "failed", ", failure_kind = 'superseded'").await;
    deployed(
        &app,
        4,
        "failed",
        ", failure_reason = 'Superseded by a newer release.'",
    )
    .await;
    deployed(&app, 5, "live", ", automatic = true, trigger = 'rollback'").await;
    deployed(
        &app,
        6,
        "failed",
        ", automatic = true, trigger = 'rollback', failure_kind = 'checking'",
    )
    .await;
    let building = deployed(&app, 7, "building", "").await;
    deployed(&app, 8, "cancelled", "").await;
    assert_eq!(open().await, Some(failed));
    let latest = read(&app).await.latest.unwrap();
    assert_eq!(latest.id, building);
    assert!(latest.in_flight());

    // A customer's own rollback does.
    deployed(&app, 9, "live", ", trigger = 'rollback'").await;
    assert_eq!(open().await, None);

    // One from before kinds were recorded is still one to fix.
    let old = deployed(&app, 10, "failed", "").await;
    assert_eq!(open().await, Some(old));
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_release_that_started_late_is_not_left_to_fix() {
    let app = boot().await;
    let of = |n| {
        format!(
            ", failure_kind = 'starting', revision_id = '{}'",
            revision(n)
        )
    };
    deployed(&app, 1, "failed", &of(2)).await;
    assert!(read(&app).await.failure.is_some());
    pod(&app, 2, "web", "ready", "1 second", NOTHING_MORE).await;
    assert_eq!(read(&app).await.failure, None);

    let other = deployed(&app, 2, "failed", &of(3)).await;
    assert_eq!(read(&app).await.failure.map(|found| found.id), Some(other));
}

#[tokio::test]
#[serial_test::file_serial]
async fn nobody_outside_the_workspace_can_read_it() {
    let app = boot().await;
    assert_eq!(
        health::list(app.app_db(), MINE, STRANGER, None)
            .await
            .unwrap(),
        Err(Refused::NotFound)
    );
}
