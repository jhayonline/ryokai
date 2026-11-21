//! Listing repositories and creating a project from one, run as `ryokai_app` against
//! the fake GitHub.

mod support;

use ryokai_web_ui::backend::{
    auth::rbac::Capability,
    integrations::github::Github,
    services::{
        GithubProblem, Refused, github,
        projects::{self, ConnectInput},
    },
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use support::fake_github::{FakeGithub, FakeRepository};

const OWNER: Uuid = Uuid::from_u128(0x1A);
const OBSERVER: Uuid = Uuid::from_u128(0x1C);
const STRANGER: Uuid = Uuid::from_u128(0x2A);
const MINE: Uuid = Uuid::from_u128(0xA);
const THEIRS: Uuid = Uuid::from_u128(0xB);
const REGION: &str = "accra-1";

struct World {
    app: support::TestApp,
    fake: FakeGithub,
    github: Github,
}

async fn boot() -> World {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OWNER}', 'o@example.com', 'O'), ('{OBSERVER}', 'v@example.com', 'V'),
                 ('{STRANGER}', 's@example.com', 'S');
             INSERT INTO workspaces (id, name, slug) VALUES
                 ('{MINE}', 'Mine', 'mine'), ('{THEIRS}', 'Theirs', 'theirs');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OWNER}', 'owner', now()),
                 ('{MINE}', '{OBSERVER}', 'observer', now()),
                 ('{THEIRS}', '{STRANGER}', 'owner', now());
             INSERT INTO github_installations
                 (workspace_id, installation_id, account_login, account_type) VALUES
                 ('{MINE}', '100', 'northstar', 'Organization'),
                 ('{THEIRS}', '200', 'someone-else', 'Organization');"
        ))
        .await
        .expect("owner should insert fixtures");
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
    let github = Github::new(Some(fake.config()));
    World { app, fake, github }
}

fn input(installation: &str, repository: &str) -> ConnectInput {
    ConnectInput {
        installation_id: installation.to_owned(),
        repository_id: repository.to_owned(),
        branch: String::new(),
        root_directory: String::new(),
    }
}

async fn count(world: &World, table: &str) -> i64 {
    world
        .app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!("SELECT count(*) FROM {table}"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index(0)
        .unwrap()
}

async fn nothing_written(world: &World) {
    for table in ["projects", "git_sources", "environments", "deployments"] {
        assert_eq!(count(world, table).await, 0, "{table}");
    }
    assert_eq!(count(world, "audit_log_entries").await, 0);
}

#[tokio::test]
#[serial_test::file_serial]
async fn connecting_builds_a_project_an_environment_and_a_queued_deployment() {
    let world = boot().await;
    let connected = projects::connect(
        world.app.app_db(),
        &world.github,
        MINE,
        OWNER,
        input("100", "7"),
        REGION,
        None,
    )
    .await
    .unwrap()
    .expect("a repository of the workspace's installation should connect");
    assert_eq!(connected.project_slug, "web");

    let row = world
        .app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!(
                "SELECT p.name, g.repository_full_name, g.repository_id, e.kind::text AS kind,
                        e.branch, e.region, d.status::text AS status, d.trigger::text AS trigger,
                        d.source_commit, d.source_message
                 FROM projects p
                 JOIN git_sources g ON g.project_id = p.id
                 JOIN environments e ON e.project_id = p.id
                 JOIN deployments d ON d.environment_id = e.id
                 WHERE p.id = '{}' AND e.id = '{}' AND d.id = '{}'",
                connected.project_id, connected.environment_id, connected.deployment_id
            ),
        ))
        .await
        .unwrap()
        .expect("all four rows should exist and join up");
    let text = |column: &str| row.try_get::<String>("", column).unwrap();
    assert_eq!(text("name"), "web");
    assert_eq!(text("repository_full_name"), "northstar/web");
    assert_eq!(text("repository_id"), "7");
    assert_eq!(text("kind"), "production");
    assert_eq!(text("branch"), "main", "the repository's default branch");
    assert_eq!(text("region"), REGION);
    assert_eq!(text("status"), "queued");
    assert_eq!(text("trigger"), "manual");
    assert_eq!(text("source_commit").len(), 40);
    assert_eq!(text("source_message"), "Head of main");

    for table in ["projects", "git_sources", "environments", "deployments"] {
        assert_eq!(count(&world, table).await, 1, "{table}");
    }
    let listed = projects::list(world.app.app_db(), MINE, OBSERVER)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(listed[0].slug, "web");
    assert_eq!(
        count(
            &world,
            "audit_log_entries WHERE action = 'project.connected'"
        )
        .await,
        1
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn slugs_are_kept_unique_and_reserved_words_are_fine_for_projects() {
    let world = boot().await;
    let db = world.app.app_db();
    let connect = |repository: &'static str| {
        projects::connect(
            db,
            &world.github,
            MINE,
            OWNER,
            input("100", repository),
            REGION,
            None,
        )
    };
    connect("7").await.unwrap().unwrap();
    let second = connect("7").await.unwrap().unwrap();
    assert!(
        second.project_slug.starts_with("web-"),
        "{}",
        second.project_slug
    );
    assert_eq!(connect("9").await.unwrap().unwrap().project_slug, "docs");
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_repository_outside_the_workspaces_installations_is_refused() {
    let world = boot().await;
    let db = world.app.app_db();
    // Repository 8 exists, but installation 100 cannot see it.
    assert_eq!(
        projects::connect(
            db,
            &world.github,
            MINE,
            OWNER,
            input("100", "8"),
            REGION,
            None
        )
        .await
        .unwrap()
        .unwrap_err(),
        Refused::Github(GithubProblem::NotVisible)
    );
    // Installation 200 is real, but belongs to another workspace.
    assert_eq!(
        projects::connect(
            db,
            &world.github,
            MINE,
            OWNER,
            input("200", "8"),
            REGION,
            None
        )
        .await
        .unwrap()
        .unwrap_err(),
        Refused::Github(GithubProblem::NotVisible)
    );
    nothing_written(&world).await;
}

#[tokio::test]
#[serial_test::file_serial]
async fn github_failing_writes_nothing() {
    let world = boot().await;
    world.fake.fail(true);
    assert_eq!(
        projects::connect(
            world.app.app_db(),
            &world.github,
            MINE,
            OWNER,
            input("100", "7"),
            REGION,
            None,
        )
        .await
        .unwrap()
        .unwrap_err(),
        Refused::Github(GithubProblem::Unavailable)
    );
    nothing_written(&world).await;
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_observer_cannot_create_a_project() {
    let world = boot().await;
    assert_eq!(
        projects::connect(
            world.app.app_db(),
            &world.github,
            MINE,
            OBSERVER,
            input("100", "7"),
            REGION,
            None,
        )
        .await
        .unwrap()
        .unwrap_err(),
        Refused::Forbidden(Capability::ProjectCreate)
    );
    nothing_written(&world).await;
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_branch_and_root_directory_are_checked() {
    let world = boot().await;
    let db = world.app.app_db();
    let attempt = |branch: &str, root: &str| {
        let mut chosen = input("100", "7");
        chosen.branch = branch.to_owned();
        chosen.root_directory = root.to_owned();
        projects::connect(db, &world.github, MINE, OWNER, chosen, REGION, None)
    };

    let missing = attempt("missing", "").await.unwrap().unwrap_err();
    assert!(
        matches!(missing, Refused::Invalid(ref f) if f[0].field == "branch"),
        "{missing:?}"
    );
    for root in [
        "../elsewhere",
        "apps/../../etc",
        "a//b",
        "./web",
        "back\\slash",
    ] {
        let refused = attempt("", root).await.unwrap().unwrap_err();
        assert!(
            matches!(refused, Refused::Invalid(ref f) if f[0].field == "root_directory"),
            "{root}: {refused:?}"
        );
    }
    nothing_written(&world).await;

    let connected = attempt("develop", " /apps/web/ ").await.unwrap().unwrap();
    let row = world
        .app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!(
                "SELECT branch, root_directory FROM environments WHERE id = '{}'",
                connected.environment_id
            ),
        ))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(row.try_get::<String>("", "branch").unwrap(), "develop");
    assert_eq!(
        row.try_get::<String>("", "root_directory").unwrap(),
        "apps/web"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn repositories_come_from_live_installations_and_a_vanished_one_is_retired() {
    let world = boot().await;
    // GitHub has never heard of installation 300.
    world
        .app
        .owner()
        .execute_unprepared(&format!(
            "INSERT INTO github_installations
                 (workspace_id, installation_id, account_login, account_type)
             VALUES ('{MINE}', '300', 'gone', 'User')"
        ))
        .await
        .unwrap();

    let found = github::repositories(world.app.app_db(), &world.github, MINE, OWNER)
        .await
        .unwrap()
        .unwrap();
    let names: Vec<&str> = found.iter().map(|r| r.full_name.as_str()).collect();
    assert_eq!(names, ["northstar/docs", "northstar/web"]);
    assert!(found.iter().all(|r| r.installation_id == "100"));

    assert_eq!(
        count(
            &world,
            "github_installations WHERE installation_id = '300' AND removed_at IS NOT NULL"
        )
        .await,
        1
    );
    assert_eq!(
        github::repositories(world.app.app_db(), &world.github, MINE, OBSERVER)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::Forbidden(Capability::ProjectCreate)
    );
}
