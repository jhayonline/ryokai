//! What the controller may say about an environment, and when it must not.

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
