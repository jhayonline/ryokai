//! The workspace overview: real counts, a checklist that ticks itself, and nothing
//! from another workspace.

mod support;

use ryokai_web_ui::backend::services::overview;
use sea_orm::{ConnectionTrait, prelude::Uuid};
use serde_json::json;
use support::{Req, TestApp};

const PASSWORD: &str = "a long enough passphrase";
const WEB: Uuid = Uuid::from_u128(0x100);
const API: Uuid = Uuid::from_u128(0x101);
const WEB_ENV: Uuid = Uuid::from_u128(0x200);
const API_ENV: Uuid = Uuid::from_u128(0x201);

async fn sign_up(app: &TestApp, name: &str, email: &str, workspace: &str) -> (Req, Uuid, Uuid) {
    let response = app
        .post_json(
            "/api/auth/sign-up",
            json!({ "name": name, "email": email, "workspaceName": workspace, "password": PASSWORD }),
            &Req::browser().client_ip(email),
        )
        .await;
    assert_eq!(response.status(), 201, "{}", response.text());
    let body = response.json();
    let workspace = Uuid::parse_str(body["workspace"]["id"].as_str().unwrap()).unwrap();
    let user = Uuid::parse_str(body["user"]["id"].as_str().unwrap()).unwrap();
    let req = Req::browser().cookie(
        "ryokai_access",
        &response.cookie_value("ryokai_access").unwrap(),
    );
    (req, workspace, user)
}

/// Two projects: `web` live (with a revision serving) and `api` never deployed.
/// This week: one live deployment, two failed. Older: one failed, which is not counted.
async fn seed(app: &TestApp, workspace: Uuid) {
    let digest = format!("sha256:{}", "e".repeat(64));
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO projects (id, workspace_id, name, slug) VALUES
                 ('{WEB}', '{workspace}', 'web', 'web'), ('{API}', '{workspace}', 'api', 'api');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{WEB_ENV}', '{WEB}', '{workspace}', 'production', 'production', 'main', '', 'accra-1'),
                        ('{API_ENV}', '{API}', '{workspace}', 'production', 'production', 'main', '', 'accra-1');
             WITH profile AS (
                 INSERT INTO runtime_profiles (workspace_id, health_check_path) VALUES ('{workspace}', '/') RETURNING id
             ), artifact AS (
                 INSERT INTO artifacts (workspace_id, project_id, image_ref, image_digest)
                 VALUES ('{workspace}', '{WEB}', 'r/web@{digest}', '{digest}') RETURNING id
             ), revision AS (
                 INSERT INTO revisions (workspace_id, environment_id, artifact_id, runtime_profile_id, version)
                 SELECT '{workspace}', '{WEB_ENV}', (SELECT id FROM artifact), (SELECT id FROM profile), 1
                 RETURNING id
             )
             UPDATE environments SET active_revision_id = (SELECT id FROM revision), status = 'running'
              WHERE id = '{WEB_ENV}';
             INSERT INTO replicas (workspace_id, environment_id, revision_id, pod_uid, namespace, pod_name, process_type, phase, started_at, last_seen_at)
                 SELECT '{workspace}', id, active_revision_id, 'pod', 'ns', 'pod', 'web', 'ready', now(), now()
                 FROM environments WHERE id = '{WEB_ENV}';
             INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, started_at, finished_at, failure_reason, queued_at)
                 VALUES ('{workspace}', '{WEB_ENV}', 'push', 'live', 'main', now(), now(), NULL, now() - interval '1 day'),
                        ('{workspace}', '{API_ENV}', 'push', 'failed', 'main', now(), now(), 'The build failed.', now() - interval '2 days'),
                        ('{workspace}', '{API_ENV}', 'push', 'failed', 'main', now(), now(), 'The build failed.', now() - interval '3 days'),
                        ('{workspace}', '{API_ENV}', 'push', 'failed', 'main', now(), now(), 'The build failed.', now() - interval '20 days');"
        ))
        .await
        .unwrap();
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_checklist_is_real_and_stays_in_its_workspace() {
    let app = TestApp::boot_with_valkey().await;
    let (_, mine, ama) = sign_up(&app, "Ama Mensah", "ama@example.com", "Ama Studio").await;
    let (_, theirs, kojo) = sign_up(&app, "Kojo", "kojo@example.com", "Kojo Labs").await;
    seed(&app, mine).await;

    let summary = overview::summary(app.app_db(), mine, ama)
        .await
        .unwrap()
        .unwrap();
    assert!(summary.has_gone_live);
    assert!(!summary.github_connected && !summary.has_variable && !summary.has_teammate);

    let empty = overview::summary(app.app_db(), theirs, kojo)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(empty, overview::Summary::default());
    // Kojo cannot read Ama's workspace at all.
    assert!(
        overview::summary(app.app_db(), mine, kojo)
            .await
            .unwrap()
            .is_err()
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_page_opens_with_the_apps_and_what_needs_doing() {
    let app = TestApp::boot_with_valkey().await;
    let (req, mine, _) = sign_up(&app, "Ama Mensah", "ama@example.com", "Ama Studio").await;
    seed(&app, mine).await;

    let html = app.get_as("/ama-studio", &req).await.text().to_owned();
    assert!(html.contains(", Ama."), "the greeting uses the first name");
    // The greeting and its globe come first, then whether the apps are working.
    let place = |text: &str| {
        html.find(text)
            .unwrap_or_else(|| panic!("the page does not say {text:?}"))
    };
    assert!(place("overview-hero__globe") < place("1 app needs attention"));
    assert!(place(", Ama.") < place("1 app needs attention"));
    assert!(place("1 app needs attention") < place("1 running, 1 not live"));
    assert!(place("1 running, 1 not live") < place("See what went wrong"));
    assert!(place("See what went wrong") < place("Recent deployments"));
    // `web` has nothing wrong with it. `api` never went live, and that is what is said.
    assert!(html.contains("Revision 1, checked at "));
    assert!(html.contains("Nothing is live."));
    assert!(!html.contains("The change that failed is not live."));
    assert!(html.contains("<title>Overview · Ryokai</title>"));
    assert_eq!(html.matches("<h1").count(), 1);
    // The checklist: going live is done; the rest are still to do.
    assert!(html.contains("Getting started") && html.contains("1 of 2 done"));
    assert!(html.contains("Put a project online") && html.contains("(done)"));
    assert!(html.contains("Connect GitHub") && html.contains("(to do)"));
    // Working alone with no variables is fine, so those two are marked and not counted.
    assert_eq!(html.matches(">Optional</span>").count(), 2);
    // Recent deployments and the project cards come from the same data.
    assert!(html.contains("Recent deployments"));
    assert_eq!(
        html.matches("href=\"/ama-studio/deployments/").count(),
        5,
        "one row per deployment, and the one to fix"
    );
    assert!(html.contains("href=\"/ama-studio/projects/web\""));
    for fixture in ["Storefront", "northstar", "payments-api"] {
        assert!(!html.contains(fixture), "fixture {fixture} is still there");
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_checklist_goes_once_everything_that_is_needed_is_done() {
    let app = TestApp::boot_with_valkey().await;
    let (req, mine, _) = sign_up(&app, "Ama Mensah", "ama@example.com", "Ama Studio").await;
    seed(&app, mine).await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO github_installations (workspace_id, installation_id, account_login, account_type)
             VALUES ('{mine}', '300', 'ama', 'User')"
        ))
        .await
        .unwrap();

    let html = app.get_as("/ama-studio", &req).await.text().to_owned();
    assert!(html.contains("1 app needs attention"));
    assert!(!html.contains("Getting started") && !html.contains("Invite a teammate"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_new_workspace_says_nothing_is_online_and_the_checklist_starts_empty() {
    let app = TestApp::boot_with_valkey().await;
    let (req, _, _) = sign_up(&app, "Kojo", "kojo@example.com", "Kojo Labs").await;
    let html = app.get_as("/kojo-labs", &req).await.text().to_owned();
    assert!(html.contains("Nothing is online yet") && !html.contains("All working"));
    assert!(html.contains("0 of 2 done"));
    assert!(html.contains("No deployments yet") && html.contains("No projects yet"));
}
