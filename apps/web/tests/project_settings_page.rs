//! The project settings page and its server functions, rendered from the database.

mod support;

use ryokai_web_ui::backend::services::secrets;
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use serde_json::json;
use support::{Req, TestApp};

const PASSWORD: &str = "a long enough passphrase";
const WEB: Uuid = Uuid::from_u128(0x100);
const WEB_ENV: Uuid = Uuid::from_u128(0x200);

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

/// Calls a server function and returns its body.
async fn call(app: &TestApp, path: &str, fields: &[(&str, &str)], who: &Req) -> String {
    app.post_form(path, fields, who, false)
        .await
        .text()
        .to_owned()
}

/// A project `web` in Ama's workspace, building `site` from `main`, with one variable
/// whose value must never appear on a page.
async fn seed(app: &TestApp) -> Uuid {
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
    let key = secrets::key_from_env(false).unwrap();
    let sealed = secrets::seal(
        &key,
        &[("API_TOKEN".to_owned(), "tok_live_do_not_show".to_owned())]
            .into_iter()
            .collect(),
    )
    .unwrap();
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO projects (id, workspace_id, name, slug) VALUES ('{WEB}', '{workspace}', 'web', 'web');
             INSERT INTO git_sources (project_id, workspace_id, provider, installation_id, repository_id, repository_full_name, default_branch)
                 VALUES ('{WEB}', '{workspace}', 'github', '100', '7', 'ama/web', 'main');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{WEB_ENV}', '{WEB}', '{workspace}', 'production', 'production', 'main', 'site', 'accra-1');
             INSERT INTO secret_bundles (workspace_id, environment_id, version, encrypted_values, key_count)
                 VALUES ('{workspace}', '{WEB_ENV}', 1, decode('{}', 'hex'), 1);",
            hex::encode(sealed),
        ))
        .await
        .unwrap();
    workspace
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_page_shows_the_build_settings_and_names_but_never_a_value() {
    let app = TestApp::boot_with_valkey().await;
    let ama = sign_up(&app, "ama@example.com", "Ama Studio").await;
    seed(&app).await;

    let html = app
        .get_as("/ama-studio/projects/web/settings", &ama)
        .await
        .text()
        .to_owned();
    for expected in [
        "Build and deploy",
        "/settings\" aria-current=\"page\" class=\"tabs__item\">Settings<",
        "ama/web",
        "value=\"main\"",
        "value=\"site\"",
        "API_TOKEN",
        "Reveal",
        "Add a variable",
    ] {
        assert!(html.contains(expected), "missing {expected:?}");
    }
    assert!(
        !html.contains("tok_live_do_not_show"),
        "a value reached the page"
    );

    let project = app
        .get_as("/ama-studio/projects/web", &ama)
        .await
        .text()
        .to_owned();
    assert!(project.contains("href=\"/ama-studio/projects/web/settings\""));
}

#[tokio::test]
#[serial_test::file_serial]
async fn variables_are_set_revealed_and_removed_through_the_page() {
    let app = TestApp::boot_with_valkey().await;
    let ama = sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    seed(&app).await;
    let env = WEB_ENV.to_string();

    let saved = app
        .post_form(
            "/_fn/set-variable",
            &[
                ("workspace", "ama-studio"),
                ("environment_id", &env),
                ("name", " HELLO "),
                ("value", "world"),
            ],
            &ama,
            false,
        )
        .await;
    assert!(
        saved
            .text()
            .contains("Saved HELLO. It takes effect on the next deploy."),
        "{}",
        saved.text()
    );

    let html = app
        .get_as("/ama-studio/projects/web/settings", &ama)
        .await
        .text()
        .to_owned();
    assert!(html.contains("HELLO") && !html.contains(">world<"));

    let shown: Option<String> = serde_json::from_str(
        &call(
            &app,
            "/_fn/reveal-variable",
            &[
                ("workspace", "ama-studio"),
                ("environment_id", &env),
                ("name", "HELLO"),
            ],
            &ama,
        )
        .await,
    )
    .unwrap();
    assert_eq!(shown.as_deref(), Some("world"));
    let theirs: Option<String> = serde_json::from_str(
        &call(
            &app,
            "/_fn/reveal-variable",
            &[
                ("workspace", "kojo-labs"),
                ("environment_id", &env),
                ("name", "HELLO"),
            ],
            &kojo,
        )
        .await,
    )
    .unwrap();
    assert_eq!(theirs, None);
    let sneaky: Option<String> = serde_json::from_str(
        &call(
            &app,
            "/_fn/reveal-variable",
            &[
                ("workspace", "ama-studio"),
                ("environment_id", &env),
                ("name", "HELLO"),
            ],
            &kojo,
        )
        .await,
    )
    .unwrap();
    assert_eq!(sneaky, None);

    let bad = app
        .post_form(
            "/_fn/set-variable",
            &[
                ("workspace", "ama-studio"),
                ("environment_id", &env),
                ("name", "PORT"),
                ("value", "1"),
            ],
            &ama,
            false,
        )
        .await;
    assert!(
        bad.text().contains("PORT is set by Ryokai"),
        "{}",
        bad.text()
    );

    let removed = app
        .post_form(
            "/_fn/remove-variable",
            &[
                ("workspace", "ama-studio"),
                ("environment_id", &env),
                ("name", "HELLO"),
            ],
            &ama,
            false,
        )
        .await;
    assert!(
        removed.text().contains("Removed HELLO"),
        "{}",
        removed.text()
    );
    let html = app
        .get_as("/ama-studio/projects/web/settings", &ama)
        .await
        .text()
        .to_owned();
    assert!(!html.contains("HELLO"));
    assert!(html.contains("API_TOKEN"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_folder_can_be_changed_and_a_bad_one_is_refused() {
    let app = TestApp::boot_with_valkey().await;
    let ama = sign_up(&app, "ama@example.com", "Ama Studio").await;
    seed(&app).await;
    let env = WEB_ENV.to_string();
    // The branch is unchanged, so GitHub is not asked.
    assert!(
        call(
            &app,
            "/_fn/save-build-settings",
            &[
                ("workspace", "ama-studio"),
                ("environment_id", &env),
                ("branch", "main"),
                ("root_directory", "apps/web"),
                ("release_check_path", "/ready")
            ],
            &ama,
        )
        .await
        .contains("Saved. It takes effect on the next deploy.")
    );
    assert!(
        call(
            &app,
            "/_fn/save-build-settings",
            &[
                ("workspace", "ama-studio"),
                ("environment_id", &env),
                ("branch", "main"),
                ("root_directory", "../etc"),
                ("release_check_path", "/ready")
            ],
            &ama,
        )
        .await
        .contains("Use a folder inside the repository")
    );
    // Left out, as by a page opened before there was one, it is refused, not cleared.
    call(
        &app,
        "/_fn/save-build-settings",
        &[
            ("workspace", "ama-studio"),
            ("environment_id", &env),
            ("branch", "main"),
            ("root_directory", "apps/web"),
        ],
        &ama,
    )
    .await;
    assert!(
        app.get_as("/ama-studio/projects/web/settings", &ama)
            .await
            .text()
            .contains("value=\"/ready\"")
    );
    let html = app
        .get_as("/ama-studio/projects/web/settings", &ama)
        .await
        .text()
        .to_owned();
    assert!(html.contains("value=\"apps/web\""));
}
