//! The release step beside a customer's rollback, which it must never undo.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::time::Duration;

use chrono::Duration as Span;
use ryokai_releaser::{confirm_or_roll_back, metrics::Metrics, promote_ready, store::Store};
use sea_orm_migration::sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use support::{DEPLOYMENT, ENVIRONMENT, PROJECT, WORKSPACE, World, id};

const REGION: &str = "accra-1";
const PROFILE: &str = "00000000-0000-0000-0000-000000000500";
const ARTIFACT: &str = "00000000-0000-0000-0000-000000000600";

/// Revision `n`'s id. Three exist, a day old, and the third is serving.
fn revision(n: u32) -> String {
    format!("00000000-0000-0000-0000-00000000070{n}")
}

/// What the web tier writes for a rollback, after locking the environment.
const CANCEL: &str = "UPDATE deployments SET status = 'cancelled', finished_at = now()
    WHERE status IN ('queued', 'detecting', 'building', 'publishing')
       OR (status = 'releasing' AND revision_id IS NULL)";

async fn world() -> (World, Store) {
    let world = World::new().await;
    let digest = format!("sha256:{}", "c".repeat(64));
    for statement in [
        format!(
            "INSERT INTO runtime_profiles (id, workspace_id, health_check_path) VALUES ('{PROFILE}', '{WORKSPACE}', '/')"
        ),
        format!(
            "INSERT INTO artifacts (id, workspace_id, project_id, image_ref, image_digest)
             VALUES ('{ARTIFACT}', '{WORKSPACE}', '{PROJECT}', 'registry:5000/mine/web@{digest}', '{digest}')"
        ),
        format!(
            "INSERT INTO revisions (id, workspace_id, environment_id, artifact_id, runtime_profile_id, version, created_at)
             SELECT r.id::uuid, '{WORKSPACE}', '{ENVIRONMENT}', '{ARTIFACT}', '{PROFILE}', r.version, now() - interval '1 day'
             FROM (VALUES ('{}', 1), ('{}', 2), ('{}', 3)) AS r(id, version)",
            revision(1),
            revision(2),
            revision(3)
        ),
    ] {
        world.run(&statement).await;
    }
    point(&world, 3, "running").await;
    let store = Store::connect(&world.url("releaser")).await.unwrap();
    (world, store)
}

async fn point(world: &World, n: u32, status: &str) {
    world
        .run(&format!(
            "UPDATE environments SET active_revision_id = '{}', status = '{status}'",
            revision(n)
        ))
        .await;
}

async fn active(world: &World) -> i64 {
    world
        .number(
            "SELECT r.version::bigint AS n FROM environments e JOIN revisions r ON r.id = e.active_revision_id",
        )
        .await
}

async fn deployments(world: &World, condition: &str) -> i64 {
    world
        .number(&format!(
            "SELECT count(*) AS n FROM deployments WHERE {condition}"
        ))
        .await
}

/// An earlier deployment that put revision `n` in place `ago`.
async fn history(world: &World, n: u32, trigger: &str, status: &str, ago: &str) {
    let reason = if status == "failed" {
        "'It did not start'"
    } else {
        "NULL"
    };
    world
        .run(&format!(
            "INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, revision_id, failure_reason, started_at, finished_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', '{trigger}', '{status}', 'main', '{}', {reason}, now() - interval '{ago}', now() - interval '{ago}')",
            revision(n)
        ))
        .await;
}

async fn check(store: &mut Store) {
    confirm_or_roll_back(store, REGION, Span::minutes(5), &Metrics::default())
        .await
        .unwrap();
}

/// A deployment whose image is built and which has not been released.
async fn ready(world: &World) {
    world
        .run(&format!(
            "INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, artifact_id, runtime_profile_id, started_at)
             VALUES ('{DEPLOYMENT}', '{WORKSPACE}', '{ENVIRONMENT}', 'push', 'releasing', 'main', '{ARTIFACT}', '{PROFILE}', now())"
        ))
        .await;
}

/// A deployment released as revision `n`, started `ago`, and not serving yet.
async fn released(world: &World, n: u32, trigger: &str, ago: &str) {
    world
        .run(&format!(
            "INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, artifact_id, runtime_profile_id, revision_id, started_at)
             VALUES ('{DEPLOYMENT}', '{WORKSPACE}', '{ENVIRONMENT}', '{trigger}', 'releasing', 'main', '{ARTIFACT}', '{PROFILE}', '{}', now() - interval '{ago}')",
            revision(n)
        ))
        .await;
    point(world, n, "deploying").await;
}

#[tokio::test]
async fn a_finished_build_is_released() {
    let (world, mut store) = world().await;
    ready(&world).await;

    for _ in 0..2 {
        promote_ready(&mut store, REGION, &Metrics::default())
            .await
            .unwrap();
        assert_eq!(active(&world).await, 4);
    }
}

#[tokio::test]
async fn a_build_cancelled_after_it_was_listed_is_not_released() {
    let (world, mut store) = world().await;
    ready(&world).await;
    let listed = store.promotable(REGION).await.unwrap();

    world.run(CANCEL).await;
    point(&world, 1, "deploying").await;

    let _ = store.promote(&listed[0]).await.unwrap();
    assert_eq!(active(&world).await, 1);
    assert_eq!(
        deployments(&world, "status = 'cancelled' AND revision_id IS NULL").await,
        1
    );
}

#[tokio::test]
async fn a_rollback_not_yet_committed_is_not_undone_by_a_release() {
    let (world, mut store) = world().await;
    ready(&world).await;
    let listed = store.promotable(REGION).await.unwrap();

    let rollback = world.owner.begin().await.unwrap();
    for statement in [
        "SELECT id FROM environments FOR UPDATE".to_owned(),
        CANCEL.to_owned(),
        format!(
            "UPDATE environments SET active_revision_id = '{}', status = 'deploying'",
            revision(1)
        ),
    ] {
        rollback
            .execute_raw(Statement::from_string(DbBackend::Postgres, statement))
            .await
            .unwrap();
    }

    let (result, ()) = tokio::join!(store.promote(&listed[0]), async {
        let mut waiting = 0;
        for _ in 0..100 {
            waiting = world
                .number("SELECT count(*) AS n FROM pg_stat_activity WHERE usename = 'ryokai_releaser' AND wait_event_type = 'Lock'")
                .await;
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        assert_eq!(waiting, 1);
        rollback.commit().await.unwrap();
    });

    let _ = result.unwrap();
    assert_eq!(active(&world).await, 1);
}

#[tokio::test]
async fn a_rollback_to_an_old_revision_is_given_time_to_start() {
    let (world, mut store) = world().await;
    released(&world, 2, "rollback", "10 seconds").await;

    confirm_or_roll_back(&mut store, REGION, Span::minutes(5), &Metrics::default())
        .await
        .unwrap();
    assert_eq!(active(&world).await, 2);
    assert_eq!(deployments(&world, "status = 'releasing'").await, 1);
}

#[tokio::test]
async fn a_release_that_never_serves_is_still_taken_back() {
    let (world, mut store) = world().await;
    history(&world, 2, "push", "live", "3 hours").await;
    released(&world, 3, "push", "1 hour").await;

    confirm_or_roll_back(&mut store, REGION, Span::minutes(5), &Metrics::default())
        .await
        .unwrap();
    assert_eq!(active(&world).await, 2);
    assert_eq!(
        deployments(
            &world,
            "status = 'failed' AND failure_reason LIKE '%Rolled back%'"
        )
        .await,
        1
    );
}

#[tokio::test]
async fn a_failed_release_does_not_move_an_environment_someone_else_moved() {
    let (world, mut store) = world().await;
    released(&world, 3, "push", "1 hour").await;
    let listed = store.awaiting(REGION).await.unwrap();

    // The customer rolls back to revision 1 before the failure is written.
    point(&world, 1, "deploying").await;

    let previous = Some(id(&revision(2)));
    let _ = store
        .roll_back(&listed[0], previous, "It did not start")
        .await
        .unwrap();
    assert_eq!(active(&world).await, 1);
}

#[tokio::test]
async fn a_replaced_release_is_closed_without_touching_the_environment() {
    let (world, mut store) = world().await;
    released(&world, 3, "push", "10 seconds").await;
    point(&world, 1, "running").await;

    confirm_or_roll_back(&mut store, REGION, Span::minutes(5), &Metrics::default())
        .await
        .unwrap();
    assert_eq!(active(&world).await, 1);
    assert_eq!(
        deployments(
            &world,
            "status = 'failed' AND failure_reason LIKE 'Superseded%'"
        )
        .await,
        1
    );
    assert_eq!(
        world
            .number("SELECT count(*) AS n FROM environments WHERE status = 'running'")
            .await,
        1
    );
}

#[tokio::test]
async fn a_rollback_that_does_not_start_stays_where_the_customer_put_it() {
    // The middle revision, which has an older one to fall to, and the first, which
    // has none and used to be stopped.
    for chosen in [2, 1] {
        let (world, mut store) = world().await;
        history(&world, 3, "push", "live", "3 hours").await;
        released(&world, chosen, "rollback", "1 hour").await;

        for _ in 0..2 {
            check(&mut store).await;
            assert_eq!(active(&world).await, i64::from(chosen));
            assert_eq!(
                world
                    .number("SELECT count(*) AS n FROM environments WHERE status = 'deploying'")
                    .await,
                1
            );
            assert_eq!(
                deployments(
                    &world,
                    "status = 'failed' AND failure_reason LIKE '%still set to revision%'"
                )
                .await,
                1
            );
        }
    }
}

#[tokio::test]
async fn a_failed_deploy_does_not_return_to_a_revision_the_customer_left() {
    // Whether or not the revision they went back to had started by then.
    for status in ["live", "failed"] {
        let (world, mut store) = world().await;
        history(&world, 1, "push", "live", "5 hours").await;
        history(&world, 2, "push", "live", "4 hours").await;
        history(&world, 1, "rollback", status, "2 hours").await;
        released(&world, 3, "push", "1 hour").await;

        check(&mut store).await;
        assert_eq!(active(&world).await, 1, "{status}");
    }
}

#[tokio::test]
async fn a_failed_deploy_does_not_return_to_one_that_never_served() {
    let (world, mut store) = world().await;
    history(&world, 1, "push", "live", "5 hours").await;
    history(&world, 2, "push", "failed", "4 hours").await;
    released(&world, 3, "push", "1 hour").await;

    check(&mut store).await;
    assert_eq!(active(&world).await, 1);
}

#[tokio::test]
async fn a_first_deploy_that_never_serves_is_stopped() {
    let (world, mut store) = world().await;
    released(&world, 1, "push", "1 hour").await;

    check(&mut store).await;
    assert_eq!(
        world
            .number("SELECT count(*) AS n FROM environments WHERE active_revision_id IS NULL AND status = 'failed'")
            .await,
        1
    );
}

#[tokio::test]
async fn a_failed_rollback_says_what_is_still_serving() {
    for (phase, says) in [("ready", 1), ("unhealthy", 0)] {
        let (world, mut store) = world().await;
        released(&world, 1, "rollback", "1 hour").await;
        world
            .run(&format!(
                "INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, started_at, last_seen_at)
                 VALUES ('{WORKSPACE}', '{ENVIRONMENT}', '{}', 'pod-3', 'ns', 'pod', 'web', '{phase}', now(), now())",
                revision(3)
            ))
            .await;

        check(&mut store).await;
        assert_eq!(
            deployments(
                &world,
                "status = 'failed' AND failure_reason LIKE '%Revision 3 is still serving.%'"
            )
            .await,
            says,
            "{phase}"
        );
    }
}

#[tokio::test]
async fn a_release_does_not_lift_a_suspension() {
    let (world, mut store) = world().await;
    let suspended =
        || world.number("SELECT count(*) AS n FROM environments WHERE status = 'suspended'");
    ready(&world).await;
    history(&world, 2, "push", "live", "3 hours").await;
    world
        .run("UPDATE environments SET status = 'suspended'")
        .await;

    promote_ready(&mut store, REGION, &Metrics::default())
        .await
        .unwrap();
    assert_eq!(active(&world).await, 4);
    assert_eq!(suspended().await, 1);

    // Nor does taking it back. Already out of time, by more than this machine's clock
    // and the database's can differ.
    confirm_or_roll_back(&mut store, REGION, Span::minutes(-5), &Metrics::default())
        .await
        .unwrap();
    assert_eq!(active(&world).await, 2);
    assert_eq!(suspended().await, 1);
}

#[tokio::test]
async fn a_failed_rollback_says_when_its_variables_are_old() {
    for (newer, says) in [(true, 1), (false, 0)] {
        let (world, mut store) = world().await;
        released(&world, 1, "rollback", "1 hour").await;
        if newer {
            world
                .run(&format!(
                    "INSERT INTO secret_bundles (workspace_id, environment_id, version, encrypted_values, key_count)
                     VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 1, decode(repeat('00', 28), 'hex'), 1)"
                ))
                .await;
        }
        // With everything else it can say, so that the advice is not what gets cut.
        for (n, phase, detail) in [(3, "ready", "NULL"), (1, "unhealthy", "repeat('x', 900)")] {
            world
                .run(&format!(
                    "INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, detail, started_at, last_seen_at)
                     VALUES ('{WORKSPACE}', '{ENVIRONMENT}', '{}', 'pod-{n}', 'ns', 'pod', 'web', '{phase}', {detail}, now(), now())",
                    revision(n)
                ))
                .await;
        }

        check(&mut store).await;
        assert_eq!(
            deployments(
                &world,
                "failure_reason LIKE '%try again with the current ones%'"
            )
            .await,
            says,
            "newer variables: {newer}"
        );
        assert_eq!(
            deployments(
                &world,
                "failure_reason LIKE '%Revision 3 is still serving.%roll back to another revision. Cause: x%'"
            )
            .await,
            1
        );
    }
}
