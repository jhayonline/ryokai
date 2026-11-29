//! Deploying and rolling back, run as `ryokai_app`, through the services and the API.

mod support;

use ryokai_web_ui::backend::{
    auth::rbac::Capability,
    services::{
        Refused,
        deployments::{self, RevisionState},
    },
};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};
use serde_json::json;
use support::{Req, TestApp};

const OWNER: Uuid = Uuid::from_u128(0x1A);
const OBSERVER: Uuid = Uuid::from_u128(0x1B);
const MINE: Uuid = Uuid::from_u128(0xA);
const WEB: Uuid = Uuid::from_u128(0x100);
const WEB_ENV: Uuid = Uuid::from_u128(0x200);
const OTHER_ENV: Uuid = Uuid::from_u128(0x201);
const REV_1: Uuid = Uuid::from_u128(0x301);
const REV_2: Uuid = Uuid::from_u128(0x302);
const OTHER_REV: Uuid = Uuid::from_u128(0x303);
const QUEUED: Uuid = Uuid::from_u128(0x401);
const BUILDING: Uuid = Uuid::from_u128(0x402);
const RELEASING: Uuid = Uuid::from_u128(0x403);

fn digest(n: u8) -> String {
    format!("sha256:{}", format!("{n:x}").repeat(64))
}

/// A project with a production environment (`WEB_ENV`) serving revision 2, and a
/// second environment of the same project with a revision of its own. Three
/// deployments are in different stages.
async fn seed(owner: &DatabaseConnection, workspace: Uuid) {
    owner
        .execute_unprepared(&format!(
            "INSERT INTO projects (id, workspace_id, name, slug) VALUES ('{WEB}', '{workspace}', 'web', 'web');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{WEB_ENV}', '{WEB}', '{workspace}', 'production', 'production', 'main', 'site', 'accra-1'),
                        ('{OTHER_ENV}', '{WEB}', '{workspace}', 'staging', 'preview', 'dev', '', 'accra-1');
             WITH profile AS (
                 INSERT INTO runtime_profiles (workspace_id, health_check_path) VALUES ('{workspace}', '/') RETURNING id
             ), artifact AS (
                 INSERT INTO artifacts (workspace_id, project_id, image_ref, image_digest)
                 VALUES ('{workspace}', '{WEB}', 'r/web@{d1}', '{d1}') RETURNING id
             )
             INSERT INTO revisions (id, workspace_id, environment_id, artifact_id, runtime_profile_id, version)
                 SELECT v.id, '{workspace}', v.env, (SELECT id FROM artifact), (SELECT id FROM profile), v.version
                 FROM (VALUES ('{REV_1}'::uuid, '{WEB_ENV}'::uuid, 1), ('{REV_2}'::uuid, '{WEB_ENV}'::uuid, 2),
                              ('{OTHER_REV}'::uuid, '{OTHER_ENV}'::uuid, 1)) AS v(id, env, version);
             UPDATE environments SET active_revision_id = '{REV_2}', status = 'running' WHERE id = '{WEB_ENV}';
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, started_at)
                 VALUES ('{QUEUED}', '{workspace}', '{WEB_ENV}', 'push', 'queued', 'main', NULL),
                        ('{BUILDING}', '{workspace}', '{WEB_ENV}', 'push', 'building', 'main', now()),
                        ('{RELEASING}', '{workspace}', '{WEB_ENV}', 'push', 'releasing', 'main', now());",
            d1 = digest(1),
        ))
        .await
        .expect("owner should insert the project");
}

async fn boot() -> TestApp {
    let app = TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OWNER}', 'o@example.com', 'O'), ('{OBSERVER}', 'v@example.com', 'V');
             INSERT INTO workspaces (id, name, slug) VALUES ('{MINE}', 'Mine', 'mine');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OWNER}', 'owner', now()), ('{MINE}', '{OBSERVER}', 'observer', now());"
        ))
        .await
        .unwrap();
    seed(app.owner(), MINE).await;
    app
}

async fn text(app: &TestApp, sql: &str) -> String {
    app.owner()
        .query_one_raw(Statement::from_string(DbBackend::Postgres, sql))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index::<String>(0)
        .unwrap()
}

async fn status_of(app: &TestApp, deployment: Uuid) -> String {
    text(
        app,
        &format!("SELECT status::text FROM deployments WHERE id = '{deployment}'"),
    )
    .await
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_deploy_cancels_what_is_in_flight_and_queues_the_branch() {
    let app = boot().await;
    let queued = deployments::deploy(
        app.app_db(),
        MINE,
        OWNER,
        WEB_ENV,
        deployments::Head::new("c".repeat(40), "Fix the checkout".to_owned()),
        None,
    )
    .await
    .unwrap()
    .expect("an owner may deploy");
    assert_eq!(queued.superseded, 2);
    assert_eq!(status_of(&app, QUEUED).await, "cancelled");
    assert_eq!(status_of(&app, BUILDING).await, "cancelled");
    assert_eq!(
        status_of(&app, RELEASING).await,
        "releasing",
        "a release is left to finish"
    );

    let row = text(
        &app,
        &format!(
            "SELECT status || ' ' || trigger || ' ' || source_branch || ' ' || root_directory
                    || ' ' || left(source_commit, 7) || ' ' || source_message
             FROM deployments WHERE id = '{}'",
            queued.deployment_id
        ),
    )
    .await;
    assert_eq!(row, "queued manual main site ccccccc Fix the checkout");
    assert!(deployments::Head::new("not-a-sha".to_owned(), String::new()).is_none());
    assert_eq!(
        text(
            &app,
            "SELECT count(*)::text FROM audit_log_entries WHERE action = 'deployment.queued'"
        )
        .await,
        "1"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_observer_can_neither_deploy_nor_roll_back() {
    let app = boot().await;
    assert_eq!(
        deployments::deploy(app.app_db(), MINE, OBSERVER, WEB_ENV, None, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::Forbidden(Capability::EnvironmentDeploy)
    );
    assert_eq!(
        deployments::roll_back(app.app_db(), MINE, OBSERVER, WEB_ENV, REV_1, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::Forbidden(Capability::EnvironmentDeploy)
    );
    assert_eq!(status_of(&app, QUEUED).await, "queued");
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_moves_the_pointer_without_a_build() {
    let app = boot().await;
    let released = deployments::roll_back(app.app_db(), MINE, OWNER, WEB_ENV, REV_1, None)
        .await
        .unwrap()
        .expect("an earlier revision may be put back");
    assert_eq!(released.superseded, 3);
    // Built but not released: left alone, it would be released over the rollback.
    for cancelled in [QUEUED, BUILDING, RELEASING] {
        assert_eq!(status_of(&app, cancelled).await, "cancelled");
    }

    let row = text(
        &app,
        &format!(
            "SELECT status || ' ' || trigger || ' ' || (revision_id = '{REV_1}')::text
             FROM deployments WHERE id = '{}'",
            released.deployment_id
        ),
    )
    .await;
    assert_eq!(row, "releasing rollback true");
    assert_eq!(
        text(&app, &format!("SELECT active_revision_id::text || ' ' || status FROM environments WHERE id = '{WEB_ENV}'")).await,
        format!("{REV_1} deploying")
    );
    assert_eq!(
        text(&app, "SELECT after->>'version' FROM audit_log_entries WHERE action = 'environment.rolled_back'").await,
        "1"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_leaves_a_deployment_that_was_already_released() {
    let app = boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE deployments SET revision_id = '{REV_2}' WHERE id = '{RELEASING}'"
        ))
        .await
        .unwrap();

    let released = deployments::roll_back(app.app_db(), MINE, OWNER, WEB_ENV, REV_1, None)
        .await
        .unwrap()
        .expect("an earlier revision may be put back");

    // The release step sees that the environment has moved on, and closes it.
    assert_eq!(released.superseded, 2);
    assert_eq!(status_of(&app, RELEASING).await, "releasing");
}

/// Rolls back to revision 1, which does not start, as the release step leaves it.
async fn failed_rollback(app: &TestApp) {
    let rollback = deployments::roll_back(app.app_db(), MINE, OWNER, WEB_ENV, REV_1, None)
        .await
        .unwrap()
        .expect("an earlier revision may be put back");
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE deployments SET status = 'failed', failure_reason = 'It did not start'
             WHERE id = '{}'",
            rollback.deployment_id
        ))
        .await
        .unwrap();
}

/// A pod of `revision`, as the controller records it.
async fn pod(app: &TestApp, revision: Uuid, process: &str, phase: &str) {
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, started_at, last_seen_at)
             VALUES ('{MINE}', '{WEB_ENV}', '{revision}', gen_random_uuid()::text, 'ns', 'pod', '{process}', '{phase}', now(), now())"
        ))
        .await
        .unwrap();
}

/// Each revision's number, whether the environment is set to it, and its state.
async fn states(app: &TestApp) -> Vec<(i32, bool, RevisionState)> {
    deployments::revisions(app.app_db(), MINE, OWNER, WEB_ENV)
        .await
        .unwrap()
        .unwrap()
        .into_iter()
        .map(|revision| (revision.version, revision.current, revision.state))
        .collect()
}

async fn retry(app: &TestApp) -> Result<deployments::Queued, Refused> {
    deployments::roll_back(app.app_db(), MINE, OWNER, WEB_ENV, REV_1, None)
        .await
        .unwrap()
}

const RESTART: &str = "SELECT coalesce(max(restart_requested_at)::text, '') FROM environments";

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_that_did_not_start_can_be_tried_again() {
    let app = boot().await;
    // The revision rolled back from, still answering requests.
    pod(&app, REV_2, "web", "ready").await;
    failed_rollback(&app).await;
    pod(&app, REV_1, "web", "unhealthy").await;
    assert_eq!(
        states(&app).await,
        [
            (2, false, RevisionState::Serving),
            (1, true, RevisionState::NotStarted)
        ]
    );
    // A first rollback changes the revision, which is enough to replace the pods.
    assert_eq!(text(&app, RESTART).await, "");

    let retried = retry(&app).await.expect("it may be tried again");
    assert_eq!(status_of(&app, retried.deployment_id).await, "releasing");
    assert_eq!(
        states(&app).await,
        [
            (2, false, RevisionState::Serving),
            (1, true, RevisionState::Starting)
        ]
    );
    let first = text(&app, RESTART).await;
    assert_ne!(first, "");
    assert_eq!(
        text(&app, "SELECT after->>'retry' FROM audit_log_entries WHERE action = 'environment.rolled_back' ORDER BY created_at DESC LIMIT 1").await,
        "true"
    );

    // Not twice at once: that would restart pods still being given their time.
    assert_eq!(retry(&app).await.unwrap_err(), Refused::StillStarting);
    assert_eq!(text(&app, RESTART).await, first);

    // But again once that one has failed too.
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE deployments SET status = 'failed', failure_reason = 'Again' WHERE id = '{}'",
            retried.deployment_id
        ))
        .await
        .unwrap();
    retry(&app).await.expect("it may be tried a third time");
    assert_ne!(text(&app, RESTART).await, first);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_that_started_late_is_serving_and_not_restarted() {
    // Seen either way: by its pods, or by the status the controller gave.
    for by_pod in [true, false] {
        let app = boot().await;
        failed_rollback(&app).await;
        if by_pod {
            pod(&app, REV_1, "web", "ready").await;
        } else {
            app.owner()
                .execute_unprepared("UPDATE environments SET status = 'running'")
                .await
                .unwrap();
        }

        assert_eq!(
            states(&app).await[1],
            (1, true, RevisionState::Serving),
            "by pod: {by_pod}"
        );
        assert_eq!(retry(&app).await.unwrap_err(), Refused::AlreadyServing);
        assert_eq!(text(&app, RESTART).await, "");
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn only_ready_web_pods_that_have_not_stopped_are_serving() {
    let app = boot().await;
    failed_rollback(&app).await;
    pod(&app, REV_2, "worker", "ready").await;
    pod(&app, REV_2, "web", "starting").await;
    pod(&app, REV_2, "web", "ready").await;
    app.owner()
        .execute_unprepared(
            "UPDATE replicas SET stopped_at = now() WHERE process_type = 'web' AND phase = 'ready'",
        )
        .await
        .unwrap();

    assert_eq!(
        states(&app).await,
        [
            (2, false, RevisionState::Idle),
            (1, true, RevisionState::NotStarted)
        ]
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_app_that_went_live_and_fell_asleep_is_still_serving() {
    let app = boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE environments SET status = 'sleeping' WHERE id = '{WEB_ENV}';
             INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, revision_id, started_at, finished_at)
                 VALUES ('{MINE}', '{WEB_ENV}', 'push', 'live', 'main', '{REV_2}', now(), now())"
        ))
        .await
        .unwrap();

    assert_eq!(states(&app).await[0], (2, true, RevisionState::Serving));
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_does_not_lift_a_suspension() {
    let app = boot().await;
    app.owner()
        .execute_unprepared("UPDATE environments SET status = 'suspended'")
        .await
        .unwrap();
    failed_rollback(&app).await;
    retry(&app).await.unwrap();

    assert_eq!(
        text(&app, &format!("SELECT active_revision_id::text || ' ' || status FROM environments WHERE id = '{WEB_ENV}'")).await,
        format!("{REV_1} suspended")
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_serving_revision_and_another_environments_revision_are_refused() {
    let app = boot().await;
    assert_eq!(
        deployments::roll_back(app.app_db(), MINE, OWNER, WEB_ENV, REV_2, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::AlreadyServing
    );
    assert_eq!(
        deployments::roll_back(app.app_db(), MINE, OWNER, WEB_ENV, OTHER_REV, None)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::NotFound
    );
    assert_eq!(
        status_of(&app, QUEUED).await,
        "queued",
        "a refusal cancels nothing"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_api_deploys_rolls_back_and_lists() {
    let app = TestApp::boot_with_valkey().await;
    let signed_up = app
        .post_json(
            "/api/auth/sign-up",
            json!({
                "name": "Ama", "email": "ama@example.com",
                "workspaceName": "Ama Studio", "password": "a long enough passphrase",
            }),
            &Req::browser().client_ip("1"),
        )
        .await;
    let access = signed_up.cookie_value("ryokai_access").unwrap();
    let workspace: Uuid = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT id FROM workspaces WHERE slug = 'ama-studio'",
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "id")
        .unwrap();
    seed(app.owner(), workspace).await;
    let req = Req::browser().cookie("ryokai_access", &access);
    let base = "/api/workspaces/ama-studio";

    let serving = app
        .post_json(
            &format!("{base}/environments/{WEB_ENV}/rollback"),
            json!({ "revisionId": REV_2 }),
            &req,
        )
        .await;
    assert_eq!(serving.status(), 409, "{}", serving.text());
    assert_eq!(serving.json()["error"], "already_serving");

    let deployed = app
        .post_json(
            &format!("{base}/environments/{WEB_ENV}/deployments"),
            json!({}),
            &req,
        )
        .await;
    assert_eq!(deployed.status(), 201, "{}", deployed.text());
    assert_eq!(deployed.json()["deployment"]["superseded"], 2);

    let listed = app
        .get_as(&format!("{base}/deployments?project=web"), &req)
        .await;
    assert_eq!(listed.status(), 200);
    assert_eq!(listed.json()["deployments"][0]["trigger"], "manual");

    let project = app.get_as(&format!("{base}/projects/web"), &req).await;
    assert_eq!(project.json()["project"]["activeVersion"], 2);

    let revisions = app
        .get_as(&format!("{base}/environments/{WEB_ENV}/revisions"), &req)
        .await;
    assert_eq!(revisions.json()["revisions"][0]["serving"], true);

    let missing = app
        .post_json(
            &format!("{base}/environments/{}/deployments", Uuid::nil()),
            json!({}),
            &req,
        )
        .await;
    assert_eq!(missing.status(), 404);
}
