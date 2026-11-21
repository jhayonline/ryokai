//! Server-side page access: redirects happen before anything renders.

mod support;

use ryokai_web_ui::backend::services::{RequestContext, sessions};
use sea_orm::{ConnectionTrait, prelude::Uuid};
use serde_json::json;
use support::{Req, TestApp};

/// Signs up through the API and returns the access cookie.
async fn signed_up(app: &TestApp) -> String {
    let response = app
        .post_json(
            "/api/auth/sign-up",
            json!({
                "name": "Ama",
                "email": "ama@example.com",
                "workspaceName": "Ama Studio",
                "password": "a long enough passphrase",
            }),
            &Req::browser(),
        )
        .await;
    assert_eq!(response.status(), 201, "{}", response.text());
    response.cookie_value("ryokai_access").unwrap()
}

fn location(response: &support::TestResponse) -> &str {
    response.headers()["location"].to_str().unwrap()
}

#[tokio::test]
#[serial_test::file_serial]
async fn signed_out_visitors_are_sent_to_resume_their_session_first() {
    let app = TestApp::boot_with_valkey().await;
    for (path, next) in [
        ("/dashboard", "%2Fdashboard"),
        ("/ama-studio", "%2Fama-studio"),
        (
            "/ama-studio/usage?range=7d",
            "%2Fama-studio%2Fusage%3Frange%3D7d",
        ),
        ("/dashboard/no-workspace", "%2Fdashboard%2Fno-workspace"),
    ] {
        let response = app.get(path).await;
        assert_eq!(response.status(), 303, "{path}");
        assert_eq!(
            location(&response),
            format!("/api/auth/resume?next={next}"),
            "{path}"
        );
        assert!(
            !response.text().contains("<html"),
            "nothing renders: {path}"
        );
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn public_pages_render_for_everyone() {
    let app = TestApp::boot_with_valkey().await;
    for path in [
        "/",
        "/sign-in",
        "/sign-up",
        "/forgot-password",
        "/reset-password?token=x",
        "/verify-email?token=x",
        "/accept-invitation",
    ] {
        assert_eq!(app.get(path).await.status(), 200, "{path}");
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_dashboard_opens_the_first_workspace() {
    let app = TestApp::boot_with_valkey().await;
    let access = signed_up(&app).await;
    let me = Req::default().cookie("ryokai_access", &access);

    let dashboard = app.get_as("/dashboard", &me).await;
    assert_eq!(dashboard.status(), 303);
    assert_eq!(location(&dashboard), "/ama-studio");

    let workspace = app.get_as("/ama-studio", &me).await;
    assert_eq!(workspace.status(), 200);
    assert!(workspace.text().contains("<html"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn someone_elses_workspace_sends_you_back_to_the_dashboard() {
    let app = TestApp::boot_with_valkey().await;
    let access = signed_up(&app).await;
    app.owner()
        .execute_unprepared("INSERT INTO workspaces (name, slug) VALUES ('Theirs', 'theirs')")
        .await
        .unwrap();
    let me = Req::default().cookie("ryokai_access", &access);
    for path in ["/theirs", "/theirs/billing", "/no-such-workspace"] {
        let response = app.get_as(path, &me).await;
        assert_eq!(response.status(), 303, "{path}");
        assert_eq!(location(&response), "/dashboard", "{path}");
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_user_without_a_workspace_lands_on_the_no_workspace_page() {
    let app = TestApp::boot_with_valkey().await;
    let user = Uuid::new_v4();
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES ('{user}', 'lone@example.com', 'Lone')"
        ))
        .await
        .unwrap();
    let issued = sessions::create(app.app_db(), &app.jwt(), user, &RequestContext::default())
        .await
        .unwrap();
    let me = Req::default().cookie("ryokai_access", &issued.access_token);

    let dashboard = app.get_as("/dashboard", &me).await;
    assert_eq!(location(&dashboard), "/dashboard/no-workspace");
    let page = app.get_as("/dashboard/no-workspace", &me).await;
    assert_eq!(page.status(), 200);
    assert!(
        page.text().contains("rx-auth__intro\">lone@example.com"),
        "{}",
        page.text()
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn signed_in_visitors_skip_the_sign_in_and_sign_up_pages() {
    let app = TestApp::boot_with_valkey().await;
    let access = signed_up(&app).await;
    let me = Req::default().cookie("ryokai_access", &access);

    let sign_in = app.get_as("/sign-in?next=%2Fama-studio%2Fusage", &me).await;
    assert_eq!(sign_in.status(), 303);
    assert_eq!(location(&sign_in), "/ama-studio/usage");

    let hostile = app.get_as("/sign-in?next=%2F%2Fevil.example", &me).await;
    assert_eq!(location(&hostile), "/dashboard");

    let sign_up = app.get_as("/sign-up", &me).await;
    assert_eq!(location(&sign_up), "/dashboard");
}
