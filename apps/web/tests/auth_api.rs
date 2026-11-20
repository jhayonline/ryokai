//! The `/api/auth/**` contract over HTTP, with real PostgreSQL roles and Valkey.

mod support;

use serde_json::{Value, json};
use support::{ORIGIN, Req, TestApp, TestResponse};

const PASSWORD: &str = "a long enough passphrase";

fn sign_up_body(email: &str) -> Value {
    json!({
        "name": "Ama Mensah",
        "email": email,
        "workspaceName": "Ama Studio",
        "password": PASSWORD,
    })
}

/// A browser that keeps the cookies the server sets.
struct Browser {
    access: Option<String>,
    refresh: Option<String>,
}

impl Browser {
    fn new() -> Self {
        Self {
            access: None,
            refresh: None,
        }
    }

    fn keep(&mut self, response: &TestResponse) {
        if let Some(value) = response.cookie_value("ryokai_access") {
            self.access = (!value.is_empty()).then_some(value);
        }
        if let Some(value) = response.cookie_value("ryokai_refresh") {
            self.refresh = (!value.is_empty()).then_some(value);
        }
    }

    /// Cookies as a browser would send them to `path`: the refresh cookie only
    /// reaches `/api/auth`.
    fn req(&self, path: &str) -> Req {
        let mut req = Req::browser();
        if let Some(access) = &self.access {
            req = req.cookie("ryokai_access", access);
        }
        if let (Some(refresh), true) = (&self.refresh, path.starts_with("/api/auth")) {
            req = req.cookie("ryokai_refresh", refresh);
        }
        req
    }

    async fn post(&mut self, app: &TestApp, path: &str, body: Value) -> TestResponse {
        let response = app.post_json(path, body, &self.req(path)).await;
        self.keep(&response);
        response
    }

    async fn get(&mut self, app: &TestApp, path: &str) -> TestResponse {
        let response = app.get_as(path, &self.req(path)).await;
        self.keep(&response);
        response
    }
}

fn token_in(mail: &str, path: &str) -> String {
    let marker = format!("{ORIGIN}{path}?token=");
    let start = mail
        .find(&marker)
        .expect("the mail should contain the link")
        + marker.len();
    mail[start..]
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
        .collect()
}

#[tokio::test]
#[serial_test::file_serial]
async fn sign_up_creates_an_account_signs_in_and_sends_a_verification_mail() {
    let app = TestApp::boot_with_valkey().await;
    let mut browser = Browser::new();
    let response = browser
        .post(&app, "/api/auth/sign-up", sign_up_body("ama@example.com"))
        .await;

    assert_eq!(response.status(), 201, "{}", response.text());
    let body = response.json();
    assert_eq!(body["user"]["email"], "ama@example.com");
    assert_eq!(body["user"]["emailVerified"], false);
    assert_eq!(body["workspace"]["slug"], "ama-studio");

    let access = response.set_cookie("ryokai_access").unwrap();
    for attribute in ["HttpOnly", "SameSite=Lax", "Path=/", "Max-Age=900"] {
        assert!(access.contains(attribute), "{access}");
    }
    let refresh = response.set_cookie("ryokai_refresh").unwrap();
    for attribute in [
        "HttpOnly",
        "SameSite=Strict",
        "Path=/api/auth",
        "Max-Age=2592000",
    ] {
        assert!(refresh.contains(attribute), "{refresh}");
    }
    assert!(!access.contains("Secure"), "tests run on plain http");

    let mail = app.delivered_mail();
    assert_eq!(mail.len(), 1);
    assert!(mail[0].contains("To: ama@example.com"));
    assert!(!token_in(&mail[0], "/verify-email").is_empty());

    let me = browser.get(&app, "/api/me").await;
    assert_eq!(me.status(), 200, "{}", me.text());
    assert_eq!(me.json()["user"]["name"], "Ama Mensah");
    assert_eq!(me.json()["workspaces"][0]["slug"], "ama-studio");
    assert_eq!(me.json()["workspaces"][0]["role"], "owner");
}

#[tokio::test]
#[serial_test::file_serial]
async fn sign_up_reports_field_errors_and_taken_emails() {
    let app = TestApp::boot_with_valkey().await;
    let invalid = app
        .post_json(
            "/api/auth/sign-up",
            json!({"name": "", "email": "nope", "workspaceName": "x", "password": "short"}),
            &Req::browser(),
        )
        .await;
    assert_eq!(invalid.status(), 422);
    assert_eq!(invalid.json()["error"], "invalid");
    let body = invalid.json();
    let fields: Vec<&str> = body["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|field| field["field"].as_str().unwrap())
        .collect();
    assert_eq!(fields, ["name", "email", "password"]);

    app.post_json(
        "/api/auth/sign-up",
        sign_up_body("ama@example.com"),
        &Req::browser().client_ip("198.51.100.1"),
    )
    .await;
    let taken = app
        .post_json(
            "/api/auth/sign-up",
            sign_up_body("AMA@example.com"),
            &Req::browser().client_ip("198.51.100.2"),
        )
        .await;
    assert_eq!(taken.status(), 409);
    assert_eq!(taken.json()["error"], "email_taken");
    assert!(taken.set_cookie("ryokai_access").is_none());
}

#[tokio::test]
#[serial_test::file_serial]
async fn sign_in_succeeds_with_the_right_password_only() {
    let app = TestApp::boot_with_valkey().await;
    app.post_json(
        "/api/auth/sign-up",
        sign_up_body("ama@example.com"),
        &Req::browser(),
    )
    .await;

    let wrong = app
        .post_json(
            "/api/auth/sign-in",
            json!({"email": "ama@example.com", "password": "not the passphrase"}),
            &Req::browser(),
        )
        .await;
    let unknown = app
        .post_json(
            "/api/auth/sign-in",
            json!({"email": "nobody@example.com", "password": PASSWORD}),
            &Req::browser(),
        )
        .await;
    for response in [&wrong, &unknown] {
        assert_eq!(response.status(), 401);
        assert_eq!(response.json(), json!({"error": "invalid_credentials"}));
        assert!(response.set_cookie("ryokai_access").is_none());
    }

    let mut browser = Browser::new();
    let right = browser
        .post(
            &app,
            "/api/auth/sign-in",
            json!({"email": " Ama@Example.com ", "password": PASSWORD}),
        )
        .await;
    assert_eq!(right.status(), 200, "{}", right.text());
    assert_eq!(browser.get(&app, "/api/me").await.status(), 200);
}

#[tokio::test]
#[serial_test::file_serial]
async fn sign_in_is_rate_limited_per_email() {
    let app = TestApp::boot_with_valkey().await;
    for _ in 0..8 {
        let response = app
            .post_json(
                "/api/auth/sign-in",
                json!({"email": "target@example.com", "password": "guess guess guess"}),
                &Req::browser(),
            )
            .await;
        assert_eq!(response.status(), 401);
    }
    let limited = app
        .post_json(
            "/api/auth/sign-in",
            json!({"email": "target@example.com", "password": "guess guess guess"}),
            &Req::browser(),
        )
        .await;
    assert_eq!(limited.status(), 429);
    assert_eq!(limited.json()["error"], "rate_limited");
    let retry_after: u64 = limited.headers()["retry-after"]
        .to_str()
        .unwrap()
        .parse()
        .unwrap();
    assert!(retry_after > 0 && retry_after <= 15 * 60);
}

#[tokio::test]
#[serial_test::file_serial]
async fn refresh_rotates_and_reuse_ends_the_session() {
    let app = TestApp::boot_with_valkey().await;
    let mut browser = Browser::new();
    browser
        .post(&app, "/api/auth/sign-up", sign_up_body("ama@example.com"))
        .await;
    let stolen = browser.refresh.clone().unwrap();

    let rotated = browser.post(&app, "/api/auth/refresh", json!({})).await;
    assert_eq!(rotated.status(), 200, "{}", rotated.text());
    assert_ne!(browser.refresh.as_deref(), Some(stolen.as_str()));
    assert_eq!(browser.get(&app, "/api/me").await.status(), 200);

    let replayed = app
        .post_json(
            "/api/auth/refresh",
            json!({}),
            &Req::browser().cookie("ryokai_refresh", &stolen),
        )
        .await;
    assert_eq!(replayed.status(), 401);
    assert_eq!(replayed.json()["error"], "session_ended");
    assert_eq!(replayed.cookie_value("ryokai_refresh").as_deref(), Some(""));

    assert_eq!(
        browser.get(&app, "/api/me").await.status(),
        401,
        "the legitimate holder's access token dies with the session"
    );
    assert_eq!(
        browser
            .post(&app, "/api/auth/refresh", json!({}))
            .await
            .status(),
        401
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn signing_out_revokes_the_session_and_clears_cookies() {
    let app = TestApp::boot_with_valkey().await;
    let mut browser = Browser::new();
    browser
        .post(&app, "/api/auth/sign-up", sign_up_body("ama@example.com"))
        .await;
    let old_access = browser.access.clone().unwrap();

    let out = browser.post(&app, "/api/auth/sign-out", json!({})).await;
    assert_eq!(out.status(), 204);
    assert_eq!(out.cookie_value("ryokai_access").as_deref(), Some(""));
    assert_eq!(out.cookie_value("ryokai_refresh").as_deref(), Some(""));

    let reused = app
        .get_as(
            "/api/me",
            &Req::browser().cookie("ryokai_access", &old_access),
        )
        .await;
    assert_eq!(reused.status(), 401, "a revoked session's token is refused");
}

#[tokio::test]
#[serial_test::file_serial]
async fn signing_out_everywhere_ends_every_session() {
    let app = TestApp::boot_with_valkey().await;
    let mut laptop = Browser::new();
    laptop
        .post(&app, "/api/auth/sign-up", sign_up_body("ama@example.com"))
        .await;
    let mut phone = Browser::new();
    phone
        .post(
            &app,
            "/api/auth/sign-in",
            json!({"email": "ama@example.com", "password": PASSWORD}),
        )
        .await;

    let out = laptop
        .post(&app, "/api/auth/sign-out-everywhere", json!({}))
        .await;
    assert_eq!(out.status(), 204);
    assert_eq!(phone.get(&app, "/api/me").await.status(), 401);
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_verification_link_from_the_mail_verifies_the_address() {
    let app = TestApp::boot_with_valkey().await;
    let mut browser = Browser::new();
    browser
        .post(&app, "/api/auth/sign-up", sign_up_body("ama@example.com"))
        .await;
    let token = token_in(&app.delivered_mail()[0], "/verify-email");

    let verified = app
        .post_json(
            "/api/auth/verify-email",
            json!({"token": token}),
            &Req::browser(),
        )
        .await;
    assert_eq!(verified.status(), 200);
    assert_eq!(verified.json()["status"], "verified");
    assert_eq!(
        browser.get(&app, "/api/me").await.json()["user"]["emailVerified"],
        true
    );

    let bogus = app
        .post_json(
            "/api/auth/verify-email",
            json!({"token": "nonsense"}),
            &Req::browser(),
        )
        .await;
    assert_eq!(bogus.status(), 400);
    assert_eq!(bogus.json()["error"], "invalid_token");

    let resend = browser
        .post(&app, "/api/auth/resend-verification", json!({}))
        .await;
    assert_eq!(resend.status(), 202, "already verified: nothing to send");
    assert_eq!(app.delivered_mail().len(), 1);
}

#[tokio::test]
#[serial_test::file_serial]
async fn forgotten_password_answers_identically_and_the_reset_signs_out_everywhere() {
    let app = TestApp::boot_with_valkey().await;
    let mut browser = Browser::new();
    browser
        .post(&app, "/api/auth/sign-up", sign_up_body("ama@example.com"))
        .await;

    let known = app
        .post_json(
            "/api/auth/forgot-password",
            json!({"email": "ama@example.com"}),
            &Req::browser(),
        )
        .await;
    let unknown = app
        .post_json(
            "/api/auth/forgot-password",
            json!({"email": "nobody@example.com"}),
            &Req::browser(),
        )
        .await;
    assert_eq!(known.status(), 202);
    assert_eq!(
        (known.status(), known.text()),
        (unknown.status(), unknown.text())
    );
    let mail = app.delivered_mail();
    assert_eq!(mail.len(), 2, "verification, then one reset");
    let token = token_in(&mail[1], "/reset-password");

    let weak = app
        .post_json(
            "/api/auth/reset-password",
            json!({"token": token, "password": "short"}),
            &Req::browser(),
        )
        .await;
    assert_eq!(weak.status(), 422);
    assert_eq!(weak.json()["fields"][0]["field"], "password");

    let reset = app
        .post_json(
            "/api/auth/reset-password",
            json!({"token": token, "password": "an entirely new passphrase"}),
            &Req::browser(),
        )
        .await;
    assert_eq!(reset.status(), 200, "{}", reset.text());
    assert_eq!(browser.get(&app, "/api/me").await.status(), 401);

    let again = app
        .post_json(
            "/api/auth/reset-password",
            json!({"token": token, "password": "an entirely new passphrase"}),
            &Req::browser(),
        )
        .await;
    assert_eq!(again.status(), 400);
}

#[tokio::test]
#[serial_test::file_serial]
async fn cross_origin_state_changes_are_refused() {
    let app = TestApp::boot_with_valkey().await;
    let mut browser = Browser::new();
    browser
        .post(&app, "/api/auth/sign-up", sign_up_body("ama@example.com"))
        .await;

    let forged = app
        .post_json(
            "/api/auth/sign-out-everywhere",
            json!({}),
            &browser
                .req("/api/auth/sign-out-everywhere")
                .origin("https://evil.example"),
        )
        .await;
    assert_eq!(forged.status(), 403);
    assert_eq!(forged.json()["error"], "cross_origin");
    assert_eq!(browser.get(&app, "/api/me").await.status(), 200);

    let forged_sign_in = app
        .post_json(
            "/api/auth/sign-in",
            json!({"email": "ama@example.com", "password": PASSWORD}),
            &Req::default().origin("https://evil.example"),
        )
        .await;
    assert_eq!(forged_sign_in.status(), 403, "login CSRF is refused too");

    let mut no_origin = browser.req("/api/auth/sign-out");
    no_origin.origin = None;
    let headless = app
        .post_json("/api/auth/sign-out", json!({}), &no_origin)
        .await;
    assert_eq!(
        headless.status(),
        403,
        "a cookie-carrying request must prove its origin"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn protected_routes_require_a_live_session() {
    let app = TestApp::boot_with_valkey().await;
    for req in [
        Req::browser(),
        Req::browser().cookie("ryokai_access", "not-a-token"),
    ] {
        let response = app.get_as("/api/me", &req).await;
        assert_eq!(response.status(), 401);
        assert_eq!(response.json(), json!({"error": "unauthenticated"}));
    }
    let missing = app.get("/api/auth/does-not-exist").await;
    assert_eq!(missing.status(), 404);
}

#[tokio::test]
#[serial_test::file_serial]
async fn resume_rotates_a_live_session_and_returns_to_the_page() {
    let app = TestApp::boot_with_valkey().await;
    let mut browser = Browser::new();
    browser
        .post(&app, "/api/auth/sign-up", sign_up_body("ama@example.com"))
        .await;
    browser.access = None;

    let resumed = browser
        .get(&app, "/api/auth/resume?next=%2Fama-studio%2Fusage")
        .await;
    assert_eq!(resumed.status(), 303, "{}", resumed.text());
    assert_eq!(resumed.headers()["location"], "/ama-studio/usage");
    assert!(browser.access.is_some(), "a fresh access cookie was set");
    assert_eq!(browser.get(&app, "/api/me").await.status(), 200);
}

#[tokio::test]
#[serial_test::file_serial]
async fn resume_without_a_session_sends_the_visitor_to_sign_in() {
    let app = TestApp::boot_with_valkey().await;
    let response = app
        .get_as("/api/auth/resume?next=%2Fdashboard", &Req::browser())
        .await;
    assert_eq!(response.status(), 303);
    assert_eq!(response.headers()["location"], "/sign-in?next=%2Fdashboard");
}

#[tokio::test]
#[serial_test::file_serial]
async fn resume_never_redirects_off_site() {
    let app = TestApp::boot_with_valkey().await;
    for next in [
        "%2F%2Fevil.example",
        "https%3A%2F%2Fevil.example",
        "%2F%5Cevil.example",
    ] {
        let response = app
            .get_as(&format!("/api/auth/resume?next={next}"), &Req::browser())
            .await;
        assert_eq!(
            response.headers()["location"],
            "/sign-in?next=%2Fdashboard",
            "{next}"
        );
    }
}
