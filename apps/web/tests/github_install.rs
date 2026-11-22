//! Connecting a workspace to GitHub, run as `ryokai_app` against the fake GitHub.

mod support;

use chrono::{Duration, Utc};
use ryokai_web_ui::backend::{
    auth::rbac::Capability,
    integrations::github::Github,
    services::{
        GithubProblem, Refused,
        github::{self, Setup},
    },
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use support::fake_github::FakeGithub;

const SECRET: &[u8] = b"a test token signing key";
const OWNER: Uuid = Uuid::from_u128(0x1A);
const ENGINEER: Uuid = Uuid::from_u128(0x1B);
const OBSERVER: Uuid = Uuid::from_u128(0x1C);
const STRANGER: Uuid = Uuid::from_u128(0x2A);
const MINE: Uuid = Uuid::from_u128(0xA);
const THEIRS: Uuid = Uuid::from_u128(0xB);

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
                 ('{OWNER}', 'o@example.com', 'O'), ('{ENGINEER}', 'e@example.com', 'E'),
                 ('{OBSERVER}', 'v@example.com', 'V'), ('{STRANGER}', 's@example.com', 'S');
             INSERT INTO workspaces (id, name, slug) VALUES
                 ('{MINE}', 'Mine', 'mine'), ('{THEIRS}', 'Theirs', 'theirs');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OWNER}', 'owner', now()),
                 ('{MINE}', '{ENGINEER}', 'engineer', now()),
                 ('{MINE}', '{OBSERVER}', 'observer', now()),
                 ('{THEIRS}', '{STRANGER}', 'owner', now());"
        ))
        .await
        .expect("owner should insert fixtures");
    let fake = FakeGithub::start().await;
    fake.add_installation("100", "northstar", vec![]);
    fake.add_installation("200", "someone-else", vec![]);
    let github = Github::new(Some(fake.config()));
    World { app, fake, github }
}

fn setup(installation: &str, code: &str, workspace: Uuid) -> Setup {
    Setup {
        installation_id: installation.to_owned(),
        code: code.to_owned(),
        state: github::sign_state(SECRET, workspace, Utc::now()),
    }
}

async fn count(world: &World, sql: &str) -> i64 {
    world
        .app
        .owner()
        .query_one_raw(Statement::from_string(DbBackend::Postgres, sql))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index(0)
        .unwrap()
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_engineer_connects_an_installation_github_says_they_can_see() {
    let world = boot().await;
    world.fake.add_code("code-1", &["100"]);

    let connected = github::connect(
        world.app.app_db(),
        &world.github,
        SECRET,
        ENGINEER,
        &setup("100", "code-1", MINE),
        None,
    )
    .await
    .unwrap()
    .expect("a visible installation should connect");
    assert_eq!(connected.workspace_slug, "mine");
    assert_eq!(connected.account_login, "northstar");

    // The account name comes from GitHub's answer; nothing in the redirect is used
    // for it.
    let listed = github::installations(world.app.app_db(), MINE, OBSERVER)
        .await
        .unwrap()
        .expect("an observer may see installations");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].installation_id, "100");
    assert_eq!(listed[0].account_login, "northstar");
    assert_eq!(listed[0].account_type, "Organization");
    assert_eq!(
        count(&world, &format!("SELECT count(*) FROM github_installations WHERE connected_by_user_id = '{ENGINEER}'")).await,
        1
    );
    assert_eq!(
        count(
            &world,
            "SELECT count(*) FROM audit_log_entries WHERE action = 'github.connected'"
        )
        .await,
        1
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn someone_elses_installation_cannot_be_attached() {
    let world = boot().await;
    // This person's GitHub account can see installation 100 only.
    world.fake.add_code("code-1", &["100"]);

    let refused = github::connect(
        world.app.app_db(),
        &world.github,
        SECRET,
        OWNER,
        &setup("200", "code-1", MINE),
        None,
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(refused, Refused::Github(GithubProblem::NotVisible));
    assert_eq!(
        count(&world, "SELECT count(*) FROM github_installations").await,
        0
    );
    assert_eq!(
        count(&world, "SELECT count(*) FROM audit_log_entries").await,
        0
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_forged_altered_or_expired_state_is_refused() {
    let world = boot().await;
    world.fake.add_code("code-1", &["100"]);
    let db = world.app.app_db();

    // Issued for a workspace the actor is not in.
    let theirs = github::connect(
        db,
        &world.github,
        SECRET,
        OWNER,
        &setup("100", "code-1", THEIRS),
        None,
    )
    .await
    .unwrap()
    .unwrap_err();
    assert_eq!(theirs, Refused::NotFound);

    let mut altered = setup("100", "code-1", MINE);
    altered.state = altered
        .state
        .replacen(&MINE.to_string(), &THEIRS.to_string(), 1);
    let mut wrong_key = setup("100", "code-1", MINE);
    wrong_key.state = github::sign_state(b"another key", MINE, Utc::now());
    let mut expired = setup("100", "code-1", MINE);
    expired.state = github::sign_state(SECRET, MINE, Utc::now() - Duration::hours(2));
    let mut garbage = setup("100", "code-1", MINE);
    garbage.state = "not.a.state".to_owned();

    for (what, attempt) in [
        ("altered", altered),
        ("wrong key", wrong_key),
        ("expired", expired),
        ("garbage", garbage),
    ] {
        assert_eq!(
            github::connect(db, &world.github, SECRET, OWNER, &attempt, None)
                .await
                .unwrap()
                .unwrap_err(),
            Refused::Github(GithubProblem::BadState),
            "{what}"
        );
    }
    assert_eq!(
        count(&world, "SELECT count(*) FROM github_installations").await,
        0
    );
    assert_eq!(world.fake.requests(), 0, "no code is spent on a bad state");
}

#[tokio::test]
#[serial_test::file_serial]
async fn connecting_again_updates_the_one_row_and_revives_a_removed_one() {
    let world = boot().await;
    world.fake.add_code("code-1", &["100"]);
    world.fake.add_code("code-2", &["100"]);
    let db = world.app.app_db();

    github::connect(
        db,
        &world.github,
        SECRET,
        OWNER,
        &setup("100", "code-1", MINE),
        None,
    )
    .await
    .unwrap()
    .unwrap();
    world
        .app
        .owner()
        .execute_unprepared("UPDATE github_installations SET removed_at = now()")
        .await
        .unwrap();
    assert!(
        github::installations(db, MINE, OWNER)
            .await
            .unwrap()
            .unwrap()
            .is_empty()
    );

    github::connect(
        db,
        &world.github,
        SECRET,
        OWNER,
        &setup("100", "code-2", MINE),
        None,
    )
    .await
    .unwrap()
    .unwrap();
    assert_eq!(
        count(&world, "SELECT count(*) FROM github_installations").await,
        1
    );
    assert_eq!(
        github::installations(db, MINE, OWNER)
            .await
            .unwrap()
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        count(
            &world,
            "SELECT count(*) FROM audit_log_entries WHERE action = 'github.connected'"
        )
        .await,
        2
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_observer_cannot_connect_and_no_code_is_spent() {
    let world = boot().await;
    world.fake.add_code("code-1", &["100"]);
    assert_eq!(
        github::connect(
            world.app.app_db(),
            &world.github,
            SECRET,
            OBSERVER,
            &setup("100", "code-1", MINE),
            None,
        )
        .await
        .unwrap()
        .unwrap_err(),
        Refused::Forbidden(Capability::ProjectCreate)
    );
    assert_eq!(world.fake.requests(), 0);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_rejected_code_and_an_unconfigured_app_are_named() {
    let world = boot().await;
    let db = world.app.app_db();
    assert_eq!(
        github::connect(
            db,
            &world.github,
            SECRET,
            OWNER,
            &setup("100", "forged", MINE),
            None
        )
        .await
        .unwrap()
        .unwrap_err(),
        Refused::Github(GithubProblem::CodeRejected)
    );
    assert_eq!(
        github::connect(
            db,
            &Github::new(None),
            SECRET,
            OWNER,
            &setup("100", "x", MINE),
            None
        )
        .await
        .unwrap()
        .unwrap_err(),
        Refused::Github(GithubProblem::NotConfigured)
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn installations_stay_inside_their_workspace() {
    let world = boot().await;
    world.fake.add_code("code-1", &["100"]);
    let db = world.app.app_db();
    github::connect(
        db,
        &world.github,
        SECRET,
        OWNER,
        &setup("100", "code-1", MINE),
        None,
    )
    .await
    .unwrap()
    .unwrap();

    assert!(
        github::installations(db, THEIRS, STRANGER)
            .await
            .unwrap()
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        github::installations(db, MINE, STRANGER)
            .await
            .unwrap()
            .unwrap_err(),
        Refused::NotFound
    );
}

#[tokio::test]
async fn the_install_link_names_the_app_github_reports_and_carries_a_state() {
    let fake = FakeGithub::start().await;
    let github = Github::new(Some(fake.config()));
    let now = Utc::now();

    let url = github::install_url(&github, SECRET, MINE, now)
        .await
        .unwrap();
    let prefix = format!("{}/apps/ryokai-test/installations/new?state=", fake.url);
    let state = url
        .strip_prefix(&prefix)
        .expect("the link should open the app's install page");
    assert_eq!(github::verify_state(SECRET, state, now), Some(MINE));

    // Asked of GitHub once, then remembered.
    github::install_url(&github, SECRET, MINE, now)
        .await
        .unwrap();
    assert_eq!(fake.requests(), 1);

    assert_eq!(
        github::install_url(&Github::new(None), SECRET, MINE, now).await,
        Err(GithubProblem::NotConfigured)
    );
}

#[tokio::test]
async fn a_configured_slug_that_github_contradicts_offers_no_link() {
    let fake = FakeGithub::start().await;
    let mut config = fake.config();
    // The app id belongs to `ryokai-test`; this names somebody else's app.
    config.app_slug = Some("someone-elses-app".to_owned());
    let github = Github::new(Some(config));
    assert_eq!(
        github::install_url(&github, SECRET, MINE, Utc::now()).await,
        Err(GithubProblem::NotConfigured)
    );

    let mut matching = fake.config();
    matching.app_slug = Some("ryokai-test".to_owned());
    assert!(
        github::install_url(&Github::new(Some(matching)), SECRET, MINE, Utc::now())
            .await
            .is_ok()
    );
}
