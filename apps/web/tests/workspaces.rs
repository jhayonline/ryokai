//! Creating and renaming workspaces, run as `ryokai_app`.

mod support;

use ryokai_web_ui::backend::{
    auth::rbac::Capability,
    services::{Refused, workspaces},
};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};

const OWNER: Uuid = Uuid::from_u128(0x1A);
const MAINTAINER: Uuid = Uuid::from_u128(0x1B);
const ENGINEER: Uuid = Uuid::from_u128(0x1C);
const STRANGER: Uuid = Uuid::from_u128(0x2A);
const MINE: Uuid = Uuid::from_u128(0xA);
const THEIRS: Uuid = Uuid::from_u128(0xB);

async fn boot() -> support::TestApp {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO users (id, email, name) VALUES
                 ('{OWNER}', 'o@example.com', 'O'), ('{MAINTAINER}', 'm@example.com', 'M'),
                 ('{ENGINEER}', 'e@example.com', 'E'), ('{STRANGER}', 's@example.com', 'S');
             INSERT INTO workspaces (id, name, slug) VALUES
                 ('{MINE}', 'Mine', 'mine'), ('{THEIRS}', 'Theirs', 'theirs');
             INSERT INTO members (workspace_id, user_id, role, accepted_at) VALUES
                 ('{MINE}', '{OWNER}', 'owner', now()),
                 ('{MINE}', '{MAINTAINER}', 'maintainer', now()),
                 ('{MINE}', '{ENGINEER}', 'engineer', now()),
                 ('{THEIRS}', '{STRANGER}', 'owner', now());"
        ))
        .await
        .expect("owner should insert fixtures");
    app
}

async fn scalar(app: &support::TestApp, sql: &str) -> i64 {
    app.owner()
        .query_one_raw(Statement::from_string(DbBackend::Postgres, sql))
        .await
        .unwrap()
        .unwrap()
        .try_get_by_index(0)
        .unwrap()
}

async fn name_of(app: &support::TestApp, id: Uuid) -> String {
    app.owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!("SELECT name FROM workspaces WHERE id = '{id}'"),
        ))
        .await
        .unwrap()
        .unwrap()
        .try_get("", "name")
        .unwrap()
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_second_workspace_is_complete_and_listed_after_the_first() {
    let app = boot().await;
    let created = workspaces::create_for(app.app_db(), OWNER, "  Mine  ", None)
        .await
        .unwrap()
        .expect("a valid name should create a workspace");

    assert_eq!(created.name, "Mine");
    assert_ne!(created.slug, "mine", "the slug must not collide");

    let id = created.id;
    assert_eq!(
        scalar(&app, &format!("SELECT count(*) FROM members WHERE workspace_id = '{id}' AND user_id = '{OWNER}' AND role = 'owner' AND accepted_at IS NOT NULL")).await,
        1
    );
    assert_eq!(
        scalar(
            &app,
            &format!("SELECT count(*) FROM wallets WHERE workspace_id = '{id}'")
        )
        .await,
        1
    );
    assert_eq!(
        scalar(&app, &format!("SELECT count(*) FROM audit_log_entries WHERE workspace_id = '{id}' AND action = 'workspace.created'")).await,
        1
    );

    let slugs: Vec<String> = workspaces::list_for(app.app_db(), OWNER)
        .await
        .unwrap()
        .into_iter()
        .map(|workspace| workspace.slug)
        .collect();
    assert_eq!(slugs, ["mine".to_owned(), created.slug]);
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_empty_name_creates_nothing() {
    let app = boot().await;
    let before = scalar(&app, "SELECT count(*) FROM workspaces").await;
    let refused = workspaces::create_for(app.app_db(), OWNER, "   ", None)
        .await
        .unwrap()
        .expect_err("an empty name should be refused");
    let Refused::Invalid(fields) = refused else {
        panic!("expected a field problem, got {refused:?}");
    };
    assert_eq!(fields[0].field, "name");
    assert_eq!(
        scalar(&app, "SELECT count(*) FROM workspaces").await,
        before
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_maintainer_renames_and_the_slug_stays() {
    let app = boot().await;
    let renamed = workspaces::rename(app.app_db(), MINE, MAINTAINER, " Northstar ", None)
        .await
        .unwrap()
        .expect("a maintainer may rename");
    assert_eq!(renamed.name, "Northstar");
    assert_eq!(renamed.slug, "mine");
    assert_eq!(name_of(&app, MINE).await, "Northstar");

    let row = app
        .owner()
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            format!(
                "SELECT actor_user_id, before->>'name' AS was, after->>'name' AS now
                 FROM audit_log_entries
                 WHERE workspace_id = '{MINE}' AND action = 'workspace.updated'"
            ),
        ))
        .await
        .unwrap()
        .expect("the rename should be audited");
    assert_eq!(
        row.try_get::<Uuid>("", "actor_user_id").unwrap(),
        MAINTAINER
    );
    assert_eq!(row.try_get::<String>("", "was").unwrap(), "Mine");
    assert_eq!(row.try_get::<String>("", "now").unwrap(), "Northstar");
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_engineer_cannot_rename() {
    let app = boot().await;
    let refused = workspaces::rename(app.app_db(), MINE, ENGINEER, "Northstar", None)
        .await
        .unwrap()
        .expect_err("an engineer may not rename");
    assert_eq!(refused, Refused::Forbidden(Capability::WorkspaceUpdate));
    assert_eq!(name_of(&app, MINE).await, "Mine");
    assert_eq!(
        scalar(
            &app,
            "SELECT count(*) FROM audit_log_entries WHERE action = 'workspace.updated'"
        )
        .await,
        0
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn someone_elses_workspace_cannot_be_renamed() {
    let app = boot().await;
    let refused = workspaces::rename(app.app_db(), THEIRS, OWNER, "Taken over", None)
        .await
        .unwrap()
        .expect_err("a non-member may not rename");
    assert_eq!(refused, Refused::NotFound);
    assert_eq!(name_of(&app, THEIRS).await, "Theirs");
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_invalid_new_name_is_reported() {
    let app = boot().await;
    let refused = workspaces::rename(app.app_db(), MINE, OWNER, &"x".repeat(81), None)
        .await
        .unwrap()
        .expect_err("an overlong name should be refused");
    assert!(matches!(refused, Refused::Invalid(ref fields) if fields[0].field == "name"));
    assert_eq!(name_of(&app, MINE).await, "Mine");
}
