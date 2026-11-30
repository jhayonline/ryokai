//! Who is building what, and what happens to pushes meanwhile.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::time::Duration;

use ryokai_forge::store::{LogPosition, MAX_TAKEOVERS, OpenBuild, Store, Work};
use sea_orm_migration::sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use support::{DEPLOYMENT, ENVIRONMENT, PROJECT, WORKSPACE, World, id};
use uuid::Uuid;

const REGION: &str = "accra-1";

async fn forge(world: &World) -> Store {
    Store::connect(&world.url("forge")).await.unwrap()
}

async fn connect_repository(world: &World) {
    world
        .run(&format!(
            "INSERT INTO git_sources (project_id, workspace_id, provider, installation_id, repository_id, repository_full_name, default_branch)
             VALUES ('{PROJECT}', '{WORKSPACE}', 'github', '100', '7', 'ama/web', 'main')"
        ))
        .await;
}

async fn queue(world: &World) {
    world
        .run(&format!(
            "INSERT INTO deployments (id, workspace_id, environment_id, trigger, source_branch)
             VALUES ('{DEPLOYMENT}', '{WORKSPACE}', '{ENVIRONMENT}', 'push', 'main')"
        ))
        .await;
}

/// Delivers a push, has `store` process it, and returns how many it queued.
async fn push(world: &World, store: &Store, branch: &str) -> usize {
    world
        .run(&format!(
            "INSERT INTO git_events (provider, event_name, delivery_id, installation_id, repository_id, full_name, branch, commit_sha, commit_message)
             VALUES ('github', 'push', '{}', '100', '7', 'ama/web', '{branch}', '{}', 'A change')",
            Uuid::new_v4(),
            "a".repeat(40)
        ))
        .await;
    store.process_git_events().await.unwrap()
}

async fn count(world: &World, table: &str, condition: &str) -> i64 {
    world
        .number(&format!(
            "SELECT count(*) AS n FROM {table} WHERE {condition}"
        ))
        .await
}

#[tokio::test]
async fn a_push_after_a_crash_is_built() {
    let world = World::new().await;
    connect_repository(&world).await;
    queue(&world).await;
    let crashed = forge(&world).await;
    let survivor = forge(&world).await;

    let work = crashed.claim(REGION).await.unwrap().unwrap();
    assert_eq!(work.deployment_id, id(DEPLOYMENT));

    // Still being built, so nobody else may take it, however often they look.
    for _ in 0..2 {
        assert!(survivor.take_abandoned(REGION).await.unwrap().is_empty());
    }

    drop(crashed);

    // Postgres notices the connection has gone a moment later.
    let mut abandoned = Vec::new();
    for _ in 0..50 {
        abandoned = survivor.take_abandoned(REGION).await.unwrap();
        if !abandoned.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(abandoned, vec![id(DEPLOYMENT)]);
    assert!(survivor.fail_abandoned(id(DEPLOYMENT)).await.unwrap());
    assert!(survivor.take_abandoned(REGION).await.unwrap().is_empty());
    assert_eq!(
        count(
            &world,
            "deployments",
            "status = 'failed' AND failure_reason LIKE '%interrupted%' AND finished_at IS NOT NULL"
        )
        .await,
        1
    );

    assert_eq!(push(&world, &survivor, "main").await, 1);
    let next = survivor.claim(REGION).await.unwrap().unwrap();
    assert_ne!(next.deployment_id, id(DEPLOYMENT));
}

#[tokio::test]
async fn builds_stuck_before_there_were_locks_are_recovered() {
    let world = World::new().await;
    let store = forge(&world).await;
    for status in ["detecting", "building", "publishing"] {
        world
            .run(&format!(
                "INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, started_at)
                 VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'push', '{status}', 'main', now())"
            ))
            .await;
    }

    assert!(store.take_abandoned("lagos-1").await.unwrap().is_empty());
    assert_eq!(store.take_abandoned(REGION).await.unwrap().len(), 3);
}

#[tokio::test]
async fn a_claim_that_fails_halfway_is_recovered_by_the_same_builder() {
    let world = World::new().await;
    queue(&world).await;
    let store = forge(&world).await;

    // The repository was disconnected: the claim is made, then loading it fails.
    assert!(store.claim(REGION).await.is_err());
    assert_eq!(
        count(&world, "deployments", "status = 'detecting'").await,
        1
    );

    assert_eq!(
        store.take_abandoned(REGION).await.unwrap(),
        vec![id(DEPLOYMENT)]
    );
}

#[tokio::test]
async fn a_build_that_moved_on_is_not_failed() {
    let world = World::new().await;
    queue(&world).await;
    let store = forge(&world).await;

    for status in ["releasing", "live", "cancelled"] {
        world
            .run(&format!("UPDATE deployments SET status = '{status}'"))
            .await;
        assert!(store.take_abandoned(REGION).await.unwrap().is_empty());
        assert!(!store.fail_abandoned(id(DEPLOYMENT)).await.unwrap());
    }
}

#[tokio::test]
async fn pushes_during_a_build_become_one_build_after_it() {
    let world = World::new().await;
    connect_repository(&world).await;
    queue(&world).await;
    let building = forge(&world).await;
    let other = forge(&world).await;
    building.claim(REGION).await.unwrap().unwrap();

    assert_eq!(push(&world, &other, "main").await, 1);
    assert_eq!(push(&world, &other, "main").await, 0);
    assert_eq!(push(&world, &other, "unrelated").await, 0);
    for outcome in ["queued", "already_queued", "no_environment"] {
        assert_eq!(
            count(&world, "git_events", &format!("outcome = '{outcome}'")).await,
            1,
            "{outcome}"
        );
    }

    // Not beside the first, which could then finish last and replace it.
    assert!(other.claim(REGION).await.unwrap().is_none());
    building
        .set_status(id(DEPLOYMENT), "releasing")
        .await
        .unwrap();
    assert!(other.claim(REGION).await.unwrap().is_some());
}

#[tokio::test]
async fn a_pull_request_updated_during_its_build_is_built_again() {
    let world = World::new().await;
    connect_repository(&world).await;
    let building = forge(&world).await;
    let other = forge(&world).await;

    for (turn, (outcome, total)) in [("queued", 1), ("queued", 2), ("already_queued", 2)]
        .into_iter()
        .enumerate()
    {
        world
            .run(&format!(
                "INSERT INTO git_events (provider, event_name, delivery_id, installation_id, repository_id, full_name, branch, commit_sha, commit_message, pull_request_number, action, from_fork)
                 VALUES ('github', 'pull_request', 'turn-{turn}', '100', '7', 'ama/web', 'feature', '{}', 'A change', 7, 'synchronize', false)",
                "b".repeat(40)
            ))
            .await;
        other.process_git_events().await.unwrap();

        assert_eq!(
            count(
                &world,
                "git_events",
                &format!("delivery_id = 'turn-{turn}' AND outcome = '{outcome}'")
            )
            .await,
            1
        );
        assert_eq!(count(&world, "deployments", "true").await, total);

        if turn == 0 {
            building.claim(REGION).await.unwrap().unwrap();
        }
    }
}

/// What the web tier does to a build that a new deploy or a rollback replaces.
const CANCEL: &str = "UPDATE deployments
    SET status = 'cancelled', failure_reason = NULL, finished_at = coalesce(finished_at, now())
    WHERE status IN ('queued', 'detecting', 'building', 'publishing')";

async fn claimed(world: &World, store: &Store) -> Work {
    connect_repository(world).await;
    queue(world).await;
    store.claim(REGION).await.unwrap().unwrap()
}

async fn detected(store: &Store) -> bool {
    store
        .record_detection(
            id(DEPLOYMENT),
            "static",
            "buildpack",
            &"a".repeat(40),
            "A change",
            "build-job",
        )
        .await
        .unwrap()
}

async fn built(store: &Store, work: &Work) -> Option<Uuid> {
    let digest = format!("sha256:{}", "c".repeat(64));
    store
        .record_artifact(
            work,
            &format!("registry:5000/mine/web@{digest}"),
            &digest,
            &"a".repeat(40),
        )
        .await
        .unwrap()
}

#[tokio::test]
async fn a_build_nobody_cancels_reaches_release() {
    let world = World::new().await;
    let store = forge(&world).await;
    let work = claimed(&world, &store).await;

    assert!(detected(&store).await);
    assert!(
        store
            .set_status(id(DEPLOYMENT), "publishing")
            .await
            .unwrap()
    );
    let artifact = built(&store, &work).await.unwrap();
    assert_eq!(
        count(
            &world,
            "deployments",
            &format!("status = 'releasing' AND artifact_id = '{artifact}'")
        )
        .await,
        1
    );
}

#[tokio::test]
async fn a_cancelled_build_stays_cancelled_whatever_it_was_doing() {
    let world = World::new().await;
    let store = forge(&world).await;
    let work = claimed(&world, &store).await;

    for stage in ["detecting", "building", "publishing"] {
        world
            .run(&format!("UPDATE deployments SET status = '{stage}'"))
            .await;
        assert!(store.is_unfinished(id(DEPLOYMENT)).await.unwrap());
        world.run(CANCEL).await;

        assert!(!store.is_unfinished(id(DEPLOYMENT)).await.unwrap());
        assert!(!detected(&store).await);
        assert!(
            !store
                .set_status(id(DEPLOYMENT), "publishing")
                .await
                .unwrap()
        );
        assert!(!store.fail(id(DEPLOYMENT), "It broke").await.unwrap());
        assert_eq!(built(&store, &work).await, None);
        assert_eq!(
            count(
                &world,
                "deployments",
                "status = 'cancelled' AND artifact_id IS NULL AND failure_reason IS NULL"
            )
            .await,
            1,
            "{stage}"
        );
    }
}

#[tokio::test]
async fn a_cancellation_not_yet_committed_still_prevents_the_release() {
    let world = World::new().await;
    let store = forge(&world).await;
    let work = claimed(&world, &store).await;
    store
        .set_status(id(DEPLOYMENT), "publishing")
        .await
        .unwrap();

    let cancelling = world.owner.begin().await.unwrap();
    cancelling
        .execute_raw(Statement::from_string(
            DbBackend::Postgres,
            CANCEL.to_owned(),
        ))
        .await
        .unwrap();

    // A check made now would still say the build is wanted.
    assert!(store.is_unfinished(id(DEPLOYMENT)).await.unwrap());

    let (released, ()) = tokio::join!(built(&store, &work), async {
        // Until the release is waiting for the cancellation's row lock.
        let mut waiting = 0;
        for _ in 0..100 {
            waiting = count(
                &world,
                "pg_stat_activity",
                "usename = 'ryokai_forge' AND wait_event_type = 'Lock'",
            )
            .await;
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(waiting, 1);
        cancelling.commit().await.unwrap();
    });

    assert_eq!(released, None);
    assert_eq!(
        count(&world, "deployments", "status = 'cancelled'").await,
        1
    );
}

#[tokio::test]
async fn a_builder_notices_a_cancellation_while_it_follows_the_build() {
    let world = World::new().await;
    let store = forge(&world).await;
    claimed(&world, &store).await;
    let interval = Duration::from_millis(50);

    // Not while the build is wanted, including as it moves on.
    detected(&store).await;
    assert!(
        tokio::time::timeout(
            Duration::from_millis(500),
            store.until_cancelled(id(DEPLOYMENT), interval)
        )
        .await
        .is_err()
    );

    let noticed = tokio::time::timeout(
        Duration::from_secs(10),
        store.until_cancelled(id(DEPLOYMENT), interval),
    );
    let (noticed, ()) = tokio::join!(noticed, world.run(CANCEL));
    assert!(noticed.is_ok());
}

#[tokio::test]
async fn a_cancelled_build_left_running_by_a_crash_is_found() {
    let world = World::new().await;
    let store = forge(&world).await;
    claimed(&world, &store).await;
    store.mark_build_started(id(DEPLOYMENT)).await.unwrap();
    world.run(CANCEL).await;

    // Not as an abandoned build, which would be failed, but as one to stop.
    assert!(store.take_abandoned(REGION).await.unwrap().is_empty());
    assert_eq!(
        store.open_build_windows(REGION).await.unwrap(),
        vec![OpenBuild {
            deployment_id: id(DEPLOYMENT),
            cancelled: true
        }]
    );

    store
        .close_build_window(id(DEPLOYMENT), None)
        .await
        .unwrap();
    assert!(store.open_build_windows(REGION).await.unwrap().is_empty());
}

/// Stops a builder, and has `next` take what it was building.
async fn stop(stopped: Store, next: &Store) {
    drop(stopped);
    for _ in 0..50 {
        if next.take_abandoned(REGION).await.unwrap() == vec![id(DEPLOYMENT)] {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    panic!("the stopped builder's deployment was never given up");
}

#[tokio::test]
async fn a_build_that_had_not_started_is_queued_again_after_a_restart() {
    let world = World::new().await;
    let stopped = forge(&world).await;
    let next = forge(&world).await;
    claimed(&world, &stopped).await;
    stop(stopped, &next).await;

    assert!(next.requeue(id(DEPLOYMENT)).await.unwrap());
    assert_eq!(
        next.claim(REGION).await.unwrap().unwrap().deployment_id,
        id(DEPLOYMENT)
    );
}

#[tokio::test]
async fn a_running_build_is_finished_by_the_next_builder() {
    let world = World::new().await;
    let stopped = forge(&world).await;
    let next = forge(&world).await;
    claimed(&world, &stopped).await;
    detected(&stopped).await;
    stopped.mark_build_started(id(DEPLOYMENT)).await.unwrap();
    stop(stopped, &next).await;

    let build = next.abandoned(id(DEPLOYMENT)).await.unwrap().unwrap();
    assert_eq!(build.status, "building");
    assert_eq!(build.commit, "a".repeat(40));
    assert!(build.build_started);
    assert_eq!(build.work.workspace_slug, "mine");
    assert_eq!(build.work.project_slug, "web");

    // It has run, so it must not be run again at the customer's cost.
    assert!(!next.requeue(id(DEPLOYMENT)).await.unwrap());
    assert!(next.take_over(id(DEPLOYMENT)).await.unwrap());

    // Still this builder's, as if it had claimed it.
    let other = forge(&world).await;
    assert!(other.take_abandoned(REGION).await.unwrap().is_empty());

    next.set_status(id(DEPLOYMENT), "publishing").await.unwrap();
    assert!(built(&next, &build.work).await.is_some());
    assert_eq!(
        count(&world, "deployments", "status = 'releasing'").await,
        1
    );
}

#[tokio::test]
async fn a_build_can_be_finished_after_its_repository_is_disconnected() {
    let world = World::new().await;
    let store = forge(&world).await;
    claimed(&world, &store).await;
    detected(&store).await;
    world.run("DELETE FROM git_sources").await;

    let build = store.abandoned(id(DEPLOYMENT)).await.unwrap().unwrap();
    assert_eq!(build.work.project_slug, "web");
    assert_eq!(build.work.repository_full_name, "");
}

#[tokio::test]
async fn a_build_is_not_taken_over_without_end() {
    let world = World::new().await;
    let store = forge(&world).await;
    queue(&world).await;

    // Claiming fails every time, because no repository is connected.
    for _ in 0..MAX_TAKEOVERS {
        assert!(store.claim(REGION).await.is_err());
        assert_eq!(store.take_abandoned(REGION).await.unwrap().len(), 1);
        assert!(store.requeue(id(DEPLOYMENT)).await.unwrap());
    }
    assert!(store.claim(REGION).await.is_err());
    assert_eq!(store.take_abandoned(REGION).await.unwrap().len(), 1);
    assert!(!store.requeue(id(DEPLOYMENT)).await.unwrap());

    // Nor by the other route, and then it can be failed.
    world
        .run("UPDATE deployments SET status = 'building'")
        .await;
    assert!(!store.take_over(id(DEPLOYMENT)).await.unwrap());
    assert!(store.fail_abandoned(id(DEPLOYMENT)).await.unwrap());
}

#[tokio::test]
async fn an_interrupted_build_gives_way_to_one_already_queued() {
    let world = World::new().await;
    let store = forge(&world).await;
    claimed(&world, &store).await;
    assert_eq!(push(&world, &store, "main").await, 1);

    assert!(store.requeue(id(DEPLOYMENT)).await.unwrap());
    assert_eq!(
        count(
            &world,
            "deployments",
            &format!("id = '{DEPLOYMENT}' AND status = 'cancelled' AND finished_at IS NOT NULL")
        )
        .await,
        1
    );
    assert_eq!(count(&world, "deployments", "status = 'queued'").await, 1);
}

#[tokio::test]
async fn a_cancelled_build_is_not_taken_over() {
    let world = World::new().await;
    let store = forge(&world).await;
    claimed(&world, &store).await;
    world.run(CANCEL).await;

    assert!(store.abandoned(id(DEPLOYMENT)).await.unwrap().is_none());
    assert!(!store.requeue(id(DEPLOYMENT)).await.unwrap());
    assert!(!store.take_over(id(DEPLOYMENT)).await.unwrap());
    assert_eq!(
        count(&world, "deployments", "status = 'cancelled'").await,
        1
    );
}

#[tokio::test]
async fn a_builder_gives_up_what_it_cannot_take_over_yet() {
    let world = World::new().await;
    queue(&world).await;
    world
        .run("UPDATE deployments SET status = 'building', started_at = now()")
        .await;
    let busy = forge(&world).await;
    let other = forge(&world).await;

    assert_eq!(busy.take_abandoned(REGION).await.unwrap().len(), 1);
    assert!(other.take_abandoned(REGION).await.unwrap().is_empty());
    busy.release(id(DEPLOYMENT)).await.unwrap();
    assert_eq!(other.take_abandoned(REGION).await.unwrap().len(), 1);
}

#[tokio::test]
async fn the_log_continues_where_the_last_builder_left_it() {
    let world = World::new().await;
    let store = forge(&world).await;
    queue(&world).await;
    assert_eq!(
        store.log_position(id(DEPLOYMENT)).await.unwrap(),
        LogPosition {
            next_sequence: 0,
            output_lines: 0
        }
    );

    for (sequence, stream) in [
        (0, "platform"),
        (1, "stdout"),
        (2, "stdout"),
        (5, "platform"),
    ] {
        store
            .append_log(id(WORKSPACE), id(DEPLOYMENT), sequence, stream, "A line")
            .await
            .unwrap();
    }
    assert_eq!(
        store.log_position(id(DEPLOYMENT)).await.unwrap(),
        LogPosition {
            next_sequence: 6,
            output_lines: 2
        }
    );
}

#[tokio::test]
async fn a_failed_build_says_what_it_was_doing() {
    for doing in ["detecting", "building", "publishing"] {
        for abandoned in [false, true] {
            let world = World::new().await;
            let store = forge(&world).await;
            claimed(&world, &store).await;
            world
                .run(&format!("UPDATE deployments SET status = '{doing}'"))
                .await;
            assert!(if abandoned {
                store.fail_abandoned(id(DEPLOYMENT)).await.unwrap()
            } else {
                store.fail(id(DEPLOYMENT), "It broke").await.unwrap()
            });
            assert_eq!(
                count(
                    &world,
                    "deployments",
                    &format!("status = 'failed' AND failure_kind = '{doing}'")
                )
                .await,
                1,
                "{doing}, abandoned: {abandoned}"
            );
        }
    }
}
