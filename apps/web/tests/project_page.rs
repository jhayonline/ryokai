//! The real project page: header, picture, copy button, revisions, builds, and the
//! actions on them, rendered from the database.

mod support;

use axum::{Router, routing::get};
use ryokai_web_ui::{backend::integrations::storage::Storage, ui::auth::actions::FormState};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use serde_json::json;
use support::{Req, TestApp};

const PASSWORD: &str = "a long enough passphrase";
const WEB: Uuid = Uuid::from_u128(0x100);
const WEB_ENV: Uuid = Uuid::from_u128(0x200);
const REV_1: Uuid = Uuid::from_u128(0x301);
const REV_2: Uuid = Uuid::from_u128(0x302);
const PICTURE: Uuid = Uuid::from_u128(0x500);
/// A real 1×1 WebP, so the test can tell the picture bytes went through untouched.
const WEBP: &[u8] = b"RIFF\x1a\x00\x00\x00WEBPVP8L\x0d\x00\x00\x00\x2f\x00\x00\x00\x10\x07\x10\x11\x11\x88\x88\xfe\x07\x00";

struct Person {
    access: String,
}

impl Person {
    async fn sign_up(app: &TestApp, email: &str, workspace: &str) -> Self {
        let response = app
            .post_json(
                "/api/auth/sign-up",
                json!({ "name": "Ama", "email": email, "workspaceName": workspace, "password": PASSWORD }),
                &Req::browser().client_ip(email),
            )
            .await;
        assert_eq!(response.status(), 201, "{}", response.text());
        Self {
            access: response.cookie_value("ryokai_access").unwrap(),
        }
    }

    fn req(&self) -> Req {
        Req::browser().cookie("ryokai_access", &self.access)
    }
}

async fn workspace_id(app: &TestApp, slug: &str) -> Uuid {
    app.owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!("SELECT id FROM workspaces WHERE slug = '{slug}'"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "id")
        .unwrap()
}

/// `web`, live at `web-ama.ryokai.test`, serving revision 2 of 2, with two builds.
async fn seed(app: &TestApp, workspace: Uuid, with_picture: bool) {
    let digest = |n: u8| format!("sha256:{}", format!("{n:x}").repeat(64));
    let commit = |c: char| c.to_string().repeat(40);
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO projects (id, workspace_id, name, slug) VALUES ('{WEB}', '{workspace}', 'web', 'web');
             INSERT INTO git_sources (project_id, workspace_id, provider, installation_id, repository_id, repository_full_name, default_branch)
                 VALUES ('{WEB}', '{workspace}', 'github', '100', '7', 'ama/web', 'main');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region, hostname, status)
                 VALUES ('{WEB_ENV}', '{WEB}', '{workspace}', 'production', 'production', 'main', '', 'accra-1', 'web-ama.ryokai.test', 'running');
             WITH profile AS (
                 INSERT INTO runtime_profiles (workspace_id, health_check_path) VALUES ('{workspace}', '/') RETURNING id
             ), artifact AS (
                 INSERT INTO artifacts (workspace_id, project_id, image_ref, image_digest, source_commit)
                 VALUES ('{workspace}', '{WEB}', 'r/web@{d1}', '{d1}', '{c1}') RETURNING id
             )
             INSERT INTO revisions (id, workspace_id, environment_id, artifact_id, runtime_profile_id, version)
                 SELECT v.id, '{workspace}', '{WEB_ENV}', (SELECT id FROM artifact), (SELECT id FROM profile), v.version
                 FROM (VALUES ('{REV_1}'::uuid, 1), ('{REV_2}'::uuid, 2)) AS v(id, version);
             UPDATE environments SET active_revision_id = '{REV_2}' WHERE id = '{WEB_ENV}';
             INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, source_commit,
                                      source_message, framework, started_at, finished_at)
                 VALUES ('{workspace}', '{WEB_ENV}', 'push', 'live', 'main', '{c1}', 'Ship the hero', 'nextjs', now(), now());
             UPDATE deployments d SET revision_id = r.id, artifact_id = r.artifact_id
                 FROM revisions r WHERE r.id = '{REV_2}';",
            d1 = digest(1),
            c1 = commit('a'),
        ))
        .await
        .unwrap();
    if with_picture {
        app.owner()
            .execute_unprepared(&format!(
                "INSERT INTO site_previews (id, workspace_id, environment_id, status, object_key, width, height, captured_at)
                 VALUES ('{PICTURE}', '{workspace}', '{WEB_ENV}', 'captured', 'previews/{WEB_ENV}/{PICTURE}.webp', 640, 400, now())"
            ))
            .await
            .unwrap();
    }
}

async fn fake_storage() -> Storage {
    let app = Router::new().route(
        "/ryokai/previews/{environment}/{file}",
        get(|| async { ([("content-type", "image/webp")], WEBP) }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    Storage::new(&address, "ryokai", "us-east-1", "key", "secret").unwrap()
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_header_shows_the_real_project_and_its_picture() {
    let app = TestApp::boot_with_valkey().await;
    app.use_storage(fake_storage().await);
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    seed(&app, workspace_id(&app, "ama-studio").await, true).await;

    let page = app.get_as("/ama-studio/projects/web", &ama.req()).await;
    assert_eq!(page.status(), 200, "{}", page.text());
    let html = page.text();
    for expected in [
        "web-ama.ryokai.test",
        "Copy the address",
        "Visit site",
        "Deploys from",
        "ama/web",
        "Last went live",
        "Live version",
        "Latest deploy",
        "Revision 2",
        "serving",
        "Roll back",
        "Ship the hero",
        &format!("/ama-studio/projects/web/preview.webp?v={PICTURE}"),
    ] {
        assert!(html.contains(expected), "missing {expected:?}");
    }
    // The tabs, each its own address.
    for tab in ["", "/deployments", "/logs", "/settings"] {
        assert!(
            html.contains(&format!("href=\"/ama-studio/projects/web{tab}\"")),
            "tab {tab:?}"
        );
    }
    let logs = app
        .get_as("/ama-studio/projects/web/logs", &ama.req())
        .await;
    assert!(logs.text().contains("Start watching"));
    let deployments = app
        .get_as("/ama-studio/projects/web/deployments", &ama.req())
        .await;
    assert!(deployments.text().contains("Ship the hero"));
    assert!(deployments.text().contains("day-group"));
    for fixture in [
        "Storefront",
        "northstar",
        "storefront.ryokai.app",
        "STRIPE_SECRET_KEY",
        "Keep this service awake",
    ] {
        assert!(
            !html.contains(fixture),
            "fixture {fixture:?} is still on the page"
        );
    }

    let listed = app.get_as("/ama-studio/projects", &ama.req()).await;
    assert!(
        listed.text().contains(&format!("preview.webp?v={PICTURE}")),
        "the list shows the thumbnail"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_picture_is_served_to_members_only() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    seed(&app, workspace_id(&app, "ama-studio").await, true).await;
    let path = "/ama-studio/projects/web/preview.webp";

    assert_eq!(
        app.get_as(path, &ama.req()).await.status(),
        404,
        "no storage configured"
    );
    app.use_storage(fake_storage().await);

    let served = app.get_as(path, &ama.req()).await;
    assert_eq!(served.status(), 200);
    assert_eq!(served.headers()["content-type"], "image/webp");
    assert!(
        served.headers()["cache-control"]
            .to_str()
            .unwrap()
            .contains("immutable")
    );
    // The harness keeps bodies as text, so compare what survives that: the length
    // the server sent and the WebP signature.
    assert_eq!(
        served.headers()["content-length"],
        WEBP.len().to_string().as_str()
    );
    assert!(served.text().starts_with("RIFF") && served.text()[8..12] == *"WEBP");

    assert_eq!(
        app.get_as(path, &kojo.req()).await.status(),
        404,
        "another workspace"
    );
    assert_eq!(app.get(path).await.status(), 404, "signed out");
    assert_eq!(
        app.get_as("/ama-studio/projects/missing/preview.webp", &ama.req())
            .await
            .status(),
        404
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn without_a_picture_the_card_draws_its_fallback_and_says_why() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let workspace = workspace_id(&app, "ama-studio").await;
    seed(&app, workspace, false).await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO site_previews (workspace_id, environment_id, status, failure_reason)
             VALUES ('{workspace}', '{WEB_ENV}', 'failed', 'The site answered 503')"
        ))
        .await
        .unwrap();

    let html = app
        .get_as("/ama-studio/projects/web", &ama.req())
        .await
        .text()
        .to_owned();
    assert!(html.contains("linear-gradient"), "the fallback is drawn");
    assert!(!html.contains("preview.webp"));
    assert!(
        html.contains("The site answered 503"),
        "the reason is shown"
    );
    assert!(html.contains("Take a new picture"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn deploy_roll_back_and_retake_answer_in_words() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    seed(&app, workspace_id(&app, "ama-studio").await, false).await;
    let submit = |function: &'static str, fields: Vec<(&'static str, String)>| {
        let app = &app;
        let req = ama.req();
        async move {
            let fields: Vec<(&str, &str)> = fields.iter().map(|(k, v)| (*k, v.as_str())).collect();
            let response = app
                .post_form(&format!("/_fn/{function}"), &fields, &req, false)
                .await;
            assert_eq!(response.status(), 200, "{function}: {}", response.text());
            serde_json::from_str::<FormState>(response.text()).unwrap()
        }
    };
    let env = WEB_ENV.to_string();

    let deployed = submit(
        "deploy-environment",
        vec![
            ("workspace", "ama-studio".into()),
            ("environment_id", env.clone()),
        ],
    )
    .await;
    assert!(deployed.notice.unwrap().starts_with("Deploying"));

    let serving = submit(
        "roll-back",
        vec![
            ("workspace", "ama-studio".into()),
            ("environment_id", env.clone()),
            ("revision_id", REV_2.to_string()),
            ("shown", REV_2.to_string()),
        ],
    )
    .await;
    assert_eq!(
        serving.problem("").as_deref(),
        Some("That revision is already serving.")
    );
    // Opening the confirmation does nothing: the form that does is inside it, and says
    // what it does, to which version, and that data is not brought back.
    let html = app
        .get_as("/ama-studio/projects/web", &ama.req())
        .await
        .text()
        .to_owned();
    let opens = html.find("name=\"change-version\"").unwrap();
    // Near the top, a way down to the versions.
    let shortcut = html.find("href=\"#versions\"").unwrap();
    assert!(shortcut < html.find("class=\"tabs\"").unwrap());
    assert!(shortcut < html.find("id=\"versions\"").unwrap());
    assert!(html.find("id=\"versions\"").unwrap() < opens);
    let confirm = &html[opens..opens + html[opens..].find("</details>").unwrap()];
    for expected in [
        "Roll back to revision 1?",
        "This brings back code, not data. It won't undo database changes.",
        "Current version",
        "Revision 2",
        "Ship the hero",
        "Last attempt: Went live.",
        "Change to",
        "It uses your current variables.",
        "Cancel",
    ] {
        let escaped = expected.replace('\'', "&#x27;");
        assert!(
            confirm.contains(expected) || confirm.contains(&escaped),
            "missing {expected:?} in {confirm}"
        );
    }
    assert!(confirm.find("</summary>") < confirm.find("<form"));
    assert_eq!(
        html.matches("/_fn/roll-back").count(),
        1,
        "no other way to do it"
    );

    // Nor is it done to something other than what was shown, or without saying what was.
    let rollback_over = |shown: &'static str| {
        submit(
            "roll-back",
            vec![
                ("workspace", "ama-studio".into()),
                ("environment_id", env.clone()),
                ("revision_id", REV_1.to_string()),
                ("shown", shown.into()),
            ],
        )
    };
    assert!(
        rollback_over("")
            .await
            .problem("")
            .unwrap()
            .starts_with("Nothing was changed.")
    );
    let unsaid = app
        .post_form(
            "/_fn/roll-back",
            &[
                ("workspace", "ama-studio"),
                ("environment_id", &env),
                ("revision_id", &REV_1.to_string()),
            ],
            &ama.req(),
            false,
        )
        .await;
    assert_ne!(unsaid.status(), 200);

    let rolled = submit(
        "roll-back",
        vec![
            ("workspace", "ama-studio".into()),
            ("environment_id", env.clone()),
            ("revision_id", REV_1.to_string()),
            ("shown", REV_2.to_string()),
        ],
    )
    .await;
    assert_eq!(
        rolled.notice.as_deref(),
        Some("Revision 1 is being checked. Your site switches to it if it passes.")
    );

    // While it starts there is no button; once it has failed, there is.
    let page = || async {
        app.get_as("/ama-studio/projects/web", &ama.req())
            .await
            .text()
            .to_owned()
    };
    let retry = || {
        submit(
            "roll-back",
            vec![
                ("workspace", "ama-studio".into()),
                ("environment_id", env.clone()),
                ("revision_id", REV_1.to_string()),
                ("shown", REV_2.to_string()),
            ],
        )
    };
    let html = page().await;
    assert!(html.contains(">starting<") && !html.contains("Try again"));
    assert!(
        retry()
            .await
            .problem("")
            .unwrap()
            .starts_with("That revision is still starting.")
    );
    app.owner()
        .execute_unprepared(
            "UPDATE environments SET checking_deployment_id = NULL;
             UPDATE deployments SET status = 'failed', failure_reason = 'It did not start'
                 WHERE trigger = 'rollback'",
        )
        .await
        .unwrap();
    let html = page().await;
    assert!(html.contains(">not started<") && html.contains("Try again"));
    assert!(retry().await.notice.unwrap().contains("is being checked"));

    // It passes, and the release step switches to it.
    app.owner()
        .execute_unprepared(
            "UPDATE deployments SET switched_at = now()
                 WHERE id IN (SELECT checking_deployment_id FROM environments);
             UPDATE environments e
                 SET active_revision_id = d.revision_id, checking_deployment_id = NULL
                 FROM deployments d WHERE d.id = e.checking_deployment_id",
        )
        .await
        .unwrap();

    // Once the variables change there are two ways to do it, and a warning.
    assert!(!page().await.contains("Which variables should it use?"));
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO secret_bundles (workspace_id, environment_id, version, encrypted_values, key_count)
             SELECT workspace_id, id, 1, decode(repeat('00', 28), 'hex'), 1
             FROM environments WHERE id = '{WEB_ENV}'"
        ))
        .await
        .unwrap();
    let html = page().await;
    for expected in [
        "Which variables should it use?",
        "Its old variables",
        // Revision 2 is newer than what is now live, so this is not going back.
        "Switch to revision 2?",
        "replaced because they leaked",
    ] {
        assert!(html.contains(expected), "missing {expected:?}");
    }

    // A choice it does not know is refused, not guessed, and changes nothing.
    let rollback = |variables: &'static str| {
        submit(
            "roll-back",
            vec![
                ("workspace", "ama-studio".into()),
                ("environment_id", env.clone()),
                ("revision_id", REV_2.to_string()),
                ("shown", REV_1.to_string()),
                ("variables", variables.into()),
            ],
        )
    };
    assert!(rollback("oldest").await.notice.is_none());
    assert_eq!(
        rollback("original").await.notice.as_deref(),
        Some("Revision 2 is being checked. Your site switches to it if it passes.")
    );

    let first = submit(
        "retake-picture",
        vec![
            ("workspace", "ama-studio".into()),
            ("environment_id", env.clone()),
        ],
    )
    .await;
    assert!(first.notice.unwrap().starts_with("Taking a new picture"));
    let again = submit(
        "retake-picture",
        vec![("workspace", "ama-studio".into()), ("environment_id", env)],
    )
    .await;
    assert!(again.notice.unwrap().contains("a moment ago"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_observer_sees_the_project_but_not_its_controls() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    seed(&app, workspace_id(&app, "ama-studio").await, false).await;
    let invited = app
        .post_json(
            "/api/workspaces/ama-studio/members",
            json!({ "email": "kojo@example.com", "role": "observer" }),
            &ama.req(),
        )
        .await;
    assert_eq!(invited.status(), 201);

    let html = app
        .get_as("/ama-studio/projects/web", &kojo.req())
        .await
        .text()
        .to_owned();
    assert!(html.contains("web-ama.ryokai.test"));
    assert!(html.contains("Visit site"));
    for control in [
        "Roll back",
        "Change version",
        "Take a new picture",
        "deploy-environment",
    ] {
        assert!(!html.contains(control), "{control} shown to an observer");
    }
}
