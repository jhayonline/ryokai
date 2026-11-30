//! The deployment list and a deployment's page, rendered from the database.

mod support;

use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use serde_json::json;
use support::{Req, TestApp};

const PASSWORD: &str = "a long enough passphrase";
const WEB: Uuid = Uuid::from_u128(0x100);
const API: Uuid = Uuid::from_u128(0x101);
const WEB_ENV: Uuid = Uuid::from_u128(0x200);
const API_ENV: Uuid = Uuid::from_u128(0x201);
const LIVE: Uuid = Uuid::from_u128(0x400);
const FAILED: Uuid = Uuid::from_u128(0x401);
const QUEUED: Uuid = Uuid::from_u128(0x402);
const API_DEPLOY: Uuid = Uuid::from_u128(0x403);

async fn sign_up(app: &TestApp, email: &str, workspace: &str) -> Req {
    let response = app
        .post_json(
            "/api/auth/sign-up",
            json!({ "name": "Ama", "email": email, "workspaceName": workspace, "password": PASSWORD }),
            &Req::browser().client_ip(email),
        )
        .await;
    assert_eq!(response.status(), 201, "{}", response.text());
    Req::browser().cookie(
        "ryokai_access",
        &response.cookie_value("ryokai_access").unwrap(),
    )
}

async fn seed(app: &TestApp) {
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
    let digest = format!("sha256:{}", "e".repeat(64));
    let commit = "a".repeat(40);
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO projects (id, workspace_id, name, slug) VALUES
                 ('{WEB}', '{workspace}', 'web', 'web'), ('{API}', '{workspace}', 'api', 'api');
             INSERT INTO git_sources (project_id, workspace_id, provider, installation_id, repository_id, repository_full_name, default_branch)
                 VALUES ('{WEB}', '{workspace}', 'github', '100', '7', 'ama/web', 'main');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{WEB_ENV}', '{WEB}', '{workspace}', 'production', 'production', 'main', '', 'accra-1'),
                        ('{API_ENV}', '{API}', '{workspace}', 'production', 'production', 'main', '', 'accra-1');
             INSERT INTO artifacts (id, workspace_id, project_id, image_ref, image_digest, source_commit)
                 VALUES ('{LIVE}', '{workspace}', '{WEB}', 'r/web@{digest}', '{digest}', '{commit}');
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, source_commit,
                                      source_message, framework, artifact_id, queued_at, started_at,
                                      build_started_at, build_finished_at, finished_at)
                 VALUES ('{LIVE}', '{workspace}', '{WEB_ENV}', 'push', 'live', 'main', '{commit}', 'Ship the hero', 'nextjs',
                         '{LIVE}', now() - interval '10 minutes', now() - interval '9 minutes',
                         now() - interval '9 minutes', now() - interval '7 minutes', now() - interval '6 minutes');
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, source_commit,
                                      source_message, failure_reason, failure_kind, queued_at, started_at, build_started_at, build_finished_at, finished_at)
                 VALUES ('{FAILED}', '{workspace}', '{WEB_ENV}', 'push', 'failed', 'main', '{commit}', 'Break the build',
                         -- A build that fails has a time it finished, as one that works does.
                         'The build command exited with status 1.', 'building', now() - interval '5 minutes',
                         now() - interval '5 minutes', now() - interval '4 minutes', now() - interval '3 minutes',
                         now() - interval '3 minutes');
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, source_branch, queued_at)
                 VALUES ('{QUEUED}', '{workspace}', '{WEB_ENV}', 'manual', 'main', now() - interval '1 minute'),
                        ('{API_DEPLOY}', '{workspace}', '{API_ENV}', 'manual', 'main', now());
             INSERT INTO deployment_log_lines (workspace_id, deployment_id, sequence, stream, message) VALUES
                 ('{workspace}', '{LIVE}', 0, 'platform', 'Reading ama/web on main'),
                 ('{workspace}', '{LIVE}', 1, 'stdout', '$ npm run build'),
                 ('{workspace}', '{LIVE}', 2, 'stderr', 'warn: a deprecated option');"
        ))
        .await
        .unwrap();
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_list_shows_real_deployments_and_filters_by_project() {
    let app = TestApp::boot_with_valkey().await;
    let ama = sign_up(&app, "ama@example.com", "Ama Studio").await;
    seed(&app).await;

    let html = app
        .get_as("/ama-studio/deployments", &ama)
        .await
        .text()
        .to_owned();
    for expected in [
        "Ship the hero",
        "Break the build",
        "The build command exited with status 1.",
        "main · aaaaaaa",
        "api",
    ] {
        assert!(html.contains(expected), "missing {expected:?}");
    }
    for fixture in ["payments-api", "storefront", "Refresh quickstart"] {
        assert!(
            !html.contains(fixture),
            "fixture {fixture:?} is still there"
        );
    }
    assert!(html.contains(&format!("/ama-studio/deployments/{LIVE}")));

    let api_only = app
        .get_as("/ama-studio/deployments?project=api", &ama)
        .await
        .text()
        .to_owned();
    assert!(api_only.contains(&format!("/ama-studio/deployments/{API_DEPLOY}")));
    assert!(!api_only.contains("Ship the hero"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_list_says_what_happened_and_only_the_cause() {
    let app = TestApp::boot_with_valkey().await;
    let ama = sign_up(&app, "ama@example.com", "Ama Studio").await;
    seed(&app).await;
    let recorded = "Revision 3 did not start, so the environment was not switched to it. It is still set to revision 2. Cause: not ready within 300 seconds";
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE deployments SET failure_kind = 'checking', trigger = 'rollback',
                    failure_reason = '{recorded}' WHERE id = '{FAILED}';
             UPDATE deployments SET status = 'failed', failure_kind = 'superseded',
                    failure_reason = 'Superseded by a newer release.' WHERE id = '{QUEUED}'"
        ))
        .await
        .unwrap();

    for path in [
        "/ama-studio/deployments",
        "/ama-studio/projects/web/deployments",
    ] {
        let html = app.get_as(path, &ama).await.text().to_owned();
        // Not the data the page was made from, which follows it.
        let shown = html.split("<script").next().unwrap().to_owned()
            + html
                .split("</script>")
                .skip(1)
                .map(|part| part.split("<script").next().unwrap_or_default())
                .collect::<String>()
                .as_str();
        for expected in [
            ">Failed its check<",
            "The app was not ready within 300 seconds.",
            ">Went live<",
            ">Replaced by a newer release<",
            "Version change",
            "Pushed",
        ] {
            assert!(shown.contains(expected), "{path}: missing {expected:?}");
        }
        for jargon in [
            "environment was not switched",
            "Superseded",
            ">failed<",
            ">live<",
        ] {
            assert!(!shown.contains(jargon), "{path}: {jargon:?} is shown");
        }
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_failed_preview_says_the_live_version_did_not_change() {
    let app = TestApp::boot_with_valkey().await;
    let ama = sign_up(&app, "ama@example.com", "Ama Studio").await;
    seed(&app).await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 SELECT '{API_DEPLOY}', project_id, workspace_id, 'pr-7', 'preview', 'fix', '', region
                 FROM environments WHERE id = '{WEB_ENV}';
             UPDATE deployments SET environment_id = '{API_DEPLOY}' WHERE id = '{FAILED}'"
        ))
        .await
        .unwrap();
    let html = app
        .get_as(&format!("/ama-studio/deployments/{FAILED}"), &ama)
        .await
        .text()
        .to_owned();
    for expected in [
        "It did not change your live version.",
        "Build failed",
        "The build command exited with status 1.",
        "push it to the pull request",
        "Open project",
        "Nothing was logged.",
    ] {
        assert!(html.contains(expected), "missing {expected:?}");
    }
    assert!(
        !html.contains("Deploy latest commit"),
        "that would deploy production"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_live_deployment_shows_every_stage_done_and_its_log() {
    let app = TestApp::boot_with_valkey().await;
    let ama = sign_up(&app, "ama@example.com", "Ama Studio").await;
    seed(&app).await;

    let html = app
        .get_as(&format!("/ama-studio/deployments/{LIVE}"), &ama)
        .await
        .text()
        .to_owned();
    for expected in [
        ">web</a>",
        " / production",
        "ama/web",
        "aaaaaaaaaaaa",
        "Ship the hero",
        "nextjs",
        &format!("sha256:{}", "e".repeat(64)),
        "Copy the image digest",
        "Reading ama/web on main",
        "$ npm run build",
        "warn: a deprecated option",
        "3 lines",
        // Line numbers in the log, and a node per stage.
        "terminal__number",
        "stage stage--done",
    ] {
        assert!(html.contains(expected), "missing {expected:?}");
    }
    assert_eq!(
        html.matches("(done)").count(),
        6,
        "queued through live are all done"
    );
    let first = html.find("Reading ama/web on main").unwrap();
    let last = html.find("warn: a deprecated option").unwrap();
    assert!(first < last, "lines are in order");
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_failed_deployment_says_where_and_why() {
    let app = TestApp::boot_with_valkey().await;
    let ama = sign_up(&app, "ama@example.com", "Ama Studio").await;
    seed(&app).await;

    let html = app
        .get_as(&format!("/ama-studio/deployments/{FAILED}"), &ama)
        .await
        .text()
        .to_owned();
    assert!(html.contains("The build command exited with status 1."));
    assert_eq!(html.matches("(failed)").count(), 1);
    let failed_at = html.find("(failed)").unwrap();
    let building = html[..failed_at]
        .rfind(">building<")
        .expect("the failed stage is building");
    assert!(
        failed_at - building < 200,
        "the failure is marked on the building stage"
    );
    assert_eq!(
        html.matches("(done)").count(),
        2,
        "queued and detecting finished"
    );
    // What it means, then why, then what to do.
    let place = |text: &str| {
        html.find(text)
            .unwrap_or_else(|| panic!("the page does not say {text:?}"))
    };
    assert!(place("Nothing is live.") < place("What went wrong"));
    assert!(place("What went wrong") < place("What to do next"));
    assert!(place("What to do next") < place("Deploy latest commit"));
    assert!(html.contains("Build failed"));

    // One from before that was recorded shows no stage rather than a guess.
    app.owner()
        .execute_unprepared(&format!(
            "UPDATE deployments SET failure_kind = NULL WHERE id = '{FAILED}'"
        ))
        .await
        .unwrap();
    let html = app
        .get_as(&format!("/ama-studio/deployments/{FAILED}"), &ama)
        .await
        .text()
        .to_owned();
    assert!(html.contains("The build command exited with status 1."));
    assert!(!html.contains("(failed)") && !html.contains("stage__node"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_queued_deployment_waits_and_another_workspace_sees_nothing() {
    let app = TestApp::boot_with_valkey().await;
    let ama = sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    seed(&app).await;

    let html = app
        .get_as(&format!("/ama-studio/deployments/{QUEUED}"), &ama)
        .await
        .text()
        .to_owned();
    assert_eq!(html.matches("(current)").count(), 1);
    assert!(html.contains("resolved when the build starts"));
    assert!(html.contains("Nothing has been logged yet."));

    let theirs = app
        .get_as(&format!("/kojo-labs/deployments/{QUEUED}"), &kojo)
        .await
        .text()
        .to_owned();
    assert!(theirs.contains("This deployment is not available."));
    assert!(!theirs.contains("Ship the hero"));

    let stream = app
        .post_form(
            "/_fn/watch-build",
            &[("workspace", "ama-studio"), ("id", &QUEUED.to_string())],
            &ama,
            false,
        )
        .await;
    let url: Option<String> = serde_json::from_str(stream.text()).unwrap();
    assert!(
        url.unwrap()
            .contains(&format!("/v1/builds/{QUEUED}/log?token=v1."))
    );
    let refused = app
        .post_form(
            "/_fn/watch-build",
            &[("workspace", "kojo-labs"), ("id", &QUEUED.to_string())],
            &kojo,
            false,
        )
        .await;
    assert_eq!(
        serde_json::from_str::<Option<String>>(refused.text()).unwrap(),
        None
    );
}
