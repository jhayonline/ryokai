//! The account pages: server-rendered forms that post to server functions.

mod support;

use ryokai_web_ui::ui::auth::actions::FormState;
use support::{Req, TestApp, TestResponse};

const PASSWORD: &str = "a long enough passphrase";

fn location(response: &TestResponse) -> &str {
    response.headers()["location"].to_str().unwrap()
}

/// What a hydrated `ActionForm` receives back.
fn form_state(response: &TestResponse) -> FormState {
    serde_json::from_str(response.text())
        .unwrap_or_else(|_| panic!("expected form state, got {}", response.text()))
}

async fn sign_up(app: &TestApp) -> TestResponse {
    app.post_form(
        "/_fn/sign-up",
        &[
            ("name", "Ama Mensah"),
            ("email", "ama@example.com"),
            ("workspace_name", "Ama Studio"),
            ("password", PASSWORD),
        ],
        &Req::browser(),
        true,
    )
    .await
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_pages_render_forms_that_work_without_the_script() {
    let app = TestApp::boot_with_valkey().await;
    for (path, action) in [
        ("/sign-in", "/_fn/sign-in"),
        ("/sign-up", "/_fn/sign-up"),
        ("/forgot-password", "/_fn/forgot-password"),
        ("/reset-password?token=abc", "/_fn/reset-password"),
    ] {
        let page = app.get(path).await;
        assert_eq!(page.status(), 200, "{path}");
        assert!(
            page.text().contains(&format!("action=\"{action}\"")),
            "{path} should post to {action}"
        );
        assert!(page.text().contains("method=\"post\""), "{path}");
    }
    let reset = app.get("/reset-password?token=abc").await;
    assert!(
        reset.text().contains("value=\"abc\""),
        "the token rides along"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn signing_up_from_the_page_signs_in_and_opens_the_new_workspace() {
    let app = TestApp::boot_with_valkey().await;
    let response = sign_up(&app).await;
    assert_eq!(response.status(), 302, "{}", response.text());
    assert_eq!(location(&response), "/ama-studio");
    let access = response.cookie_value("ryokai_access").unwrap();
    assert!(!access.is_empty());
    assert!(response.cookie_value("ryokai_refresh").is_some());
    assert_eq!(
        app.delivered_mail().len(),
        1,
        "the verification mail went out"
    );

    let workspace = app
        .get_as(
            "/ama-studio",
            &Req::default().cookie("ryokai_access", &access),
        )
        .await;
    assert_eq!(workspace.status(), 200);
    let page = workspace.text();
    assert!(page.contains("Ama Studio"), "the shell names the workspace");
    assert!(
        page.contains("ama@example.com"),
        "the shell names the person"
    );
    assert!(page.contains(">owner<"), "the shell shows the role");
    assert!(
        page.contains("href=\"/ama-studio/usage\""),
        "the navigation stays in this workspace"
    );
    assert!(
        page.contains("Confirm your email address"),
        "an unverified address is pointed out"
    );
    assert!(
        !page.contains("ama@northstar.dev"),
        "no fixture identity is left in the shell"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn sign_up_problems_come_back_per_field() {
    let app = TestApp::boot_with_valkey().await;
    sign_up(&app).await;
    let taken = app
        .post_form(
            "/_fn/sign-up",
            &[
                ("name", ""),
                ("email", "ama@example.com"),
                ("workspace_name", "Another"),
                ("password", "short"),
            ],
            &Req::browser(),
            false,
        )
        .await;
    let state = form_state(&taken);
    assert!(state.problem("name").is_some(), "{state:?}");
    assert!(state.problem("password").is_some(), "{state:?}");
    assert!(taken.cookie_value("ryokai_access").is_none());
}

#[tokio::test]
#[serial_test::file_serial]
async fn signing_in_follows_next_but_never_off_site() {
    let app = TestApp::boot_with_valkey().await;
    sign_up(&app).await;
    for (next, expected) in [
        ("/ama-studio/usage", "/ama-studio/usage"),
        ("//evil.example", "/dashboard"),
        ("https://evil.example", "/dashboard"),
    ] {
        let response = app
            .post_form(
                "/_fn/sign-in",
                &[
                    ("email", "ama@example.com"),
                    ("password", PASSWORD),
                    ("next", next),
                ],
                &Req::browser(),
                true,
            )
            .await;
        assert_eq!(response.status(), 302, "{next}");
        assert_eq!(location(&response), expected, "{next}");
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_wrong_password_is_reported_on_the_form() {
    let app = TestApp::boot_with_valkey().await;
    sign_up(&app).await;
    let response = app
        .post_form(
            "/_fn/sign-in",
            &[
                ("email", "ama@example.com"),
                ("password", "not the passphrase"),
            ],
            &Req::browser(),
            false,
        )
        .await;
    let state = form_state(&response);
    assert_eq!(
        state.problem("").as_deref(),
        Some("That email and password do not match an account.")
    );
    assert!(response.cookie_value("ryokai_access").is_none());
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_reset_form_checks_the_confirmation_then_signs_everyone_out() {
    let app = TestApp::boot_with_valkey().await;
    sign_up(&app).await;
    app.post_form(
        "/_fn/forgot-password",
        &[("email", "ama@example.com")],
        &Req::browser(),
        false,
    )
    .await;
    let mail = app.delivered_mail();
    let marker = "http://localhost/reset-password?token=";
    let start = mail[1].find(marker).unwrap() + marker.len();
    let token: String = mail[1][start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect();

    let mismatch = app
        .post_form(
            "/_fn/reset-password",
            &[
                ("token", &token),
                ("password", "a fresh passphrase"),
                ("confirmation", "a different passphrase"),
            ],
            &Req::browser(),
            false,
        )
        .await;
    assert!(form_state(&mismatch).problem("confirmation").is_some());

    let reset = app
        .post_form(
            "/_fn/reset-password",
            &[
                ("token", &token),
                ("password", "a fresh passphrase"),
                ("confirmation", "a fresh passphrase"),
            ],
            &Req::browser(),
            true,
        )
        .await;
    assert_eq!(reset.status(), 302, "{}", reset.text());
    assert_eq!(location(&reset), "/sign-in?reset=1");
    assert_eq!(reset.cookie_value("ryokai_access").as_deref(), Some(""));
}

#[tokio::test]
#[serial_test::file_serial]
async fn signing_out_from_the_page_ends_the_session() {
    let app = TestApp::boot_with_valkey().await;
    let access = sign_up(&app).await.cookie_value("ryokai_access").unwrap();
    let me = Req::browser().cookie("ryokai_access", &access);

    let out = app.post_form("/_fn/sign-out", &[], &me, true).await;
    assert_eq!(out.status(), 302, "{}", out.text());
    assert_eq!(location(&out), "/sign-in");
    assert_eq!(out.cookie_value("ryokai_access").as_deref(), Some(""));
    assert_eq!(app.get_as("/api/me", &me).await.status(), 401);
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_forms_refuse_cross_origin_posts() {
    let app = TestApp::boot_with_valkey().await;
    let forged = app
        .post_form(
            "/_fn/sign-in",
            &[("email", "ama@example.com"), ("password", PASSWORD)],
            &Req::default().origin("https://evil.example"),
            true,
        )
        .await;
    assert_eq!(forged.status(), 403);
}
