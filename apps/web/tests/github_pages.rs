//! Connecting GitHub and creating a project from the console and the API, end to end
//! against the fake GitHub.

mod support;

use sea_orm::{ConnectionTrait, DbBackend, Statement};
use serde_json::json;
use support::{
    Req, TestApp, TestResponse,
    fake_github::{FakeGithub, FakeRepository},
};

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
                    "name": "Ama",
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

    async fn page(&self, app: &TestApp, path: &str) -> String {
        let response = self.get(app, path).await;
        assert_eq!(response.status(), 200, "{path}: {}", response.text());
        response.text().to_owned()
    }
}

struct World {
    app: TestApp,
    fake: FakeGithub,
    ama: Person,
}

async fn boot() -> World {
    let app = TestApp::boot_with_valkey().await;
    let fake = FakeGithub::start().await;
    fake.add_installation(
        "100",
        "northstar",
        vec![
            FakeRepository::new(7, "northstar/web"),
            FakeRepository::new(9, "northstar/docs"),
        ],
    );
    fake.add_installation(
        "200",
        "someone-else",
        vec![FakeRepository::new(8, "else/secret")],
    );
    app.use_github(fake.config());
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    World { app, fake, ama }
}

fn location(response: &TestResponse) -> &str {
    response.headers()["location"].to_str().unwrap()
}

/// The state in the page's install link.
fn state_in(page: &str) -> String {
    let marker = "/installations/new?state=";
    let start = page
        .find(marker)
        .expect("the page should link to the install page")
        + marker.len();
    page[start..]
        .chars()
        .take_while(|c| c.is_ascii_hexdigit() || *c == '.' || *c == '-')
        .collect()
}

async fn connect_github(world: &World, code: &str, installation: &str) -> TestResponse {
    let page = world
        .ama
        .page(
            &world.app,
            &format!("/{}/new?source=github", world.ama.slug),
        )
        .await;
    let state = state_in(&page);
    // As the browser GitHub redirects back sends it.
    world
        .app
        .get_as(
            &format!(
                "/dashboard/github/setup?installation_id={installation}&setup_action=install&code={code}&state={state}"
            ),
            &world.ama.req().html(),
        )
        .await
}

async fn installations(world: &World) -> i64 {
    world
        .app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT count(*) FROM github_installations",
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index(0)
        .unwrap()
}

#[tokio::test]
#[serial_test::file_serial]
async fn github_is_connected_and_a_project_created_from_the_console() {
    let world = boot().await;
    let start = world
        .ama
        .page(&world.app, &format!("/{}/new", world.ama.slug))
        .await;
    // The start page: GitHub is a way in; the rest are visible and not yet buttons.
    assert!(start.contains("Let's put your project online"), "{start}");
    assert!(start.contains("href=\"?source=github\""));
    assert!(start.contains("GitLab") && start.contains("Bitbucket") && start.contains("Soon"));
    assert!(!start.contains("What this will cost"), "no invented prices");

    let new = format!("/{}/new?source=github", world.ama.slug);
    let before = world.ama.page(&world.app, &new).await;
    assert!(before.contains("Connect GitHub"), "{before}");
    assert!(before.contains("/apps/ryokai-test/installations/new?state="));
    assert!(
        !before.contains("northstar/catalogue"),
        "fixture rows must be gone"
    );

    world.fake.add_code("code-1", &["100"]);
    let back = connect_github(&world, "code-1", "100").await;
    assert!(
        matches!(back.status(), 302 | 303),
        "{}: {}",
        back.status(),
        back.text()
    );
    assert_eq!(location(&back), new);
    assert_eq!(installations(&world).await, 1);

    let after = world.ama.page(&world.app, &new).await;
    assert!(
        after.contains("northstar/web") && after.contains("northstar/docs"),
        "{after}"
    );
    assert!(!after.contains("else/secret"));

    // Each repository leads to its set-up step.
    assert!(
        after.contains("href=\"?source=github&amp;repo=100:7\""),
        "{after}"
    );
    let configure = world
        .ama
        .page(&world.app, &format!("{new}&repo=100:7"))
        .await;
    assert!(configure.contains("Set it up and deploy") && configure.contains("northstar/web"));
    assert!(configure.contains("name=\"variables\""));

    let created = world
        .app
        .post_form(
            "/_fn/connect-repository",
            &[
                ("workspace", &world.ama.slug),
                ("installation_id", "100"),
                ("repository_id", "7"),
                ("branch", ""),
                ("root_directory", ""),
                (
                    "variables",
                    "# pasted from .env\nexport API_URL=\"https://api.example.com\"\nTOKEN=abc",
                ),
            ],
            &world.ama.req(),
            true,
        )
        .await;
    assert_eq!(created.status(), 302, "{}", created.text());
    // Straight to the first deployment, to watch it build.
    assert!(
        location(&created).starts_with(&format!("/{}/deployments/", world.ama.slug)),
        "{}",
        location(&created)
    );
    let names: String = world
        .app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT string_agg(a.after->'names'->>0 || ',' || (a.after->'names'->>1), '') FROM audit_log_entries a WHERE action = 'secret.updated'",
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index(0)
        .unwrap();
    assert_eq!(
        names, "API_URL,TOKEN",
        "the pasted variables were saved as one version"
    );

    // A bad line is refused before anything is created.
    let refused = world
        .app
        .post_form(
            "/_fn/connect-repository",
            &[
                ("workspace", &world.ama.slug),
                ("installation_id", "100"),
                ("repository_id", "9"),
                ("variables", "PORT=3000\nnot a variable"),
            ],
            &world.ama.req(),
            false,
        )
        .await;
    assert!(
        refused.text().contains("Line 1: PORT is set by Ryokai"),
        "{}",
        refused.text()
    );
    assert!(refused.text().contains("Line 2: write it as NAME=value."));

    let overview = world
        .ama
        .page(&world.app, &format!("/{}", world.ama.slug))
        .await;
    assert!(
        overview.contains(&format!("/{}/projects/web", world.ama.slug)),
        "{overview}"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_forged_return_from_github_is_refused_on_the_page() {
    let world = boot().await;
    // The code's GitHub user can see installation 100 only.
    world.fake.add_code("code-1", &["100"]);

    let someone_elses = connect_github(&world, "code-1", "200").await;
    assert_eq!(someone_elses.status(), 200);
    assert!(
        someone_elses
            .text()
            .contains("cannot see that installation"),
        "{}",
        someone_elses.text()
    );

    let forged = world
        .ama
        .get(
            &world.app,
            "/dashboard/github/setup?installation_id=100&code=code-1&state=00000000-0000-0000-0000-000000000000.1.abcd",
        )
        .await;
    assert!(
        forged.text().contains("was not issued for this workspace"),
        "{}",
        forged.text()
    );

    let pending = world
        .ama
        .get(&world.app, "/dashboard/github/setup?setup_action=request")
        .await;
    assert!(pending.text().contains("owners"), "{}", pending.text());

    assert_eq!(installations(&world).await, 0);
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_api_offers_the_same_flow_and_the_same_refusals() {
    let world = boot().await;
    let base = format!("/api/workspaces/{}", world.ama.slug);

    let status = world.ama.get(&world.app, &format!("{base}/github")).await;
    assert_eq!(status.status(), 200);
    assert_eq!(status.json()["configured"], true);
    assert!(
        status.json()["installations"]
            .as_array()
            .unwrap()
            .is_empty()
    );
    let install_url = status.json()["installUrl"].as_str().unwrap().to_owned();
    let state = install_url.split("state=").nth(1).unwrap().to_owned();

    world.fake.add_code("code-1", &["100"]);
    let installed = world
        .app
        .post_json(
            &format!("{base}/github/installations"),
            json!({ "installationId": "100", "code": "code-1", "state": state }),
            &world.ama.req(),
        )
        .await;
    assert_eq!(installed.status(), 201, "{}", installed.text());
    assert_eq!(installed.json()["account"], "northstar");

    let repositories = world
        .ama
        .get(&world.app, &format!("{base}/github/repositories"))
        .await;
    assert_eq!(
        repositories.json()["repositories"]
            .as_array()
            .unwrap()
            .len(),
        2
    );

    let outside = world
        .app
        .post_json(
            &format!("{base}/projects"),
            json!({ "installationId": "100", "repositoryId": "8" }),
            &world.ama.req(),
        )
        .await;
    assert_eq!(outside.status(), 403, "{}", outside.text());
    assert_eq!(outside.json()["error"], "github_not_visible");

    let created = world
        .app
        .post_json(
            &format!("{base}/projects"),
            json!({ "installationId": "100", "repositoryId": "9", "rootDirectory": "site" }),
            &world.ama.req(),
        )
        .await;
    assert_eq!(created.status(), 201, "{}", created.text());
    assert_eq!(created.json()["project"]["slug"], "docs");
    let listed = world.ama.get(&world.app, &format!("{base}/projects")).await;
    assert_eq!(listed.json()["projects"][0]["slug"], "docs");
}

#[tokio::test]
#[serial_test::file_serial]
async fn without_a_github_app_the_page_says_so() {
    let app = TestApp::boot_with_valkey().await;
    let ama = Person::sign_up(&app, "ama@example.com", "Ama Studio").await;
    let page = ama
        .page(&app, &format!("/{}/new?source=github", ama.slug))
        .await;
    assert!(page.contains("GitHub is not set up"), "{page}");
    let api = ama
        .get(&app, &format!("/api/workspaces/{}/github", ama.slug))
        .await;
    assert_eq!(api.json()["configured"], false);
    assert_eq!(api.json()["installUrl"], serde_json::Value::Null);
}
