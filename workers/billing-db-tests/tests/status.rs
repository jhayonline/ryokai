//! What the controller and the warden may say about an environment, when they must
//! not, and when one has to be kept awake.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use ryokai_conductor::store::Store;
use support::{ENVIRONMENT, PROJECT, WORKSPACE, World, id};

const CHOSEN: &str = "00000000-0000-0000-0000-000000000701";
const BEFORE: &str = "00000000-0000-0000-0000-000000000702";

async fn conductor(world: &World) -> Store {
    Store::connect(&world.url("conductor")).await.unwrap()
}

/// An environment set to `CHOSEN`, with `BEFORE` the revision it had.
async fn world() -> World {
    let world = World::new().await;
    let digest = format!("sha256:{}", "c".repeat(64));
    world
        .run(&format!(
            "WITH profile AS (
                 INSERT INTO runtime_profiles (workspace_id, health_check_path)
                 VALUES ('{WORKSPACE}', '/') RETURNING id
             ), artifact AS (
                 INSERT INTO artifacts (workspace_id, project_id, image_ref, image_digest)
                 VALUES ('{WORKSPACE}', '{PROJECT}', 'r/web@{digest}', '{digest}') RETURNING id
             )
             INSERT INTO revisions (id, workspace_id, environment_id, artifact_id, runtime_profile_id, version)
             SELECT r.id::uuid, '{WORKSPACE}', '{ENVIRONMENT}', artifact.id, profile.id, r.version
             FROM profile, artifact, (VALUES ('{CHOSEN}', 1), ('{BEFORE}', 2)) AS r(id, version)"
        ))
        .await;
    world
        .run(&format!(
            "UPDATE environments SET active_revision_id = '{CHOSEN}', status = 'deploying'"
        ))
        .await;
    world
}

async fn with_status(world: &World, status: &str) -> i64 {
    world
        .number(&format!(
            "SELECT count(*) AS n FROM environments WHERE status = '{status}'"
        ))
        .await
}

#[tokio::test]
async fn a_suspension_is_not_undone_by_what_the_controller_sees() {
    let world = world().await;
    let store = conductor(&world).await;

    // No pods, which is what suspending does, reads as an environment still deploying.
    for kept in ["suspended", "archived"] {
        world
            .run(&format!("UPDATE environments SET status = '{kept}'"))
            .await;
        for seen in ["deploying", "failed", "running"] {
            store
                .set_environment_status(id(ENVIRONMENT), id(CHOSEN), seen)
                .await
                .unwrap();
            assert_eq!(with_status(&world, kept).await, 1, "{kept}, seen {seen}");
        }
    }
}

#[tokio::test]
async fn a_status_seen_for_another_revision_is_not_recorded() {
    let world = world().await;
    let store = conductor(&world).await;

    // Seen before the customer rolled back. Recorded, it would say that the revision
    // they chose is serving, and the release step would call the rollback live.
    store
        .set_environment_status(id(ENVIRONMENT), id(BEFORE), "running")
        .await
        .unwrap();
    assert_eq!(with_status(&world, "deploying").await, 1);

    store
        .set_environment_status(id(ENVIRONMENT), id(CHOSEN), "running")
        .await
        .unwrap();
    assert_eq!(with_status(&world, "running").await, 1);
}

#[tokio::test]
async fn a_retry_reaches_the_pods_as_a_stamp_that_only_a_retry_changes() {
    let world = world().await;
    let stamp = || async {
        // A new session each time, as after the controller restarts.
        let found = conductor(&world)
            .await
            .desired_environments("accra-1", &[0; 32])
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        found[0].restart.clone()
    };
    assert_eq!(stamp().await, "");

    world
        .run("UPDATE environments SET restart_requested_at = '2026-11-29 18:00:00.123456+00'")
        .await;
    let first = stamp().await;
    assert_eq!(first, "1795975200123456");

    world
        .run("ALTER ROLE ryokai_conductor SET timezone = 'Asia/Tokyo'")
        .await;
    world
        .run("UPDATE environments SET status = 'running', updated_at = now()")
        .await;
    assert_eq!(stamp().await, first);

    world
        .run("UPDATE environments SET restart_requested_at = now()")
        .await;
    assert_ne!(stamp().await, first);
}

async fn kept_awake(world: &World) -> bool {
    let found = conductor(world)
        .await
        .desired_environments("accra-1", &[0; 32])
        .await
        .unwrap();
    assert_eq!(found.len(), 1);
    found[0].keep_awake
}

/// A deployment of `CHOSEN`, started `ago`.
async fn deployed(world: &World, status: &str, ago: &str) {
    let reason = if status == "failed" {
        "'It did not start'"
    } else {
        "NULL"
    };
    world
        .run(&format!(
            "INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, revision_id, failure_reason, started_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'rollback', '{status}', 'main', '{CHOSEN}', {reason}, now() - interval '{ago}')"
        ))
        .await;
}

/// A pod of `revision`. `ready` and `stopped` are how long ago each was, or never.
async fn pod(
    world: &World,
    revision: &str,
    (process, phase): (&str, &str),
    ready: Option<&str>,
    stopped: Option<&str>,
) {
    let ago = |when: Option<&str>| {
        when.map_or_else(
            || "NULL".to_owned(),
            |when| format!("now() - interval '{when}'"),
        )
    };
    world
        .run(&format!(
            "INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, started_at, last_seen_at, ready_at, stopped_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', '{revision}', gen_random_uuid()::text, 'ns', 'pod', '{process}', '{phase}', now() - interval '1 day', now(), {}, {})",
            ago(ready),
            ago(stopped)
        ))
        .await;
}

#[tokio::test]
async fn a_release_is_kept_awake_until_it_is_decided() {
    let world = world().await;
    assert!(!kept_awake(&world).await);

    // With no pods at all, as when it was asleep.
    deployed(&world, "releasing", "1 minute").await;
    assert!(kept_awake(&world).await);

    for decided in ["live", "cancelled"] {
        world
            .run(&format!("UPDATE deployments SET status = '{decided}'"))
            .await;
        assert!(!kept_awake(&world).await, "{decided}");
    }
}

#[tokio::test]
async fn the_last_working_version_is_kept_awake_after_a_failed_release() {
    let world = world().await;
    deployed(&world, "failed", "1 hour").await;
    pod(&world, CHOSEN, ("web", "unhealthy"), None, None).await;
    // Nothing that works, so nothing to keep.
    assert!(!kept_awake(&world).await);

    pod(&world, BEFORE, ("web", "ready"), Some("1 day"), None).await;
    assert!(kept_awake(&world).await);

    // It restarts, and is then lost and not yet replaced.
    world
        .run("UPDATE replicas SET phase = 'unhealthy' WHERE phase = 'ready'")
        .await;
    assert!(kept_awake(&world).await);
    world
        .run("UPDATE replicas SET phase = 'stopped', stopped_at = now() - interval '5 minutes' WHERE ready_at IS NOT NULL")
        .await;
    assert!(kept_awake(&world).await);

    // Not replaced at all. There is nothing left to keep, so nothing to pay for.
    world
        .run("UPDATE replicas SET stopped_at = now() - interval '11 minutes' WHERE ready_at IS NOT NULL")
        .await;
    assert!(!kept_awake(&world).await);
}

#[tokio::test]
async fn an_environment_whose_version_has_served_may_sleep() {
    // Serving now, or asleep having served, with the earlier version's pod only just
    // gone. Keeping that awake would wake it for nobody.
    for (phase, stopped) in [("ready", None), ("stopped", Some("1 minute"))] {
        let world = world().await;
        deployed(&world, "live", "1 hour").await;
        pod(
            &world,
            BEFORE,
            ("web", "stopped"),
            Some("1 day"),
            Some("2 minutes"),
        )
        .await;
        pod(&world, CHOSEN, ("web", phase), Some("30 minutes"), stopped).await;
        assert!(!kept_awake(&world).await, "{phase}");
    }
}

#[tokio::test]
async fn having_served_before_it_was_chosen_again_does_not_count() {
    let world = world().await;
    pod(
        &world,
        CHOSEN,
        ("web", "stopped"),
        Some("2 days"),
        Some("1 day"),
    )
    .await;
    pod(&world, BEFORE, ("web", "ready"), Some("1 day"), None).await;
    deployed(&world, "failed", "1 hour").await;
    assert!(kept_awake(&world).await);
}

#[tokio::test]
async fn only_web_pods_that_worked_are_worth_keeping_awake() {
    let world = world().await;
    deployed(&world, "failed", "1 hour").await;
    pod(&world, BEFORE, ("worker", "ready"), Some("1 day"), None).await;
    pod(&world, BEFORE, ("web", "unhealthy"), None, None).await;
    assert!(!kept_awake(&world).await);

    // And a worker of the chosen version does not mean its site is up.
    pod(&world, BEFORE, ("web", "ready"), Some("1 day"), None).await;
    pod(&world, CHOSEN, ("worker", "ready"), Some("1 minute"), None).await;
    assert!(kept_awake(&world).await);
}

/// The warden, and what it read about the one environment while it was running.
async fn warden(world: &World) -> (ryokai_warden::store::Store, ryokai_warden::store::Watched) {
    world
        .run("INSERT INTO process_specs (workspace_id, runtime_profile_id, process_type, command, size, replica_floor, replica_ceiling) SELECT workspace_id, id, 'web', '', 'nano', 0, 1 FROM runtime_profiles")
        .await;
    let store = ryokai_warden::store::Store::connect(&world.url("warden"))
        .await
        .unwrap();
    let mut watched = store.watched("accra-1").await.unwrap();
    assert_eq!(watched.len(), 1);
    (store, watched.remove(0))
}

#[tokio::test]
async fn going_to_sleep_does_not_undo_a_suspension() {
    let world = world().await;
    let (mut store, watched) = warden(&world).await;

    // Suspended after the warden read it, and before it wrote.
    for kept in ["suspended", "archived"] {
        world
            .run(&format!("UPDATE environments SET status = '{kept}'"))
            .await;
        store.record_sleep(&watched).await.unwrap();
        assert_eq!(with_status(&world, kept).await, 1, "{kept}");
    }

    world
        .run("UPDATE environments SET status = 'running'")
        .await;
    store.record_sleep(&watched).await.unwrap();
    assert_eq!(with_status(&world, "sleeping").await, 1);
}

#[tokio::test]
async fn a_wake_that_is_given_up_on_is_not_called_running() {
    for (ready, status) in [(0, "deploying"), (1, "running")] {
        let world = world().await;
        let (mut store, mut watched) = warden(&world).await;
        store.record_sleep(&watched).await.unwrap();
        watched = store.watched("accra-1").await.unwrap().remove(0);
        watched.ready_replicas = ready;

        let window = watched.open_window.unwrap();
        store
            .record_wake(&watched, window, "request")
            .await
            .unwrap();
        assert_eq!(with_status(&world, status).await, 1, "{ready} ready");
    }
}

#[tokio::test]
async fn what_is_checked_is_beside_what_is_running_and_does_not_replace_it() {
    let world = world().await;
    let desired = || async {
        let mut found = conductor(&world)
            .await
            .desired_environments("accra-1", &[0; 32])
            .await
            .unwrap();
        assert_eq!(found.len(), 1);
        found.remove(0)
    };
    assert!(desired().await.check.is_none());

    world
        .run(&format!(
            "WITH asked AS (
                 INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, revision_id, started_at)
                 VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'push', 'releasing', 'main', '{BEFORE}', now())
                 RETURNING id
             )
             UPDATE environments SET checking_deployment_id = asked.id, status = 'running' FROM asked"
        ))
        .await;
    let found = desired().await;
    assert_eq!(found.revision_id, id(CHOSEN));
    let release = found.check.expect("a check").release;
    assert_eq!(release.revision_id, id(BEFORE));
    // The check has a pod of its own, so the site may sleep meanwhile.
    assert!(!found.keep_awake);

    // Not once it is decided, even if the environment has not been told yet.
    for decided in ["cancelled", "live"] {
        world
            .run(&format!("UPDATE deployments SET status = '{decided}'"))
            .await;
        assert!(desired().await.check.is_none(), "{decided}");
    }
}

#[tokio::test]
async fn a_checks_pod_is_recorded_as_one_and_counts_for_nothing_else() {
    let world = world().await;
    let store = conductor(&world).await;
    let checking = Some(uuid::Uuid::from_u128(9));
    let observed = ryokai_conductor::store::Observed {
        checking,
        workspace_id: id(WORKSPACE),
        environment_id: id(ENVIRONMENT),
        revision_id: id(CHOSEN),
        pod_uid: "check".to_owned(),
        namespace: "ns".to_owned(),
        pod_name: "web-check-1".to_owned(),
        process_type: "web".to_owned(),
        phase: "ready".to_owned(),
        node_name: None,
        detail: None,
        created_at: None,
        ready_at: None,
    };
    for _ in 0..2 {
        store.record_replica(&observed).await.unwrap();
    }
    assert_eq!(
        world
            .number("SELECT count(*) AS n FROM replicas WHERE checking_deployment_id = '00000000-0000-0000-0000-000000000009'")
            .await,
        1
    );

    // The chosen version's check is ready, but it has not served, so the one that is
    // still up is kept.
    deployed(&world, "failed", "1 hour").await;
    pod(&world, BEFORE, ("web", "ready"), Some("1 day"), None).await;
    assert!(kept_awake(&world).await);

    let (_, watched) = warden(&world).await;
    assert_eq!((watched.live_replicas, watched.ready_replicas), (0, 0));
}

#[tokio::test]
async fn a_check_runs_the_release_and_then_what_is_live_on_its_own_data() {
    let world = world().await;
    let store = conductor(&world).await;
    let deployment = id(support::DEPLOYMENT);
    for sql in [
        format!(
            "INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, revision_id, started_at)
             VALUES ('{deployment}', '{WORKSPACE}', '{ENVIRONMENT}', 'push', 'releasing', 'main', '{BEFORE}', now())"
        ),
        format!("UPDATE environments SET checking_deployment_id = '{deployment}'"),
        format!(
            "INSERT INTO datastores (workspace_id, environment_id, engine, status, name, cluster_name, database_name, role_name, available_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'postgres', 'available', 'main', 'tenant-shared', 'db_1a', 'app_1a', now())"
        ),
    ] {
        world.run(&sql).await;
    }
    let check = || async {
        let environments = store
            .desired_environments("accra-1", &[0; 32])
            .await
            .unwrap();
        assert_eq!(environments[0].revision_id, id(CHOSEN));
        environments[0].check.clone().unwrap()
    };

    let waiting = check().await;
    assert_eq!(waiting.deployment_id, deployment);
    assert_eq!(waiting.release.revision_id, id(BEFORE));
    assert_eq!(waiting.datastores[0].variable, "MAIN_DATABASE_URL");
    assert_eq!(waiting.datastores[0].database_name, "db_1a");
    assert!(!waiting.data_ready);

    world
        .run(&format!(
            "INSERT INTO release_check_data (deployment_id, workspace_id, environment_id, region, ready_at)
             VALUES ('{deployment}', '{WORKSPACE}', '{ENVIRONMENT}', 'accra-1', now())"
        ))
        .await;
    assert!(check().await.data_ready);

    // On the same data, which the release has changed.
    world
        .run(&format!(
            "UPDATE deployments SET previous_revision_id = '{CHOSEN}'"
        ))
        .await;
    let previous = check().await;
    assert_eq!(previous.release.revision_id, id(CHOSEN));
    assert_eq!(previous.deployment_id, deployment);
    assert!(previous.data_ready);

    // Data that has been deleted is not there to use.
    world
        .run("UPDATE release_check_data SET removed_at = now()")
        .await;
    assert!(!check().await.data_ready);
}
