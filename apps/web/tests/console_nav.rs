//! The console around the pages: the audit log page, the workspace switcher and the
//! project list on the overview.

mod support;

use ryokai_web_ui::ui::auth::actions::FormState;
use sea_orm::ConnectionTrait;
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

    async fn invite(&self, app: &TestApp, email: &str, role: &str) {
        let response = app
            .post_json(
                &format!("/api/workspaces/{}/members", self.slug),
                json!({ "email": email, "role": role }),
                &self.req(),
            )
            .await;
        assert_eq!(response.status(), 201, "{}", response.text());
    }
}

fn location(response: &TestResponse) -> &str {
    response.headers()["location"].to_str().unwrap()
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_owner_reads_the_audit_log_from_the_console() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    ama.invite(&app, "kojo@example.com", "engineer").await;

    let team = ama.page(&app, &format!("/{}/team", ama.slug)).await;
    assert!(
        team.contains(&format!("href=\"/{}/audit\"", ama.slug)),
        "{team}"
    );

    let log = ama.page(&app, &format!("/{}/audit", ama.slug)).await;
    assert!(log.contains("workspace.created"), "{log}");
    assert!(log.contains("member.invited"));
    assert!(log.contains("email: kojo@example.com"), "{log}");
    assert!(log.contains("ama (ama@example.com)"), "{log}");
    assert!(!log.contains("Older entries"), "one page only");
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_engineer_has_no_audit_link_and_is_told_why_on_a_direct_visit() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let kojo = Person::sign_up(&app, "kojo@example.com", "Kojo Labs").await;
    ama.invite(&app, "kojo@example.com", "engineer").await;

    let team = kojo.page(&app, &format!("/{}/team", ama.slug)).await;
    assert!(!team.contains(&format!("/{}/audit", ama.slug)), "{team}");

    let log = kojo.page(&app, &format!("/{}/audit", ama.slug)).await;
    assert!(log.contains("for maintainers and owners"), "{log}");
    assert!(log.contains("engineer"));
    assert!(!log.contains("workspace.created"));
}

/// The opening tag of the first element with this class, and what follows it.
fn from_class<'a>(page: &'a str, class: &str) -> &'a str {
    let at = page
        .find(&format!("class=\"{class}"))
        .unwrap_or_else(|| panic!("no {class}: {page}"));
    &page[page[..at].rfind('<').unwrap()..]
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_top_bar_menu_has_every_page_and_only_one_menu_stays_open() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let page = ama.page(&app, &format!("/{}/team", ama.slug)).await;

    for menu in [
        "top-menu pages-menu",
        "top-menu workspace-menu",
        "account top-menu",
    ] {
        let tag = from_class(&page, menu).split('>').next().unwrap();
        assert!(tag.starts_with("<details"), "{tag}");
        assert!(tag.contains("name=\"top-menu\""), "{tag}");
    }

    let menu = from_class(&page, "top-menu pages-menu")
        .split("</details>")
        .next()
        .unwrap();
    assert!(
        menu.contains("Menu</span>"),
        "the button has a name: {menu}"
    );
    let team = format!("href=\"/{}/team\"", ama.slug);
    for path in [
        "",
        "/projects",
        "/deployments",
        "/domains",
        "/databases",
        "/usage",
        "/billing",
        "/team",
        "/audit",
        "/settings",
    ] {
        assert!(
            menu.contains(&format!("href=\"/{}{path}\"", ama.slug)),
            "{path}: {menu}"
        );
    }
    let current = menu
        .split("<a ")
        .find(|link| link.contains(&team))
        .and_then(|link| link.split('>').next())
        .unwrap();
    assert!(current.contains("aria-current=\"page\""), "{current}");
    assert_eq!(menu.matches("aria-current=\"page\"").count(), 1, "{menu}");
}

#[tokio::test]
#[serial_test::file_serial]
async fn every_page_has_its_own_title_one_main_heading_and_a_skip_link() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;

    for (path, title) in [
        ("", "Overview"),
        ("/projects", "Projects"),
        ("/deployments", "Deployments"),
        ("/domains", "Domains"),
        ("/databases", "Databases"),
        ("/usage", "Usage"),
        ("/billing", "Billing"),
        ("/team", "Team"),
        ("/audit", "Audit log"),
        ("/settings", "Settings"),
        ("/new", "New project"),
    ] {
        let page = ama.page(&app, &format!("/{}{path}", ama.slug)).await;
        assert!(
            page.contains(&format!("<title>{title} · Ryokai</title>")),
            "{title}: {page}"
        );
        assert_eq!(page.matches("<h1").count(), 1, "{title}: {page}");

        // The first thing to reach with a keyboard, and what it leads to.
        let skip = from_class(&page, "skip-link").split('>').next().unwrap();
        assert!(skip.contains("href=\"#main\""), "{skip}");
        let console = &page[page.find("class=\"console\"").unwrap()..];
        assert!(console.find("skip-link") < console.find("<summary"));
        assert_eq!(page.matches("id=\"main\"").count(), 1, "{title}");
    }
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_switcher_lists_workspaces_and_starts_new_ones() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;

    let created = app
        .post_form(
            "/_fn/create-workspace",
            &[("name", "Side Project")],
            &ama.req(),
            true,
        )
        .await;
    assert_eq!(created.status(), 302, "{}", created.text());
    assert_eq!(location(&created), "/side-project");

    let page = ama.page(&app, "/side-project").await;
    assert!(page.contains("href=\"/ama-studio\""), "{page}");
    assert!(page.contains("href=\"/side-project\""), "{page}");
    assert!(page.contains("Ama Studio") && page.contains("Side Project"));
    assert!(page.contains("New workspace"));

    let empty = app
        .post_form("/_fn/create-workspace", &[("name", " ")], &ama.req(), false)
        .await;
    let state: FormState = serde_json::from_str(empty.text()).unwrap();
    assert!(state.problem("name").is_some(), "{state:?}");

    let lonely = ama.page(&app, "/dashboard/no-workspace").await;
    assert!(lonely.contains("Start a workspace"), "{lonely}");
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_overview_lists_real_projects_or_says_there_are_none() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;

    let page = ama.page(&app, &format!("/{}", ama.slug)).await;
    assert!(page.contains("No projects yet"), "{page}");
    assert!(page.contains("Add your first project"));
    assert!(page.contains(&format!("href=\"/{}/new\"", ama.slug)));
    for fixture in ["Storefront", "Payments API", "northstar"] {
        assert!(!page.contains(fixture), "fixture {fixture} must be gone");
    }

    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO projects (id, workspace_id, name, slug)
                 SELECT '00000000-0000-0000-0000-000000000100', id, 'Storefront', 'storefront'
                 FROM workspaces WHERE slug = '{slug}';
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region, hostname)
                 SELECT '00000000-0000-0000-0000-000000000200', '00000000-0000-0000-0000-000000000100', id,
                        'production', 'production', 'main', '', 'accra-1', 'storefront.ryokai.app'
                 FROM workspaces WHERE slug = '{slug}';
             INSERT INTO deployments (workspace_id, environment_id, trigger, status, source_branch, source_commit, source_message)
                 SELECT id, '00000000-0000-0000-0000-000000000200', 'push', 'building', 'main', '{commit}', 'Tidy the checkout'
                 FROM workspaces WHERE slug = '{slug}';",
            slug = ama.slug,
            commit = "b".repeat(40),
        ))
        .await
        .unwrap();
    let page = ama.page(&app, &format!("/{}/projects", ama.slug)).await;
    assert!(page.contains("One project,"), "{page}");
    assert!(page.contains(&format!("href=\"/{}/projects/storefront\"", ama.slug)));
    assert!(!page.contains("No projects yet"));
    // The card: its address, that nothing is live, and its newest build and commit.
    assert!(page.contains("storefront.ryokai.app"));
    assert!(page.contains("Not live"));
    assert!(page.contains("state__words--wait") && page.contains(">Building<"));
    assert!(page.contains("bbbbbbb Tidy the checkout"));
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_dashboard_address_leads_to_the_first_workspace() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;

    // Reached inside the browser (after signing in), the page asks where home is.
    let home = app
        .post_form("/_fn/home-path", &[], &ama.req(), false)
        .await;
    assert_eq!(home.status(), 200, "{}", home.text());
    assert_eq!(home.json(), json!("/ama-studio"));

    let anonymous = app
        .post_form("/_fn/home-path", &[], &Req::browser(), false)
        .await;
    assert_eq!(anonymous.json(), json!("/sign-in?next=%2Fdashboard"));

    // Reached from the server, the guard still redirects before the page renders.
    let direct = app.get_as("/dashboard", &ama.req()).await;
    assert!(matches!(direct.status(), 302 | 303), "{}", direct.status());
    assert_eq!(location(&direct), "/ama-studio");
}
