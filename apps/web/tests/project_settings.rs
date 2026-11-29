//! Changing an environment's branch and build folder, checked against a fake GitHub.

mod support;

use ryokai_web_ui::backend::{
    auth::rbac::Capability,
    integrations::github::Github,
    services::{
        GithubProblem, Refused,
        environments::{self, BuildSettings},
    },
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use support::{
    TestApp,
    fake_github::{FakeGithub, FakeRepository},
};

const OWNER: Uuid = Uuid::from_u128(0x1A);
const ENGINEER: Uuid = Uuid::from_u128(0x1C);
const OBSERVER: Uuid = Uuid::from_u128(0x1B);
const MINE: Uuid = Uuid::from_u128(0xA);
const WEB: Uuid = Uuid::from_u128(0x100);
const WEB_ENV: Uuid = Uuid::from_u128(0x200);

struct World {
    app: TestApp,
    fake: FakeGithub,
    github: Github,
}

async fn boot() -> World {
    let app = TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OWNER}', 'o@example.com', 'O'), ('{ENGINEER}', 'e@example.com', 'E'),
                 ('{OBSERVER}', 'v@example.com', 'V');
             INSERT INTO workspaces (id, name, slug) VALUES ('{MINE}', 'Mine', 'mine');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OWNER}', 'owner', now()), ('{MINE}', '{ENGINEER}', 'engineer', now()),
                 ('{MINE}', '{OBSERVER}', 'observer', now());
             INSERT INTO projects (id, workspace_id, name, slug) VALUES ('{WEB}', '{MINE}', 'web', 'web');
             INSERT INTO git_sources (project_id, workspace_id, provider, installation_id, repository_id, repository_full_name, default_branch)
                 VALUES ('{WEB}', '{MINE}', 'github', '100', '7', 'northstar/web', 'main');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{WEB_ENV}', '{WEB}', '{MINE}', 'production', 'production', 'main', '', 'accra-1');"
        ))
        .await
        .unwrap();
    let fake = FakeGithub::start().await;
    fake.add_installation(
        "100",
        "northstar",
        vec![FakeRepository::new(7, "northstar/web")],
    );
    let github = Github::new(Some(fake.config()));
    World { app, fake, github }
}

impl World {
    async fn save(&self, actor: Uuid, branch: &str, folder: &str) -> Result<bool, Refused> {
        self.save_with(actor, branch, folder, "").await
    }

    async fn save_with(
        &self,
        actor: Uuid,
        branch: &str,
        folder: &str,
        page: &str,
    ) -> Result<bool, Refused> {
        environments::update_build(
            self.app.app_db(),
            &self.github,
            MINE,
            actor,
            WEB_ENV,
            BuildSettings::normalized(branch, folder, page),
            None,
        )
        .await
        .unwrap()
    }

    async fn stored(&self) -> (String, String) {
        let row = self
            .app
            .owner()
            .query_one_raw(Statement::from_string(
                DbBackend::Postgres,
                format!("SELECT branch, root_directory FROM environments WHERE id = '{WEB_ENV}'"),
            ))
            .await
            .unwrap()
            .unwrap();
        (
            row.try_get("", "branch").unwrap(),
            row.try_get("", "root_directory").unwrap(),
        )
    }
}

fn message(refused: Result<bool, Refused>) -> String {
    match refused {
        Err(Refused::Invalid(problems)) => problems
            .iter()
            .map(|p| format!("{}: {}", p.field, p.message))
            .collect::<Vec<_>>()
            .join("; "),
        other => panic!("expected a validation refusal, got {other:?}"),
    }
}

#[tokio::test]
async fn a_branch_that_exists_is_saved_and_audited() {
    let world = boot().await;
    assert_eq!(
        world.save(ENGINEER, "release", "/apps/site/").await,
        Ok(true)
    );
    assert_eq!(
        world.stored().await,
        ("release".to_owned(), "apps/site".to_owned())
    );

    let audit = world
        .app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT before->>'branch' || ' -> ' || (after->>'branch') || ' ' || (after->>'root_directory') AS change
             FROM audit_log_entries WHERE action = 'environment.updated'",
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<String>("", "change")
        .unwrap();
    assert_eq!(audit, "main -> release apps/site");

    // Saving the same again changes nothing and asks GitHub nothing.
    let asked = world.fake.requests();
    assert_eq!(
        world.save(ENGINEER, "release", "apps/site").await,
        Ok(false)
    );
    assert_eq!(world.fake.requests(), asked);
}

#[tokio::test]
async fn a_branch_github_does_not_know_is_refused_by_name() {
    let world = boot().await;
    let said = message(world.save(OWNER, "missing", "").await);
    assert_eq!(
        said,
        "branch: There is no branch called missing in northstar/web."
    );
    assert_eq!(world.stored().await, ("main".to_owned(), String::new()));
}

#[tokio::test]
async fn bad_names_and_folders_are_refused_before_asking_github() {
    let world = boot().await;
    for (branch, folder, expected) in [
        ("", "", "branch: Name the branch to deploy."),
        (
            "has space",
            "",
            "branch: That is not a branch name Git allows.",
        ),
        ("a..b", "", "branch: That is not a branch name Git allows."),
        (
            "main",
            "../elsewhere",
            "root_directory: Use a folder inside the repository",
        ),
        (
            "main",
            "site/./x",
            "root_directory: Use a folder inside the repository",
        ),
        (
            "main",
            "a//b",
            "root_directory: Use a folder inside the repository",
        ),
    ] {
        let said = message(world.save(OWNER, branch, folder).await);
        assert!(said.starts_with(expected), "{branch:?} {folder:?}: {said}");
    }
    assert_eq!(world.fake.requests(), 0);
}

#[tokio::test]
async fn an_observer_cannot_change_it_and_github_being_down_is_said_plainly() {
    let world = boot().await;
    assert_eq!(
        world.save(OBSERVER, "release", "").await,
        Err(Refused::Forbidden(Capability::EnvironmentDeploy))
    );
    world.fake.fail(true);
    assert_eq!(
        world.save(OWNER, "release", "").await,
        Err(Refused::Github(GithubProblem::Unavailable))
    );
    // Only the folder changed: GitHub is not needed, so it still saves.
    assert_eq!(world.save(OWNER, "main", "site").await, Ok(true));
}

#[tokio::test]
async fn a_release_check_page_is_saved_audited_and_removed() {
    let world = boot().await;
    let stored = || async {
        world
            .app
            .owner()
            .query_one_raw(Statement::from_string(
                DbBackend::Postgres,
                format!("SELECT release_check_path FROM environments WHERE id = '{WEB_ENV}'"),
            ))
            .await
            .unwrap()
            .unwrap()
            .try_get::<String>("", "release_check_path")
            .unwrap()
    };

    let save = |page: &'static str| world.save_with(ENGINEER, "main", "", page);
    assert_eq!(save(" /ready?deep=1 ").await, Ok(true));
    assert_eq!(stored().await, "/ready?deep=1");
    assert_eq!(save("/ready?deep=1").await, Ok(false));
    assert_eq!(save("").await, Ok(true));
    assert_eq!(stored().await, "");

    let changes = world
        .app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT string_agg(before->>'release_check_path' || '>' || (after->>'release_check_path'), ' ' ORDER BY created_at) AS changes
             FROM audit_log_entries WHERE action = 'environment.updated'",
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get::<String>("", "changes")
        .unwrap();
    assert_eq!(changes, ">/ready?deep=1 /ready?deep=1>");
}

#[tokio::test]
async fn only_a_path_on_the_site_can_be_a_release_check_page() {
    let world = boot().await;
    let long = format!("/{}", "a".repeat(255));
    for page in [
        "ready",
        "https://example.com/ready",
        "//example.com/ready",
        "/two words",
        "/line\nbreak",
        "/caf\u{e9}",
        long.as_str(),
    ] {
        assert!(
            message(world.save_with(ENGINEER, "main", "", page).await)
                .starts_with("release_check_path: "),
            "{page:?}"
        );
    }

    // What is accepted is what the database accepts, up to the longest.
    let longest = format!("/{}", "a".repeat(254));
    for page in ["/", "/ready", "/~ready/%20?a=b&c=d", longest.as_str()] {
        assert_eq!(
            world.save_with(ENGINEER, "main", "", page).await,
            Ok(true),
            "{page:?}"
        );
    }
}
