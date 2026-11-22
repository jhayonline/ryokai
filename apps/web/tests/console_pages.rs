//! The Team and Settings pages: server-rendered from real data, changed through
//! server functions.

mod support;

use ryokai_web_ui::ui::auth::actions::FormState;
use serde_json::json;
use support::{Req, TestApp, TestResponse};

const PASSWORD: &str = "a long enough passphrase";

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

    async fn page(&self, app: &TestApp, path: &str) -> String {
        let response = app.get_as(path, &self.req()).await;
        assert_eq!(response.status(), 200, "{path}: {}", response.text());
        response.text().to_owned()
    }

    /// Posts as a hydrated `ActionForm` does, and returns what it shows.
    async fn submit(&self, app: &TestApp, function: &str, fields: &[(&str, &str)]) -> FormState {
        let response = app
            .post_form(&format!("/_fn/{function}"), fields, &self.req(), false)
            .await;
        assert_eq!(response.status(), 200, "{function}: {}", response.text());
        serde_json::from_str(response.text())
            .unwrap_or_else(|_| panic!("expected form state, got {}", response.text()))
    }

    async fn member_id(&self, app: &TestApp, email: &str) -> String {
        let members = app
            .get_as(
                &format!("/api/workspaces/{}/members", self.slug),
                &self.req(),
            )
            .await
            .json();
        members["members"]
            .as_array()
            .unwrap()
            .iter()
            .find(|member| member["email"] == email)
            .unwrap()["id"]
            .as_str()
            .unwrap()
            .to_owned()
    }
}

fn location(response: &TestResponse) -> &str {
    response.headers()["location"].to_str().unwrap()
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_owner_manages_the_team_from_the_page() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    let team = format!("/{}/team", ama.slug);

    let page = ama.page(&app, &team).await;
    assert!(page.contains("ama@example.com"), "{page}");
    assert!(page.contains("Send invitation"));
    assert!(!page.contains("Ama Mensah"), "fixture rows must be gone");

    let invited = ama
        .submit(
            &app,
            "invite-member",
            &[
                ("workspace", &ama.slug),
                ("email", "kojo@example.com"),
                ("role", "engineer"),
            ],
        )
        .await;
    assert!(
        invited
            .notice
            .as_deref()
            .is_some_and(|notice| notice.contains("now a member")),
        "{invited:?}"
    );
    let pending = ama
        .submit(
            &app,
            "invite-member",
            &[
                ("workspace", &ama.slug),
                ("email", "efua@example.com"),
                ("role", "observer"),
            ],
        )
        .await;
    assert!(pending.notice.is_some(), "{pending:?}");
    let again = ama
        .submit(
            &app,
            "invite-member",
            &[
                ("workspace", &ama.slug),
                ("email", "kojo@example.com"),
                ("role", "engineer"),
            ],
        )
        .await;
    assert!(again.problem("email").is_some(), "{again:?}");

    let page = ama.page(&app, &team).await;
    assert!(page.contains("kojo@example.com"), "{page}");
    assert!(page.contains("efua@example.com"));
    assert!(
        page.contains("Invitations") && page.contains("invitation sent"),
        "pending members are listed apart and marked"
    );
    assert!(page.contains("Roles") && page.contains("role-line--yours"));
    assert!(page.contains("Role for kojo@example.com"), "{page}");

    let kojo_id = ama.member_id(&app, "kojo@example.com").await;
    let changed = ama
        .submit(
            &app,
            "change-role",
            &[
                ("workspace", &ama.slug),
                ("member_id", &kojo_id),
                ("role", "maintainer"),
            ],
        )
        .await;
    assert_eq!(
        changed.notice.as_deref(),
        Some("Role changed."),
        "{changed:?}"
    );

    let own_id = ama.member_id(&app, "ama@example.com").await;
    let leave = ama
        .submit(
            &app,
            "remove-member",
            &[("workspace", &ama.slug), ("member_id", &own_id)],
        )
        .await;
    assert!(
        leave
            .problem("")
            .is_some_and(|problem| problem.contains("at least one owner")),
        "{leave:?}"
    );

    let removed = ama
        .submit(
            &app,
            "remove-member",
            &[("workspace", &ama.slug), ("member_id", &kojo_id)],
        )
        .await;
    assert_eq!(removed.notice.as_deref(), Some("Removed."));
    assert!(!ama.page(&app, &team).await.contains("kojo@example.com"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_engineer_sees_the_team_but_none_of_the_controls() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    ama.submit(
        &app,
        "invite-member",
        &[
            ("workspace", &ama.slug),
            ("email", "kojo@example.com"),
            ("role", "engineer"),
        ],
    )
    .await;

    let page = kojo.page(&app, &format!("/{}/team", ama.slug)).await;
    assert!(page.contains("ama@example.com"), "{page}");
    assert!(!page.contains("Send invitation"));
    assert!(!page.contains("Role for"));
    assert!(!page.contains(">Remove<"));
    assert!(page.contains("Leave"), "anyone may leave");

    // Hiding the controls is a convenience; the server refuses regardless.
    let forged = kojo
        .submit(
            &app,
            "invite-member",
            &[
                ("workspace", &ama.slug),
                ("email", "x@example.com"),
                ("role", "observer"),
            ],
        )
        .await;
    assert!(forged.problem("").is_some(), "{forged:?}");

    let settings = kojo.page(&app, &format!("/{}/settings", ama.slug)).await;
    assert!(!settings.contains("id=\"workspace-name\""), "{settings}");
    assert!(settings.contains("Ama Studio"));
    assert!(settings.contains("engineer"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn leaving_sends_you_to_the_dashboard() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    ama.submit(
        &app,
        "invite-member",
        &[
            ("workspace", &ama.slug),
            ("email", "kojo@example.com"),
            ("role", "engineer"),
        ],
    )
    .await;
    let kojo_id = ama.member_id(&app, "kojo@example.com").await;

    let left = app
        .post_form(
            "/_fn/remove-member",
            &[("workspace", &ama.slug), ("member_id", &kojo_id)],
            &kojo.req(),
            true,
        )
        .await;
    assert_eq!(left.status(), 302, "{}", left.text());
    assert_eq!(location(&left), "/dashboard");
    assert_eq!(
        app.get_as(&format!("/api/workspaces/{}", ama.slug), &kojo.req())
            .await
            .status(),
        404
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn settings_rename_the_workspace_and_sign_out_everywhere() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let settings = format!("/{}/settings", ama.slug);

    let page = ama.page(&app, &settings).await;
    assert!(page.contains("id=\"workspace-name\""), "{page}");
    assert!(page.contains("ama@example.com"));
    assert!(!page.contains("Northstar"), "fixture values must be gone");

    let empty = ama
        .submit(
            &app,
            "rename-workspace",
            &[("workspace", &ama.slug), ("name", " ")],
        )
        .await;
    assert!(empty.problem("name").is_some(), "{empty:?}");

    let saved = ama
        .submit(
            &app,
            "rename-workspace",
            &[("workspace", &ama.slug), ("name", "Northstar")],
        )
        .await;
    assert_eq!(saved.notice.as_deref(), Some("Saved."));
    let page = ama.page(&app, &settings).await;
    assert!(page.contains("Northstar"));
    assert!(page.contains(&ama.slug), "the address stays");

    let out = app
        .post_form("/_fn/sign-out-everywhere", &[], &ama.req(), true)
        .await;
    assert_eq!(out.status(), 302, "{}", out.text());
    assert_eq!(location(&out), "/sign-in");
    assert_eq!(app.get_as("/api/me", &ama.req()).await.status(), 401);
}

#[tokio::test]
#[serial_test::file_serial]
async fn without_the_script_a_form_post_returns_to_the_page() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let team = format!("/{}/team", ama.slug);
    let mut req = ama.req();
    req.referer = Some(format!("{}{team}", support::ORIGIN));

    let response = app
        .post_form(
            "/_fn/invite-member",
            &[
                ("workspace", &ama.slug),
                ("email", "efua@example.com"),
                ("role", "observer"),
            ],
            &req,
            true,
        )
        .await;
    assert_eq!(response.status(), 302, "{}", response.text());
    // Leptos sends the browser back to the page it came from, with an empty query
    // string where a refusal would otherwise be described.
    assert!(
        location(&response).starts_with(&format!("{}{team}", support::ORIGIN)),
        "{}",
        location(&response)
    );
    assert!(ama.page(&app, &team).await.contains("efua@example.com"));
}
