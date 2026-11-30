//! Deploying and rolling back, run as `ryokai_app`, through the services and the API.

mod support;

use ryokai_web_ui::backend::{
    auth::rbac::Capability,
    services::{
        Refused,
        deployments::{self, Replacing, RevisionState, Rollback, Variables},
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

fn to(revision_id: Uuid, variables: Variables) -> Rollback {
    Rollback {
        revision_id,
        variables,
        replacing: Replacing::Anything,
    }
}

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
        deployments::roll_back(
            app.app_db(),
            MINE,
            OBSERVER,
            WEB_ENV,
            to(REV_1, Variables::Current),
            None
        )
        .await
        .unwrap()
        .unwrap_err(),
        Refused::Forbidden(Capability::EnvironmentDeploy)
    );
    assert_eq!(status_of(&app, QUEUED).await, "queued");
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_is_checked_without_a_build_before_anything_moves() {
    let app = boot().await;
    let released = deployments::roll_back(
        app.app_db(),
        MINE,
        OWNER,
        WEB_ENV,
        to(REV_1, Variables::Current),
        None,
    )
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
        text(&app, &format!("SELECT (e.checking_deployment_id = d.id AND d.switched_at IS NULL)::text FROM environments e, deployments d WHERE e.id = '{WEB_ENV}' AND d.id = '{}'", released.deployment_id)).await,
        "true"
    );
    assert_eq!(
        text(&app, &format!("SELECT active_revision_id::text || ' ' || status FROM environments WHERE id = '{WEB_ENV}'")).await,
        format!("{REV_2} running"),
        "not until it has passed its check"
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
            "UPDATE deployments SET revision_id = '{REV_2}', switched_at = now() WHERE id = '{RELEASING}'"
        ))
        .await
        .unwrap();

    let released = deployments::roll_back(
        app.app_db(),
        MINE,
        OWNER,
        WEB_ENV,
        to(REV_1, Variables::Current),
        None,
    )
    .await
    .unwrap()
    .expect("an earlier revision may be put back");

    // The release step sees that the environment has moved on, and closes it.
    assert_eq!(released.superseded, 2);
    assert_eq!(status_of(&app, RELEASING).await, "releasing");
}

/// Rolls back to revision 1, which does not pass its check.
async fn failed_rollback(app: &TestApp) {
    let rollback = retry(app).await.expect("it may be rolled back to");
    fail(app, rollback.deployment_id).await;
}

/// Switches the environment to what it is checking, as the release step does.
async fn switch(app: &TestApp) {
    app.owner()
        .execute_unprepared(
            "UPDATE deployments SET switched_at = now()
                 WHERE id IN (SELECT checking_deployment_id FROM environments);
             UPDATE environments e
                 SET active_revision_id = d.revision_id, checking_deployment_id = NULL,
                     status = CASE WHEN e.status = 'suspended' THEN e.status ELSE 'deploying' END
                 FROM deployments d WHERE d.id = e.checking_deployment_id",
        )
        .await
        .unwrap();
}

/// Rolls back to revision 1, which passes its check and then does not start.
async fn failed_after_switching(app: &TestApp) {
    let rollback = retry(app).await.expect("it may be rolled back to");
    switch(app).await;
    fail(app, rollback.deployment_id).await;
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
    deployments::roll_back(
        app.app_db(),
        MINE,
        OWNER,
        WEB_ENV,
        to(REV_1, Variables::Current),
        None,
    )
    .await
    .unwrap()
}

const OLD: Uuid = Uuid::from_u128(0x501);
const NEW: Uuid = Uuid::from_u128(0x502);

/// Both revisions shipped with the `OLD` variables, and the customer has since saved
/// `NEW` ones. Revision 1 is a static site.
async fn changed_variables(app: &TestApp) {
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO secret_bundles (id, workspace_id, environment_id, version, encrypted_values, key_count)
                 VALUES ('{OLD}', '{MINE}', '{WEB_ENV}', 1, decode(repeat('00', 28), 'hex'), 1),
                        ('{NEW}', '{MINE}', '{WEB_ENV}', 2, decode(repeat('11', 28), 'hex'), 1);
             UPDATE revisions SET secret_bundle_id = '{OLD}' WHERE environment_id = '{WEB_ENV}';
             INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, framework, artifact_id, revision_id, started_at, finished_at, queued_at)
                 SELECT workspace_id, environment_id, 'push', 'live', 'main', 'static', artifact_id, id, now(), now(), now() - interval '1 day'
                 FROM revisions WHERE id = '{REV_1}'"
        ))
        .await
        .unwrap();
}

/// What was asked for, whether being checked or already switched to: the revision's
/// number and its variables' version.
const SET_TO: &str = "SELECT r.version || ' with variables ' || coalesce(b.version::text, 'none')
    FROM environments e
    LEFT JOIN deployments c ON c.id = e.checking_deployment_id
    JOIN revisions r ON r.id = coalesce(c.revision_id, e.active_revision_id)
    LEFT JOIN secret_bundles b ON b.id = r.secret_bundle_id
    WHERE e.name = 'production'";

async fn roll_back_with(
    app: &TestApp,
    revision: Uuid,
    variables: Variables,
) -> Result<deployments::Queued, Refused> {
    deployments::roll_back(
        app.app_db(),
        MINE,
        OWNER,
        WEB_ENV,
        to(revision, variables),
        None,
    )
    .await
    .unwrap()
}

/// Fails a deployment, and ends its check, as the release step does.
async fn fail(app: &TestApp, deployment: Uuid) {
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE environments SET checking_deployment_id = NULL
                 WHERE checking_deployment_id = '{deployment}';
             UPDATE deployments SET status = 'failed', failure_reason = 'It did not start'
                 WHERE id = '{deployment}'"
        ))
        .await
        .unwrap();
}

const REVISIONS: &str = "SELECT count(*)::text FROM revisions r JOIN environments e ON e.id = r.environment_id WHERE e.name = 'production'";

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_does_not_bring_back_replaced_variables() {
    let app = boot().await;
    changed_variables(&app).await;

    let rolled = roll_back_with(&app, REV_1, Variables::default())
        .await
        .unwrap();
    assert_eq!(rolled.revision, Some(3));
    assert_eq!(text(&app, SET_TO).await, "3 with variables 2");
    // The same code and shape, and revision 1 itself is as it was.
    assert_eq!(
        text(
            &app,
            &format!(
                "SELECT count(*)::text FROM revisions old, revisions new
             WHERE old.id = '{REV_1}' AND old.secret_bundle_id = '{OLD}' AND new.version = 3
               AND new.artifact_id = old.artifact_id
               AND new.runtime_profile_id = old.runtime_profile_id"
            )
        )
        .await,
        "1"
    );
    assert_eq!(
        text(&app, "SELECT concat_ws(' ', after->>'version', after->>'variables', after->>'askedForRevisionId') FROM audit_log_entries WHERE action = 'environment.rolled_back'").await,
        format!("3 current {REV_1}")
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_keeps_the_release_check_page_its_code_has() {
    let app = boot().await;
    changed_variables(&app).await;
    // Revision 1 predates the page the customer has since added.
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE environments SET release_check_path = '/ready';
             UPDATE revisions SET release_check_path = '/ready' WHERE id = '{REV_2}'"
        ))
        .await
        .unwrap();

    let rolled = roll_back_with(&app, REV_1, Variables::Current)
        .await
        .unwrap();
    assert_eq!(rolled.revision, Some(3));
    assert_eq!(
        text(
            &app,
            "SELECT release_check_path || '.' FROM revisions WHERE version = 3"
        )
        .await,
        "."
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_static_site_stays_free_after_a_rollback() {
    let app = boot().await;
    changed_variables(&app).await;
    roll_back_with(&app, REV_1, Variables::Current)
        .await
        .unwrap();

    switch(&app).await;

    // The meter's own condition, for the revision now in use.
    assert_eq!(
        text(&app, "SELECT count(*)::text FROM deployments built JOIN environments e ON e.active_revision_id = built.revision_id WHERE built.framework = 'static' AND e.name = 'production'").await,
        "1"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_revisions_old_variables_come_back_only_when_asked_for() {
    let app = boot().await;
    changed_variables(&app).await;

    let rolled = roll_back_with(&app, REV_1, Variables::Original)
        .await
        .unwrap();
    assert_eq!(rolled.revision, Some(1));
    assert_eq!(text(&app, SET_TO).await, "1 with variables 1");
    assert_eq!(text(&app, REVISIONS).await, "2");

    // They were the problem. Trying again with the current ones is a new revision, so
    // its pods are replaced without asking for a restart.
    fail(&app, rolled.deployment_id).await;
    let retried = roll_back_with(&app, REV_1, Variables::Current)
        .await
        .unwrap();
    assert_eq!(retried.revision, Some(3));
    assert_eq!(text(&app, SET_TO).await, "3 with variables 2");
    assert_eq!(text(&app, RESTART).await, "");
}

#[tokio::test]
#[serial_test::file_serial]
async fn asking_again_does_not_make_another_revision() {
    let app = boot().await;
    changed_variables(&app).await;
    let first = roll_back_with(&app, REV_1, Variables::Current)
        .await
        .unwrap();

    // Asked for as either, it is the one already starting.
    let third =
        Uuid::parse_str(&text(&app, "SELECT id::text FROM revisions WHERE version = 3").await)
            .unwrap();
    for revision in [REV_1, third] {
        assert_eq!(
            roll_back_with(&app, revision, Variables::Current)
                .await
                .unwrap_err(),
            Refused::StillStarting
        );
    }

    // And a retry is of that one, in a new check.
    fail(&app, first.deployment_id).await;
    let again = roll_back_with(&app, REV_1, Variables::Current)
        .await
        .unwrap();
    assert_eq!(again.revision, Some(3));
    assert_eq!(text(&app, RESTART).await, "");
    assert_eq!(text(&app, REVISIONS).await, "3");

    // Unless the variables have changed again, which may be the fix.
    fail(&app, again.deployment_id).await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO secret_bundles (workspace_id, environment_id, version, encrypted_values, key_count)
             VALUES ('{MINE}', '{WEB_ENV}', 3, decode(repeat('22', 28), 'hex'), 1)"
        ))
        .await
        .unwrap();
    roll_back_with(&app, third, Variables::Current)
        .await
        .unwrap();
    assert_eq!(text(&app, SET_TO).await, "4 with variables 3");
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_serving_revision_is_refused_even_if_its_variables_changed() {
    let app = boot().await;
    changed_variables(&app).await;
    for variables in [Variables::Current, Variables::Original] {
        assert_eq!(
            roll_back_with(&app, REV_2, variables).await.unwrap_err(),
            Refused::AlreadyServing
        );
    }
    assert_eq!(text(&app, REVISIONS).await, "2");
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_list_says_which_revisions_have_old_variables() {
    let app = boot().await;
    let changed = || async {
        deployments::revisions(app.app_db(), MINE, OWNER, WEB_ENV)
            .await
            .unwrap()
            .unwrap()
            .iter()
            .map(|revision| revision.variables_changed)
            .collect::<Vec<_>>()
    };
    // Never any variables: nothing to choose between.
    assert_eq!(changed().await, [false, false]);

    changed_variables(&app).await;
    assert_eq!(changed().await, [true, true]);

    roll_back_with(&app, REV_1, Variables::Current)
        .await
        .unwrap();
    assert_eq!(changed().await, [false, true, true]);
}

const RESTART: &str = "SELECT coalesce(max(restart_requested_at)::text, '') FROM environments";

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_that_does_not_pass_leaves_the_site_and_can_be_tried_again() {
    let app = boot().await;
    pod(&app, REV_2, "web", "ready").await;
    for _ in 0..2 {
        let rollback = retry(&app).await.expect("it may be tried");
        assert_eq!(
            states(&app).await,
            [
                (2, true, RevisionState::Serving),
                (1, false, RevisionState::Starting)
            ]
        );
        // Not twice at once.
        assert_eq!(retry(&app).await.unwrap_err(), Refused::StillStarting);

        fail(&app, rollback.deployment_id).await;
        assert_eq!(
            states(&app).await,
            [
                (2, true, RevisionState::Serving),
                (1, false, RevisionState::NotStarted)
            ]
        );
    }
    // Each check has pods of its own, so the site's need no restart.
    assert_eq!(text(&app, RESTART).await, "");
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_checks_pod_is_not_serving() {
    let app = boot().await;
    let rollback = retry(&app).await.unwrap();
    pod(&app, REV_1, "web", "ready").await;
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE replicas SET checking_deployment_id = '{}'",
            rollback.deployment_id
        ))
        .await
        .unwrap();
    assert_eq!(states(&app).await[1], (1, false, RevisionState::Starting));
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_revision_being_checked_is_not_started_twice_even_if_it_is_also_serving() {
    // A pod left from when it was last current.
    let app = boot().await;
    pod(&app, REV_1, "web", "ready").await;
    retry(&app).await.unwrap();
    assert_eq!(states(&app).await[1], (1, false, RevisionState::Serving));
    assert_eq!(retry(&app).await.unwrap_err(), Refused::StillStarting);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_replaces_what_is_being_checked() {
    let app = boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE deployments SET revision_id = '{REV_2}' WHERE id = '{RELEASING}';
             UPDATE environments SET checking_deployment_id = '{RELEASING}' WHERE id = '{WEB_ENV}'"
        ))
        .await
        .unwrap();

    let rollback = retry(&app).await.unwrap();
    assert_eq!(rollback.superseded, 3);
    assert_eq!(status_of(&app, RELEASING).await, "cancelled");
    assert_eq!(
        text(
            &app,
            &format!(
                "SELECT checking_deployment_id::text FROM environments WHERE id = '{WEB_ENV}'"
            )
        )
        .await,
        rollback.deployment_id.to_string()
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn with_nothing_running_a_rollback_is_switched_to_at_once() {
    let app = boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE environments SET active_revision_id = NULL, status = 'failed' WHERE id = '{WEB_ENV}'"
        ))
        .await
        .unwrap();
    retry(&app).await.unwrap();
    assert_eq!(
        text(&app, &format!("SELECT concat_ws(' ', active_revision_id, status, checking_deployment_id) FROM environments WHERE id = '{WEB_ENV}'")).await,
        format!("{REV_1} deploying")
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn one_that_failed_after_the_switch_is_tried_again_with_new_pods() {
    let app = boot().await;
    // The revision rolled back from, still answering requests.
    pod(&app, REV_2, "web", "ready").await;
    failed_after_switching(&app).await;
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
        failed_after_switching(&app).await;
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
    failed_after_switching(&app).await;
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
    failed_after_switching(&app).await;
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
        deployments::roll_back(
            app.app_db(),
            MINE,
            OWNER,
            WEB_ENV,
            to(REV_2, Variables::Current),
            None
        )
        .await
        .unwrap()
        .unwrap_err(),
        Refused::AlreadyServing
    );
    assert_eq!(
        deployments::roll_back(
            app.app_db(),
            MINE,
            OWNER,
            WEB_ENV,
            to(OTHER_REV, Variables::Current),
            None
        )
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

const STOPPED: Uuid = Uuid::from_u128(0x404);
const NEW_REV: Uuid = Uuid::from_u128(0x304);

/// A build of new code, stopped because revision 2, which is live, did not work on the
/// data it changed. Nothing else is under way.
async fn stopped() -> TestApp {
    let app = boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "DELETE FROM deployments;
             WITH artifact AS (
                 INSERT INTO artifacts (workspace_id, project_id, image_ref, image_digest)
                 VALUES ('{MINE}', '{WEB}', 'r/web@{d2}', '{d2}') RETURNING id
             )
             INSERT INTO revisions (id, workspace_id, environment_id, artifact_id, runtime_profile_id, version)
                 SELECT '{NEW_REV}', '{MINE}', '{WEB_ENV}', artifact.id, r.runtime_profile_id, 3
                 FROM artifact, revisions r WHERE r.id = '{REV_2}';
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, source_message, framework, revision_id, failure_reason, started_at, finished_at, previous_revision_id, breaks_previous)
                 VALUES ('{STOPPED}', '{MINE}', '{WEB_ENV}', 'push', 'failed', 'main', 'Rename orders', 'nextjs', '{NEW_REV}', 'It breaks revision 2', now(), now(), '{REV_2}', true)",
            d2 = digest(2),
        ))
        .await
        .unwrap();
    app
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_rollback_confirmed_over_something_else_changes_nothing() {
    let app = boot().await;
    let over = |shown: Option<Uuid>| {
        deployments::roll_back(
            app.app_db(),
            MINE,
            OWNER,
            WEB_ENV,
            Rollback {
                replacing: Replacing::Shown(shown),
                ..to(REV_1, Variables::Current)
            },
            None,
        )
    };
    for wrong in [None, Some(REV_1), Some(OTHER_REV)] {
        assert_eq!(over(wrong).await.unwrap(), Err(Refused::MovedOn));
    }
    assert_eq!(status_of(&app, QUEUED).await, "queued");

    let queued = over(Some(REV_2)).await.unwrap().unwrap();
    assert!(!queued.at_once, "it is checked first");
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_list_says_how_each_release_went_and_which_still_breaks_what_is_live() {
    let app = stopped().await;
    let list = || async {
        deployments::revisions(app.app_db(), MINE, OWNER, WEB_ENV)
            .await
            .unwrap()
            .unwrap()
    };
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE deployments SET failure_kind = 'previous',
                    artifact_id = (SELECT artifact_id FROM revisions WHERE id = '{NEW_REV}');
             UPDATE artifacts SET created_at = now() - interval '1 day' WHERE image_digest = '{}'",
            digest(1)
        ))
        .await
        .unwrap();
    let found = list().await;
    let newest = &found[0];
    assert_eq!((newest.version, newest.blocked), (3, true));
    assert_eq!(newest.message, "Rename orders");
    let last = newest.last.as_ref().unwrap();
    assert_eq!(last.deployment_id, STOPPED);
    assert_eq!(last.status, "failed");
    assert_eq!(last.failure_kind.as_deref(), Some("previous"));
    // Two revisions of the same code are as old as each other.
    assert!(newest.built_at > found[1].built_at);
    assert_eq!(found[1].built_at, found[2].built_at);
    assert!(found[1].last.is_none() && !found[1].blocked);

    // Once other code is live, that is not what it was stopped for.
    let other = Uuid::from_u128(0x305);
    app.owner()
        .execute_unprepared(&format!(
            "WITH artifact AS (
                 INSERT INTO artifacts (workspace_id, project_id, image_ref, image_digest)
                 VALUES ('{MINE}', '{WEB}', 'r/web@{d3}', '{d3}') RETURNING id
             )
             INSERT INTO revisions (id, workspace_id, environment_id, artifact_id, runtime_profile_id, version)
                 SELECT '{other}', '{MINE}', '{WEB_ENV}', artifact.id, r.runtime_profile_id, 4
                 FROM artifact, revisions r WHERE r.id = '{REV_2}';
             UPDATE environments SET active_revision_id = '{other}' WHERE id = '{WEB_ENV}'",
            d3 = digest(3)
        ))
        .await
        .unwrap();
    let found = list().await;
    assert_eq!((found[0].version, found[0].current), (4, true));
    assert_eq!((found[1].version, found[1].blocked), (3, false));
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_current_revision_is_listed_however_old_it_is() {
    let app = boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO revisions (workspace_id, environment_id, artifact_id, runtime_profile_id, version)
             SELECT workspace_id, environment_id, artifact_id, runtime_profile_id, n
             FROM revisions, generate_series(3, 60) AS n WHERE id = '{REV_2}'"
        ))
        .await
        .unwrap();
    let found = deployments::revisions(app.app_db(), MINE, OWNER, WEB_ENV)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(found.len(), 51);
    assert!(found[50].current && found[50].version == 2);
}

async fn release_anyway(app: &TestApp, actor: Uuid) -> Result<deployments::Queued, Refused> {
    deployments::release_anyway(app.app_db(), MINE, actor, STOPPED, None)
        .await
        .unwrap()
}

async fn offered(app: &TestApp) -> bool {
    deployments::detail(app.app_db(), MINE, OWNER, STOPPED)
        .await
        .unwrap()
        .unwrap()
        .can_release_anyway
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_stopped_release_can_be_released_anyway_once_and_says_by_whom() {
    let app = stopped().await;
    assert!(offered(&app).await);
    assert!(matches!(
        release_anyway(&app, OBSERVER).await,
        Err(Refused::Forbidden(_))
    ));

    let queued = release_anyway(&app, OWNER).await.unwrap();
    // Checked first, like any release. Nothing has moved.
    assert_eq!(
        text(
            &app,
            &format!(
                "SELECT concat_ws(' ', d.status, d.trigger, d.source_message, d.framework,
                                  d.revision_id = '{NEW_REV}', d.switched_at IS NULL,
                                  d.released_anyway_by_user_id = '{OWNER}',
                                  e.checking_deployment_id = d.id,
                                  e.active_revision_id = '{REV_2}')
                 FROM deployments d JOIN environments e ON e.id = d.environment_id
                 WHERE d.id = '{}'",
                queued.deployment_id
            )
        )
        .await,
        "releasing manual Rename orders nextjs t t t t t"
    );
    assert_eq!(
        text(
            &app,
            &format!(
                "SELECT actor_user_id::text FROM audit_log_entries
                 WHERE subject_id = '{}' AND after::text LIKE '%releasedAnyway%'",
                queued.deployment_id
            )
        )
        .await,
        OWNER.to_string()
    );

    // Once, and even after that one fails.
    for _ in 0..2 {
        assert!(!offered(&app).await);
        assert_eq!(release_anyway(&app, OWNER).await, Err(Refused::OutOfDate));
        fail(&app, queued.deployment_id).await;
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_stopped_release_cannot_be_released_over_anything_newer() {
    for (why, change) in [
        (
            "it failed for another reason",
            "UPDATE deployments SET breaks_previous = false".to_owned(),
        ),
        (
            "there is a newer deploy",
            format!(
                "INSERT INTO deployments (workspace_id, environment_id, trigger, source_branch, queued_at)
                 VALUES ('{MINE}', '{WEB_ENV}', 'push', 'main', now() + interval '1 second')"
            ),
        ),
        (
            "a rollback is being checked",
            format!(
                "INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, started_at, revision_id)
                 VALUES ('{MINE}', '{WEB_ENV}', 'rollback', 'releasing', 'main', now(), '{REV_1}')"
            ),
        ),
        (
            "other code is live",
            format!("UPDATE environments SET active_revision_id = '{NEW_REV}' WHERE id = '{WEB_ENV}'"),
        ),
    ] {
        let app = stopped().await;
        app.owner().execute_unprepared(&change).await.unwrap();
        assert!(!offered(&app).await, "{why}");
        assert_eq!(
            release_anyway(&app, OWNER).await,
            Err(Refused::OutOfDate),
            "{why}"
        );
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn releasing_anyway_uses_the_newest_variables() {
    let app = stopped().await;
    // Replaced since, and what is live has been moved to them.
    app.owner()
        .execute_unprepared(&format!(
            "WITH saved AS (
                 INSERT INTO secret_bundles (workspace_id, environment_id, version, encrypted_values, key_count)
                 VALUES ('{MINE}', '{WEB_ENV}', 1, decode(repeat('00', 28), 'hex'), 1) RETURNING id
             ), live AS (
                 INSERT INTO revisions (workspace_id, environment_id, artifact_id, runtime_profile_id, secret_bundle_id, version)
                 SELECT r.workspace_id, r.environment_id, r.artifact_id, r.runtime_profile_id, saved.id, 4
                 FROM saved, revisions r WHERE r.id = '{REV_2}' RETURNING id
             )
             UPDATE environments SET active_revision_id = live.id FROM live WHERE environments.id = '{WEB_ENV}'"
        ))
        .await
        .unwrap();

    let queued = release_anyway(&app, OWNER).await.unwrap();
    assert_eq!(
        text(
            &app,
            &format!(
                "SELECT concat_ws(' ', b.version, r.artifact_id = built.artifact_id)
                 FROM deployments d
                 JOIN revisions r ON r.id = d.revision_id
                 JOIN secret_bundles b ON b.id = r.secret_bundle_id
                 JOIN revisions built ON built.id = '{NEW_REV}'
                 WHERE d.id = '{}'",
                queued.deployment_id
            )
        )
        .await,
        "1 t"
    );
}
