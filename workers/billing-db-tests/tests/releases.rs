//! The release step beside a customer's rollback, which it must never undo.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod support;

use std::time::Duration;

use chrono::Duration as Span;
use ryokai_releaser::{
    confirm_or_roll_back,
    metrics::Metrics,
    promote_ready,
    store::{CheckFailure, Store},
};
use sea_orm_migration::sea_orm::{ConnectionTrait, DbBackend, Statement, TransactionTrait};
use support::{DEPLOYMENT, ENVIRONMENT, PROJECT, WORKSPACE, World};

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
       OR (status = 'releasing' AND switched_at IS NULL)";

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
            "INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, revision_id, failure_reason, started_at, switched_at, finished_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', '{trigger}', '{status}', 'main', '{}', {reason}, now() - interval '{ago}', now() - interval '{ago}', now() - interval '{ago}')",
            revision(n)
        ))
        .await;
}

/// The number of the revision being checked, or zero for none.
async fn checking(world: &World) -> i64 {
    world
        .number(
            "SELECT coalesce(max(r.version), 0)::bigint AS n FROM environments e
             JOIN deployments d ON d.id = e.checking_deployment_id
             JOIN revisions r ON r.id = d.revision_id",
        )
        .await
}

/// A pod of the revision being checked, for deployment `of`, or an ordinary one.
async fn check_pod(world: &World, of: Option<&str>, phase: &str, stopped: bool) {
    let of = of.map_or_else(|| "NULL".to_owned(), str::to_owned);
    let stopped = if stopped { "now()" } else { "NULL" };
    world
        .run(&format!(
            "INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, started_at, last_seen_at, stopped_at, checking_deployment_id)
             SELECT '{WORKSPACE}', '{ENVIRONMENT}', d.revision_id, gen_random_uuid()::text, 'ns', 'pod', 'web', '{phase}', now(), now(), {stopped}, {of}
             FROM environments e JOIN deployments d ON d.id = e.checking_deployment_id"
        ))
        .await;
}

/// Has what is being checked be out of time.
async fn time_out(world: &World) {
    world
        .run("UPDATE revisions SET created_at = now() - interval '1 hour' WHERE id IN (SELECT d.revision_id FROM environments e JOIN deployments d ON d.id = e.checking_deployment_id)")
        .await;
    world
        .run("UPDATE deployments SET started_at = now() - interval '1 hour' WHERE id IN (SELECT checking_deployment_id FROM environments)")
        .await;
}

async fn promote(store: &mut Store) {
    promote_ready(store, REGION, &Metrics::default())
        .await
        .unwrap();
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
            "INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, artifact_id, runtime_profile_id, revision_id, started_at, switched_at)
             VALUES ('{DEPLOYMENT}', '{WORKSPACE}', '{ENVIRONMENT}', '{trigger}', 'releasing', 'main', '{ARTIFACT}', '{PROFILE}', '{}', now() - interval '{ago}', now() - interval '{ago}')",
            revision(n)
        ))
        .await;
    point(world, n, "deploying").await;
}

#[tokio::test]
async fn a_finished_build_is_switched_to_only_once_it_passes() {
    let (world, mut store) = world().await;
    ready(&world).await;

    for _ in 0..2 {
        promote(&mut store).await;
        check(&mut store).await;
        assert_eq!((active(&world).await, checking(&world).await), (3, 4));
    }
    // What is running is not disturbed by it.
    assert_eq!(
        world
            .number("SELECT count(*) AS n FROM environments WHERE status = 'running'")
            .await,
        1
    );

    check_pod(&world, Some("d.id"), "ready", false).await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (4, 0));
    assert_eq!(
        deployments(&world, "status = 'releasing' AND switched_at IS NOT NULL").await,
        1
    );

    world
        .run("UPDATE environments SET status = 'running'")
        .await;
    check(&mut store).await;
    assert_eq!(deployments(&world, "status = 'live'").await, 1);
}

#[tokio::test]
async fn a_first_release_has_nothing_to_protect_so_is_not_checked() {
    let (world, mut store) = world().await;
    world
        .run("UPDATE environments SET active_revision_id = NULL, status = 'created'")
        .await;
    ready(&world).await;

    promote(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (4, 0));
    assert_eq!(deployments(&world, "switched_at IS NOT NULL").await, 1);
}

#[tokio::test]
async fn only_its_own_ready_pod_passes_a_check() {
    let (world, mut store) = world().await;
    ready(&world).await;
    promote(&mut store).await;

    // One of the same revision that is serving, one from another check of it, and its
    // own that is not ready or has gone.
    check_pod(&world, None, "ready", false).await;
    check_pod(&world, Some("gen_random_uuid()"), "ready", false).await;
    check_pod(&world, Some("d.id"), "unhealthy", false).await;
    check_pod(&world, Some("d.id"), "ready", true).await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 4));

    check_pod(&world, Some("d.id"), "ready", false).await;
    check(&mut store).await;
    assert_eq!(active(&world).await, 4);
}

#[tokio::test]
async fn a_release_that_fails_its_check_leaves_everything_as_it_was() {
    let (world, mut store) = world().await;
    history(&world, 3, "push", "live", "3 hours").await;
    // Asleep, so there is no pod that could have been relied on.
    world
        .run("UPDATE environments SET status = 'sleeping'")
        .await;
    ready(&world).await;
    promote(&mut store).await;
    time_out(&world).await;

    for _ in 0..2 {
        check(&mut store).await;
        assert_eq!((active(&world).await, checking(&world).await), (3, 0));
        assert_eq!(
            world
                .number("SELECT count(*) AS n FROM environments WHERE status = 'sleeping'")
                .await,
            1
        );
        assert_eq!(deployments(&world, "status = 'releasing'").await, 0);
        assert_eq!(
            deployments(
                &world,
                "status = 'failed' AND switched_at IS NULL
                 AND failure_reason LIKE '%was not switched to it. It is still set to revision 3.%Cause:%'"
            )
            .await,
            1
        );
    }
}

/// Revision 3 is live with the first variables. The customer has since replaced them
/// with ones that do not work, and deploys.
async fn deploy_with_bad_variables() -> (World, Store) {
    let (world, mut store) = world().await;
    for n in 1..=3 {
        own_image(&world, n).await;
    }
    save_variables(&world, 1, "1 day").await;
    released_with(&world, 3, 1).await;
    history(&world, 3, "push", "live", "3 hours").await;
    save_variables(&world, 2, "1 hour").await;
    ready(&world).await;
    promote(&mut store).await;
    time_out(&world).await;
    (world, store)
}

#[tokio::test]
async fn bad_variables_never_reach_what_is_running() {
    let (world, mut store) = deploy_with_bad_variables().await;

    // The running code is tried with them, so that replaced ones do not stay in use
    // only because the new code was broken. But only tried.
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 5));
    assert_eq!(active_variables(&world).await, 1);
    assert_eq!(
        deployments(
            &world,
            "failure_reason LIKE '%Now checking revision 3''s code with your current variables, as revision 5.%'"
        )
        .await,
        1
    );

    time_out(&world).await;
    for _ in 0..2 {
        check(&mut store).await;
        assert_eq!((active(&world).await, checking(&world).await), (3, 0));
        assert_eq!(active_variables(&world).await, 1);
    }
    assert_eq!(
        deployments(
            &world,
            "trigger = 'rollback' AND status = 'failed'
             AND failure_reason LIKE '%still set to revision 3.%If your current variables are the problem%Cause:%'"
        )
        .await,
        1
    );

    // The next deploy that fails does not try the same thing again.
    world
        .run(&format!(
            "INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, artifact_id, runtime_profile_id, started_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'push', 'releasing', 'main', '{ARTIFACT}', '{PROFILE}', now())"
        ))
        .await;
    promote(&mut store).await;
    time_out(&world).await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 0));
    assert_eq!(deployments(&world, "trigger = 'rollback'").await, 1);
}

#[tokio::test]
async fn replaced_variables_go_out_of_use_even_when_the_new_code_is_broken() {
    let (world, mut store) = deploy_with_bad_variables().await;
    check(&mut store).await;

    // They were fine: it was the code.
    check_pod(&world, Some("d.id"), "ready", false).await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (5, 0));
    assert_eq!(active_variables(&world).await, 2);
}

#[tokio::test]
async fn running_out_of_money_during_a_check_keeps_the_working_version() {
    let (world, mut store) = deploy_with_bad_variables().await;
    // Even if it had just passed.
    check_pod(&world, Some("d.id"), "ready", false).await;
    let listed = store.awaiting(REGION).await.unwrap();
    world
        .run("UPDATE environments SET status = 'suspended'")
        .await;

    assert!(!store.switch(&listed[0]).await.unwrap());
    for _ in 0..2 {
        check(&mut store).await;
        // What starts again after a top-up, with the variables it worked with.
        assert_eq!((active(&world).await, checking(&world).await), (3, 0));
        assert_eq!(active_variables(&world).await, 1);
        assert_eq!(
            world
                .number("SELECT count(*) AS n FROM environments WHERE status = 'suspended'")
                .await,
            1
        );
    }
    assert_eq!(
        deployments(
            &world,
            "status = 'failed' AND failure_reason LIKE '%suspended%'"
        )
        .await,
        1
    );
    assert_eq!(deployments(&world, "status = 'releasing'").await, 0);
}

#[tokio::test]
async fn a_check_replaced_by_a_rollback_neither_switches_nor_ends_the_new_one() {
    let (world, mut store) = world().await;
    ready(&world).await;
    promote(&mut store).await;
    check_pod(&world, Some("d.id"), "ready", false).await;
    let listed = store.awaiting(REGION).await.unwrap();
    assert!(listed[0].passed);

    // The customer rolls back to revision 1 in between.
    world.run(CANCEL).await;
    world
        .run(&format!(
            "WITH asked AS (
                 INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, artifact_id, runtime_profile_id, revision_id, started_at)
                 VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'rollback', 'releasing', 'main', '{ARTIFACT}', '{PROFILE}', '{}', now())
                 RETURNING id
             )
             UPDATE environments SET checking_deployment_id = asked.id FROM asked",
            revision(1)
        ))
        .await;

    assert!(!store.switch(&listed[0]).await.unwrap());
    assert!(
        store
            .fail_check(&listed[0], CheckFailure::DidNotStart, "", "late")
            .await
            .unwrap()
            .is_none()
    );
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 1));
    assert_eq!(deployments(&world, "status = 'cancelled'").await, 1);
}

#[tokio::test]
async fn a_release_gets_its_full_time_again_once_switched_to() {
    let (world, mut store) = world().await;
    history(&world, 3, "push", "live", "3 hours").await;
    ready(&world).await;
    promote(&mut store).await;
    time_out(&world).await;
    check_pod(&world, Some("d.id"), "ready", false).await;

    // Passed at the last moment. The check took an hour; the switch has only begun.
    for _ in 0..2 {
        check(&mut store).await;
        assert_eq!(active(&world).await, 4);
        assert_eq!(deployments(&world, "status = 'releasing'").await, 1);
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

    let taken = store
        .take_back(&listed[0], "It did not start")
        .await
        .unwrap();
    assert!(taken.is_none());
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
    let suspend = || world.run("UPDATE environments SET status = 'suspended'");
    let suspended =
        || world.number("SELECT count(*) AS n FROM environments WHERE status = 'suspended'");
    ready(&world).await;
    suspend().await;
    promote(&mut store).await;
    assert_eq!(suspended().await, 1);
    check(&mut store).await;
    assert_eq!(suspended().await, 1);

    // Nor does a first release, which is switched to at once.
    let (world, mut store) = self::world().await;
    world
        .run("UPDATE environments SET active_revision_id = NULL, status = 'suspended'")
        .await;
    ready(&world).await;
    promote(&mut store).await;
    assert_eq!(active(&world).await, 4);
    assert_eq!(
        world
            .number("SELECT count(*) AS n FROM environments WHERE status = 'suspended'")
            .await,
        1
    );

    // Nor does taking one back.
    let (world, mut store) = self::world().await;
    history(&world, 2, "push", "live", "3 hours").await;
    released(&world, 3, "push", "1 hour").await;
    world
        .run("UPDATE environments SET status = 'suspended'")
        .await;
    check(&mut store).await;
    assert_eq!(active(&world).await, 2);
    assert_eq!(
        world
            .number("SELECT count(*) AS n FROM environments WHERE status = 'suspended'")
            .await,
        1
    );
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

/// Saves the environment's variables, version `n`, `ago`.
async fn save_variables(world: &World, n: u32, ago: &str) {
    world
        .run(&format!(
            "INSERT INTO secret_bundles (id, workspace_id, environment_id, version, encrypted_values, key_count, created_at)
             VALUES ('00000000-0000-0000-0000-00000000080{n}', '{WORKSPACE}', '{ENVIRONMENT}', {n}, decode(repeat('00', 28), 'hex'), 1, now() - interval '{ago}')"
        ))
        .await;
}

/// Has revision `n` be one released with version `variables` of them.
async fn released_with(world: &World, n: u32, variables: u32) {
    world
        .run(&format!(
            "UPDATE revisions SET secret_bundle_id = '00000000-0000-0000-0000-00000000080{variables}' WHERE id = '{}'",
            revision(n)
        ))
        .await;
}

/// Has revision `n` be of an image of its own, as each build's is.
async fn own_image(world: &World, n: u32) {
    let digest = format!("sha256:{}", n.to_string().repeat(64));
    world
        .run(&format!(
            "WITH built AS (
                 INSERT INTO artifacts (workspace_id, project_id, image_ref, image_digest)
                 VALUES ('{WORKSPACE}', '{PROJECT}', 'registry:5000/mine/web@{digest}', '{digest}')
                 RETURNING id
             )
             UPDATE revisions SET artifact_id = built.id FROM built WHERE revisions.id = '{}'",
            revision(n)
        ))
        .await;
}

/// Which version of the variables the environment's revision has.
async fn active_variables(world: &World) -> i64 {
    world
        .number(
            "SELECT b.version::bigint AS n FROM environments e
             JOIN revisions r ON r.id = e.active_revision_id
             JOIN secret_bundles b ON b.id = r.secret_bundle_id",
        )
        .await
}

/// Revision 2 went live with the first variables. The customer has since replaced
/// them, and revision 3, released with the new ones, has not started.
async fn failing_after_a_change() -> (World, Store) {
    let (world, store) = world().await;
    for n in 1..=3 {
        own_image(&world, n).await;
    }
    save_variables(&world, 1, "1 day").await;
    save_variables(&world, 2, "2 hours").await;
    released_with(&world, 2, 1).await;
    released_with(&world, 3, 2).await;
    history(&world, 2, "push", "live", "3 hours").await;
    released(&world, 3, "push", "1 hour").await;
    (world, store)
}

#[tokio::test]
async fn a_failed_deploy_does_not_bring_back_replaced_variables() {
    let (world, mut store) = failing_after_a_change().await;

    check(&mut store).await;
    // Not switched to yet: it has not been checked.
    assert_eq!((active(&world).await, checking(&world).await), (3, 4));
    assert_eq!(active_variables(&world).await, 2);
    // Revision 2's code, and revision 2 itself is as it was.
    assert_eq!(
        world
            .number(&format!(
                "SELECT count(*) AS n FROM revisions old, revisions new
                 WHERE old.id = '{}' AND new.version = 4
                   AND new.artifact_id = old.artifact_id
                   AND new.runtime_profile_id = old.runtime_profile_id
                   AND new.secret_bundle_id <> old.secret_bundle_id",
                revision(2)
            ))
            .await,
        1
    );
}

#[tokio::test]
async fn a_failed_deploy_respects_old_variables_the_customer_chose() {
    // The newest were already there when they chose, so they chose against them.
    let (world, mut store) = failing_after_a_change().await;
    history(&world, 2, "rollback", "live", "90 minutes").await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (2, 0));
    assert_eq!(active_variables(&world).await, 1);

    // Until they save others, which that choice was not about.
    let (world, mut store) = failing_after_a_change().await;
    history(&world, 2, "rollback", "live", "90 minutes").await;
    save_variables(&world, 3, "80 minutes").await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 4));
    check_pod(&world, Some("d.id"), "ready", false).await;
    check(&mut store).await;
    assert_eq!(active(&world).await, 4);
    assert_eq!(active_variables(&world).await, 3);
}

#[tokio::test]
async fn going_back_with_new_variables_is_watched_like_any_release() {
    let (world, mut store) = failing_after_a_change().await;
    world
        .run(&format!(
            "INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, framework, artifact_id, started_at, queued_at)
             SELECT workspace_id, environment_id, 'push', 'live', 'main', 'static', artifact_id, now() - interval '3 hours', now() - interval '3 hours'
             FROM revisions WHERE id = '{}'",
            revision(2)
        ))
        .await;
    check(&mut store).await;

    assert_eq!(
        deployments(
            &world,
            "status = 'failed' AND failure_reason LIKE '%Now checking revision 2''s code with your current variables, as revision 4, before switching to it.%'"
        )
        .await,
        1
    );
    // Static as the build was, which is what keeps it free.
    let watched = "trigger = 'rollback' AND framework = 'static' AND source_branch = 'main'
                   AND source_message LIKE '%after revision 3 did not start'
                   AND revision_id = (SELECT id FROM revisions WHERE version = 4)";
    assert_eq!(
        deployments(&world, &format!("status = 'releasing' AND {watched}")).await,
        1
    );

    // Given its full time, then live once it is serving.
    check(&mut store).await;
    assert_eq!(
        deployments(&world, &format!("status = 'releasing' AND {watched}")).await,
        1
    );
    check_pod(&world, Some("d.id"), "ready", false).await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (4, 0));
    world
        .run("UPDATE environments SET status = 'running'")
        .await;
    check(&mut store).await;
    assert_eq!(
        deployments(&world, &format!("status = 'live' AND {watched}")).await,
        1
    );
}

#[tokio::test]
async fn going_back_with_new_variables_never_falls_through_to_old_ones() {
    let (world, mut store) = failing_after_a_change().await;
    check(&mut store).await;
    // Past its time. Its revision was made just now, so that has to be past it too.
    world
        .run("UPDATE revisions SET created_at = now() - interval '1 hour' WHERE version = 4")
        .await;
    world
        .run("UPDATE deployments SET started_at = now() - interval '1 hour' WHERE status = 'releasing'")
        .await;

    for _ in 0..2 {
        check(&mut store).await;
        assert_eq!((active(&world).await, checking(&world).await), (3, 0));
        assert_eq!(active_variables(&world).await, 2);
        assert_eq!(deployments(&world, "status = 'releasing'").await, 0);
        assert_eq!(
            deployments(
                &world,
                "trigger = 'rollback' AND status = 'failed'
                 AND failure_reason LIKE '%or roll back with the old ones.%Cause:%'"
            )
            .await,
            1
        );
    }
}

#[tokio::test]
async fn going_back_uses_a_revision_that_already_has_the_new_variables() {
    let (world, mut store) = failing_after_a_change().await;
    // Revision 1 is already revision 2's code with the newest variables.
    world
        .run(&format!(
            "UPDATE revisions one SET artifact_id = two.artifact_id FROM revisions two
             WHERE one.id = '{}' AND two.id = '{}'",
            revision(1),
            revision(2)
        ))
        .await;
    released_with(&world, 1, 2).await;

    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 1));
    assert_eq!(world.number("SELECT count(*) AS n FROM revisions").await, 3);
    // Not live before, for all anyone knows, so watched all the same.
    assert_eq!(deployments(&world, "status = 'releasing'").await, 1);
}

#[tokio::test]
async fn going_back_to_unchanged_variables_is_to_the_revision_itself() {
    let (world, mut store) = failing_after_a_change().await;
    released_with(&world, 2, 2).await;

    check(&mut store).await;
    assert_eq!(active(&world).await, 2);
    // It is already serving, so there is nothing new to watch.
    assert_eq!(deployments(&world, "trigger = 'rollback'").await, 0);
    assert_eq!(world.number("SELECT count(*) AS n FROM revisions").await, 3);
}

#[tokio::test]
async fn a_return_that_cannot_be_recorded_changes_nothing() {
    let (world, mut store) = failing_after_a_change().await;
    world
        .run("REVOKE INSERT (source_message) ON deployments FROM ryokai_releaser")
        .await;

    assert!(
        confirm_or_roll_back(&mut store, REGION, Span::minutes(5), &Metrics::default())
            .await
            .is_err()
    );
    assert_eq!(active(&world).await, 3);
    assert_eq!(world.number("SELECT count(*) AS n FROM revisions").await, 3);
    assert_eq!(deployments(&world, "status = 'releasing'").await, 1);
}

#[tokio::test]
async fn a_release_is_checked_with_the_page_set_when_it_was_made() {
    let (world, mut store) = world().await;
    history(&world, 3, "push", "live", "3 hours").await;
    world
        .run("UPDATE environments SET release_check_path = '/ready'")
        .await;
    ready(&world).await;
    promote(&mut store).await;
    // Changed since, which is for the next one.
    world
        .run("UPDATE environments SET release_check_path = '/other'")
        .await;
    assert_eq!(
        store.awaiting(REGION).await.unwrap()[0].release_check_path,
        "/ready"
    );

    time_out(&world).await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 0));
    assert_eq!(
        deployments(
            &world,
            "failure_reason LIKE '%its release check page (/ready) did not succeed%'"
        )
        .await,
        1
    );
}

#[tokio::test]
async fn going_back_to_older_code_does_not_ask_it_for_a_newer_page() {
    let (world, mut store) = deploy_with_bad_variables().await;
    world
        .run("UPDATE revisions SET release_check_path = '/ready' WHERE version = 4")
        .await;
    world
        .run("UPDATE environments SET release_check_path = '/ready'")
        .await;

    // Revision 3's code, which never had the page, with the new variables.
    check(&mut store).await;
    assert_eq!(checking(&world).await, 5);
    assert_eq!(
        world
            .number(
                "SELECT count(*) AS n FROM revisions WHERE version = 5 AND release_check_path = ''"
            )
            .await,
        1
    );
}

/// Gives the environment a managed database, so that checks need a copy of it.
async fn with_database(world: &World) {
    world
        .run(&format!(
            "INSERT INTO datastores (workspace_id, environment_id, engine, status, name, cluster_name, database_name, role_name, available_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'postgres', 'available', 'main', 'tenant-shared', 'db_real', 'app_real', now())"
        ))
        .await;
}

/// What the steward records for the check under way.
async fn data(world: &World, column: &str, value: &str) {
    world
        .run(&format!(
            "INSERT INTO release_check_data (deployment_id, workspace_id, environment_id, region, {column})
             SELECT checking_deployment_id, workspace_id, id, region, {value} FROM environments"
        ))
        .await;
}

#[tokio::test]
async fn a_check_is_given_its_full_time_once_its_data_is_ready() {
    let (world, mut store) = world().await;
    with_database(&world).await;
    ready(&world).await;
    promote(&mut store).await;

    // Past the time a check gets, but its data is still being made. Nor does a pod that
    // cannot be using that data pass it.
    world
        .run("UPDATE revisions SET created_at = now() - interval '20 minutes'")
        .await;
    world
        .run("UPDATE deployments SET started_at = now() - interval '20 minutes'")
        .await;
    check_pod(&world, Some("d.id"), "ready", false).await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 4));

    world.run("DELETE FROM replicas").await;
    data(&world, "ready_at", "now()").await;
    check(&mut store).await;
    assert_eq!(checking(&world).await, 4);

    check_pod(&world, Some("d.id"), "ready", false).await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (4, 0));
}

#[tokio::test]
async fn a_release_whose_data_cannot_be_made_never_goes_live() {
    for (never_started, refused) in [(false, true), (false, false), (true, false)] {
        let (world, mut store) = world().await;
        with_database(&world).await;
        ready(&world).await;
        promote(&mut store).await;
        if never_started {
            // Nothing from the steward at all.
            time_out(&world).await;
        } else {
            data(&world, "failure_reason", "'its databases come to 900 MB'").await;
            world
                .run(&format!(
                    "UPDATE release_check_data SET refused = {refused}"
                ))
                .await;
        }
        // Whether the customer is told that trying again can help.
        let kind = if refused { "copy_refused" } else { "copying" };
        // Even so.
        check_pod(&world, Some("d.id"), "ready", false).await;

        check(&mut store).await;
        assert_eq!((active(&world).await, checking(&world).await), (3, 0));
        let cause = if never_started {
            "did not finish copying"
        } else {
            "900 MB"
        };
        assert_eq!(
            deployments(
                &world,
                &format!(
                    "status = 'failed' AND failure_kind = '{kind}' AND failure_reason LIKE '%could not be checked%revision 3%{cause}%'"
                )
            )
            .await,
            1
        );
    }
}

/// A new build that has passed its check, on a copy of the database, while revision 3,
/// which is other code and has been live, serves.
async fn passed_on_a_copy() -> (World, Store) {
    let (world, store) = world().await;
    own_image(&world, 3).await;
    history(&world, 3, "push", "live", "1 day").await;
    with_database(&world).await;
    ready(&world).await;
    (world, store)
}

async fn pass(world: &World, store: &mut Store) {
    promote(store).await;
    data(world, "ready_at", "now()").await;
    check_pod(world, Some("d.id"), "ready", false).await;
    check(store).await;
}

/// The pod trying revision 3 on what the release changed.
async fn previous_pod(world: &World, phase: &str, detail: &str) {
    world
        .run(&format!(
            "INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, detail, started_at, last_seen_at, checking_deployment_id)
             SELECT '{WORKSPACE}', '{ENVIRONMENT}', '{}', gen_random_uuid()::text, 'ns', 'pod', 'web', '{phase}', {detail}, now(), now(), e.checking_deployment_id
             FROM environments e",
            revision(3)
        ))
        .await;
}

const TRYING: &str = "status = 'releasing' AND previous_revision_id IS NOT NULL";

#[tokio::test]
async fn what_is_live_must_work_on_what_the_release_changed() {
    let (world, mut store) = passed_on_a_copy().await;
    pass(&world, &mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 4));
    assert_eq!(deployments(&world, TRYING).await, 1);

    // The pods serving it have not been tried on anything, and it gets its full time.
    world
        .run(&format!(
            "INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, started_at, last_seen_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', '{}', 'serving', 'ns', 'pod', 'web', 'ready', now(), now())",
            revision(3)
        ))
        .await;
    time_out(&world).await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 4));

    previous_pod(&world, "ready", "NULL").await;
    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (4, 0));
}

#[tokio::test]
async fn a_release_that_breaks_what_is_live_is_stopped() {
    let (world, mut store) = passed_on_a_copy().await;
    pass(&world, &mut store).await;
    // Something its serving pods once said has nothing to do with it.
    world
        .run(&format!(
            "INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, detail, started_at, last_seen_at)
             VALUES ('{WORKSPACE}', '{ENVIRONMENT}', '{}', 'serving', 'ns', 'pod', 'web', 'ready', 'unrelated', now(), now() + interval '1 hour')",
            revision(3)
        ))
        .await;
    previous_pod(&world, "unhealthy", "'no such column'").await;
    world
        .run(&format!(
            "UPDATE deployments SET previous_tested_at = now() - interval '1 hour' WHERE {TRYING}"
        ))
        .await;
    time_out(&world).await;
    world
        .run("UPDATE release_check_data SET ready_at = now() - interval '1 hour'")
        .await;

    check(&mut store).await;
    assert_eq!((active(&world).await, checking(&world).await), (3, 0));
    assert_eq!(
        deployments(
            &world,
            "status = 'failed' AND breaks_previous AND switched_at IS NULL
             AND failure_reason LIKE '%revision 3 did not work%Release anyway%no such column'"
        )
        .await,
        1
    );
}

#[tokio::test]
async fn what_is_live_is_tried_only_when_that_would_mean_something() {
    for (why, change) in [
        (
            "someone accepted it",
            "UPDATE deployments SET released_anyway_by_user_id = gen_random_uuid() WHERE status = 'releasing'".to_owned(),
        ),
        (
            "it never worked",
            "UPDATE deployments SET status = 'cancelled' WHERE status = 'live'".to_owned(),
        ),
        (
            "nothing was copied",
            "DELETE FROM datastores".to_owned(),
        ),
        (
            "only a cache, which starts empty",
            "UPDATE datastores SET engine = 'valkey'".to_owned(),
        ),
        (
            "it is going back to code that has been live, perhaps because this is broken",
            format!(
                "INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, revision_id, started_at, switched_at, finished_at)
                 VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'push', 'live', 'main', '{}', now() - interval '2 days', now() - interval '2 days', now() - interval '2 days')",
                revision(1)
            ),
        ),
    ] {
        let (world, mut store) = passed_on_a_copy().await;
        world.run(&change).await;
        pass(&world, &mut store).await;
        assert_eq!(
            (active(&world).await, deployments(&world, TRYING).await),
            (4, 0),
            "{why}"
        );
    }
}

#[tokio::test]
async fn what_is_live_is_tried_on_a_customers_own_test_database() {
    let (world, mut store) = passed_on_a_copy().await;
    world.run("DELETE FROM datastores").await;
    world
        .run(&format!(
            "INSERT INTO release_check_variables (environment_id, workspace_id, encrypted_values)
             VALUES ('{ENVIRONMENT}', '{WORKSPACE}', '')"
        ))
        .await;
    pass(&world, &mut store).await;
    assert_eq!(
        (active(&world).await, deployments(&world, TRYING).await),
        (3, 1)
    );
}

#[tokio::test]
async fn calling_it_a_rollback_does_not_get_a_stopped_build_released() {
    let (world, mut store) = passed_on_a_copy().await;
    promote(&mut store).await;
    world
        .run("UPDATE deployments SET trigger = 'rollback' WHERE status = 'releasing'")
        .await;
    data(&world, "ready_at", "now()").await;
    check_pod(&world, Some("d.id"), "ready", false).await;
    check(&mut store).await;
    assert_eq!(
        (active(&world).await, deployments(&world, TRYING).await),
        (3, 1)
    );
}

#[tokio::test]
async fn replaced_variables_go_out_of_use_even_when_the_release_breaks_what_is_live() {
    let (world, mut store) = passed_on_a_copy().await;
    save_variables(&world, 1, "2 hours").await;
    pass(&world, &mut store).await;
    world
        .run(&format!(
            "UPDATE deployments SET previous_tested_at = now() - interval '1 hour' WHERE {TRYING}"
        ))
        .await;
    time_out(&world).await;
    world
        .run("UPDATE release_check_data SET ready_at = now() - interval '1 hour'")
        .await;
    check(&mut store).await;

    // Revision 3's code with the new variables, which is revision 5.
    assert_eq!((active(&world).await, checking(&world).await), (3, 5));
    assert_eq!(deployments(&world, "breaks_previous").await, 1);
}

#[tokio::test]
async fn a_failure_says_what_it_failed_at() {
    // Its check.
    let (world, mut store) = world().await;
    ready(&world).await;
    promote(&mut store).await;
    time_out(&world).await;
    check(&mut store).await;
    assert_eq!(deployments(&world, "failure_kind = 'checking'").await, 1);

    // The version that was live.
    let (world, mut store) = passed_on_a_copy().await;
    pass(&world, &mut store).await;
    for sql in [
        "UPDATE deployments SET previous_tested_at = now() - interval '1 hour' WHERE previous_revision_id IS NOT NULL",
        "UPDATE release_check_data SET ready_at = now() - interval '1 hour'",
    ] {
        world.run(sql).await;
    }
    time_out(&world).await;
    check(&mut store).await;
    assert_eq!(deployments(&world, "failure_kind = 'previous'").await, 1);

    // The environment being suspended part way.
    let (world, mut store) = self::world().await;
    ready(&world).await;
    promote(&mut store).await;
    world
        .run("UPDATE environments SET status = 'suspended'")
        .await;
    check(&mut store).await;
    assert_eq!(deployments(&world, "failure_kind = 'suspended'").await, 1);

    // Being replaced while it is checked, which is nothing to fix.
    let (world, mut store) = self::world().await;
    ready(&world).await;
    promote(&mut store).await;
    world
        .run("UPDATE environments SET checking_deployment_id = NULL")
        .await;
    check(&mut store).await;
    assert_eq!(deployments(&world, "failure_kind = 'superseded'").await, 1);

    // And once switched to, whoever chose it. Or being replaced then.
    for (trigger, replaced, kind) in [
        ("push", false, "starting"),
        ("rollback", false, "starting"),
        ("push", true, "superseded"),
    ] {
        let (world, mut store) = self::world().await;
        history(&world, 2, "push", "live", "1 day").await;
        released(&world, 3, trigger, "1 hour").await;
        if replaced {
            point(&world, 2, "running").await;
        }
        check(&mut store).await;
        assert_eq!(
            deployments(&world, &format!("failure_kind = '{kind}'")).await,
            1,
            "{trigger} {replaced}"
        );
    }
}

#[tokio::test]
async fn only_what_the_release_step_starts_itself_is_automatic() {
    let (world, mut store) = failing_after_a_change().await;
    check(&mut store).await;
    assert_eq!(
        deployments(&world, "automatic AND trigger = 'rollback'").await,
        1
    );
    assert_eq!(
        deployments(&world, "automatic AND status <> 'releasing'").await,
        0
    );
}
