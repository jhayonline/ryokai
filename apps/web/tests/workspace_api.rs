//! The `/api/workspaces/**` contract over HTTP, with real PostgreSQL roles and Valkey.

mod support;

use serde_json::{Value, json};
use support::{Req, TestApp, TestResponse};

const PASSWORD: &str = "a long enough passphrase";

/// A signed-in person: their access cookie and their first workspace's slug.
struct Person {
    access: String,
    slug: String,
}

impl Person {
    async fn sign_up(app: &TestApp, email: &str, workspace: &str) -> Self {
        let response = app
            .post_json(
                "/api/auth/sign-up",
                json!({
                    "name": email.split('@').next().unwrap(),
                    "email": email,
                    "workspaceName": workspace,
                    "password": PASSWORD,
                }),
                &Req::browser().client_ip(email),
            )
            .await;
        assert_eq!(response.status(), 201, "{}", response.text());
        Self {
            access: response.cookie_value("ryokai_access").unwrap(),
            slug: response.json()["workspace"]["slug"]
                .as_str()
                .unwrap()
                .to_owned(),
        }
    }

    fn req(&self) -> Req {
        Req::browser().cookie("ryokai_access", &self.access)
    }

    async fn get(&self, app: &TestApp, path: &str) -> TestResponse {
        app.get_as(path, &self.req()).await
    }

    async fn post(&self, app: &TestApp, path: &str, body: Value) -> TestResponse {
        app.post_json(path, body, &self.req()).await
    }

    async fn patch(&self, app: &TestApp, path: &str, body: Value) -> TestResponse {
        app.patch_json(path, body, &self.req()).await
    }

    async fn delete(&self, app: &TestApp, path: &str) -> TestResponse {
        app.delete_as(path, &self.req()).await
    }
}

fn assert_error(response: &TestResponse, status: u16, code: &str) {
    assert_eq!(response.status(), status, "{}", response.text());
    assert_eq!(response.json()["error"], code, "{}", response.text());
}

/// The member id of `email` in the workspace at `slug`, as `viewer` sees it.
async fn member_id(app: &TestApp, viewer: &Person, slug: &str, email: &str) -> String {
    let members = viewer
        .get(app, &format!("/api/workspaces/{slug}/members"))
        .await
        .json();
    members["members"]
        .as_array()
        .unwrap()
        .iter()
        .find(|member| member["email"] == email)
        .unwrap_or_else(|| panic!("{email} should be a member: {members}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

#[tokio::test]
#[serial_test::file_serial]
async fn workspaces_are_listed_created_shown_and_renamed() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;

    let listed = ama.get(&app, "/api/workspaces").await;
    assert_eq!(listed.status(), 200);
    assert_eq!(listed.json()["workspaces"][0]["slug"], "ama-studio");
    assert_eq!(listed.json()["workspaces"][0]["role"], "owner");

    let created = ama
        .post(&app, "/api/workspaces", json!({ "name": "Side Project" }))
        .await;
    assert_eq!(created.status(), 201, "{}", created.text());
    assert_eq!(created.json()["workspace"]["slug"], "side-project");
    assert_eq!(
        ama.get(&app, "/api/workspaces").await.json()["workspaces"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert_error(
        &ama.post(&app, "/api/workspaces", json!({ "name": "  " }))
            .await,
        422,
        "invalid",
    );

    let shown = ama.get(&app, "/api/workspaces/ama-studio").await;
    assert_eq!(shown.status(), 200);
    let capabilities = shown.json()["capabilities"].clone();
    assert!(
        capabilities
            .as_array()
            .unwrap()
            .contains(&json!("billing.manage"))
    );

    let renamed = ama
        .patch(
            &app,
            "/api/workspaces/ama-studio",
            json!({ "name": "Northstar" }),
        )
        .await;
    assert_eq!(renamed.status(), 200, "{}", renamed.text());
    assert_eq!(renamed.json()["workspace"]["name"], "Northstar");
    assert_eq!(renamed.json()["workspace"]["slug"], "ama-studio");
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_team_is_managed_within_the_rules() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    let base = format!("/api/workspaces/{}", ama.slug);
    let members = format!("{base}/members");

    let invited = ama
        .post(
            &app,
            &members,
            json!({ "email": "kojo@example.com", "role": "engineer" }),
        )
        .await;
    assert_eq!(invited.status(), 201, "{}", invited.text());
    assert_eq!(invited.json()["member"]["pending"], false);

    assert_error(
        &ama.post(
            &app,
            &members,
            json!({ "email": "kojo@example.com", "role": "engineer" }),
        )
        .await,
        409,
        "already_member",
    );
    assert_error(
        &ama.post(
            &app,
            &members,
            json!({ "email": "x@example.com", "role": "admin" }),
        )
        .await,
        422,
        "invalid",
    );

    // Kojo now sees the workspace, as an engineer.
    let listed = kojo.get(&app, &members).await;
    assert_eq!(listed.status(), 200);
    assert_eq!(listed.json()["members"].as_array().unwrap().len(), 2);
    let refused = kojo
        .patch(&app, &base, json!({ "name": "Kojo was here" }))
        .await;
    assert_error(&refused, 403, "forbidden");
    assert_eq!(refused.json()["capability"], "workspace.update");

    let kojo_id = member_id(&app, &ama, &ama.slug, "kojo@example.com").await;
    let ama_id = member_id(&app, &ama, &ama.slug, "ama@example.com").await;

    let promoted = ama
        .patch(
            &app,
            &format!("{members}/{kojo_id}"),
            json!({ "role": "maintainer" }),
        )
        .await;
    assert_eq!(promoted.status(), 204, "{}", promoted.text());

    let outranked = kojo
        .patch(
            &app,
            &format!("{members}/{ama_id}"),
            json!({ "role": "engineer" }),
        )
        .await;
    assert_error(&outranked, 403, "outranks_you");
    assert_eq!(outranked.json()["role"], "owner");
    assert_error(
        &kojo
            .post(
                &app,
                &members,
                json!({ "email": "x@example.com", "role": "owner" }),
            )
            .await,
        403,
        "cannot_grant",
    );
    assert_error(
        &ama.patch(
            &app,
            &format!("{members}/{ama_id}"),
            json!({ "role": "engineer" }),
        )
        .await,
        403,
        "own_role",
    );
    assert_error(
        &ama.delete(&app, &format!("{members}/{ama_id}")).await,
        409,
        "last_owner",
    );
    assert_error(
        &ama.delete(&app, &format!("{members}/{}", uuid_from(1)))
            .await,
        404,
        "not_found",
    );

    let removed = ama.delete(&app, &format!("{members}/{kojo_id}")).await;
    assert_eq!(removed.status(), 204, "{}", removed.text());
    // Kojo's session is still live, but this workspace is closed to it.
    assert_error(&kojo.get(&app, &base).await, 404, "not_found");
    assert_eq!(kojo.get(&app, "/api/workspaces").await.status(), 200);
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_audit_log_and_projects_are_served_per_capability() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    let base = format!("/api/workspaces/{}", ama.slug);
    ama.post(
        &app,
        &format!("{base}/members"),
        json!({ "email": "kojo@example.com", "role": "engineer" }),
    )
    .await;

    let log = ama.get(&app, &format!("{base}/audit-log")).await;
    assert_eq!(log.status(), 200, "{}", log.text());
    let actions: Vec<String> = log.json()["entries"]
        .as_array()
        .unwrap()
        .iter()
        .map(|entry| entry["action"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(actions, ["member.invited", "workspace.created"]);
    assert_eq!(
        log.json()["entries"][0]["actor"]["email"],
        "ama@example.com"
    );
    assert_eq!(log.json()["next"], Value::Null);

    let refused = kojo.get(&app, &format!("{base}/audit-log")).await;
    assert_error(&refused, 403, "forbidden");
    assert_eq!(refused.json()["capability"], "audit.read");

    let projects = kojo.get(&app, &format!("{base}/projects")).await;
    assert_eq!(projects.status(), 200);
    assert_eq!(projects.json(), json!({ "projects": [] }));
}

#[tokio::test]
#[serial_test::file_serial]
async fn strangers_anonymous_and_cross_site_requests_are_refused() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;

    for slug in ["kojo-labs", "does-not-exist"] {
        assert_error(
            &ama.get(&app, &format!("/api/workspaces/{slug}/members"))
                .await,
            404,
            "not_found",
        );
    }
    assert_error(&app.get("/api/workspaces").await, 401, "unauthenticated");

    let cross_site = app
        .patch_json(
            &format!("/api/workspaces/{}", kojo.slug),
            json!({ "name": "Hijacked" }),
            &Req::default()
                .origin("https://evil.example")
                .cookie("ryokai_access", &kojo.access),
        )
        .await;
    assert_error(&cross_site, 403, "cross_origin");
    assert_eq!(
        kojo.get(&app, &format!("/api/workspaces/{}", kojo.slug))
            .await
            .json()["workspace"]["name"],
        "Kojo Labs"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn invitations_over_the_limit_get_a_retry_after() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let members = format!("/api/workspaces/{}/members", ama.slug);
    for n in 0..20 {
        let response = ama
            .post(
                &app,
                &members,
                json!({ "email": format!("p{n}@example.com"), "role": "observer" }),
            )
            .await;
        assert_eq!(response.status(), 201, "{n}: {}", response.text());
    }
    let limited = ama
        .post(
            &app,
            &members,
            json!({ "email": "late@example.com", "role": "observer" }),
        )
        .await;
    assert_error(&limited, 429, "rate_limited");
    assert!(limited.headers().contains_key("retry-after"));
}

fn uuid_from(n: u128) -> String {
    sea_orm::prelude::Uuid::from_u128(n).to_string()
}
