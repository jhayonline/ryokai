//! The RLS transaction gate, exercised as the real `ryokai_app` role.

mod support;

use ryokai_web_ui::backend::db::{Scope, identity, scope};
use sea_orm::{
    ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, DbErr, Statement,
    prelude::Uuid,
};

const WORKSPACE_A: Uuid = Uuid::from_u128(0xA);
const WORKSPACE_B: Uuid = Uuid::from_u128(0xB);
const USER_A: Uuid = Uuid::from_u128(0x1A);

async fn fixtures(app: &support::TestApp) {
    app.owner()
        .execute_unprepared(&format!(
            "INSERT INTO workspaces (id, name, slug) VALUES
                 ('{WORKSPACE_A}', 'Alpha', 'alpha'), ('{WORKSPACE_B}', 'Bravo', 'bravo');
             INSERT INTO users (id, email, name) VALUES ('{USER_A}', 'a@example.com', 'A');
             INSERT INTO members (workspace_id, user_id, role, accepted_at)
                 VALUES ('{WORKSPACE_A}', '{USER_A}', 'owner', now());
             INSERT INTO wallets (workspace_id) VALUES ('{WORKSPACE_A}'), ('{WORKSPACE_B}');"
        ))
        .await
        .expect("owner should insert fixtures");
}

async fn count<C: ConnectionTrait>(db: &C, sql: &str) -> i64 {
    db.query_one_raw(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
        .await
        .expect("count should execute")
        .expect("count should return a row")
        .try_get_by_index::<i64>(0)
        .expect("count should be bigint")
}

async fn setting<C: ConnectionTrait>(db: &C, name: &str) -> Option<String> {
    db.query_one_raw(Statement::from_string(
        DbBackend::Postgres,
        format!("SELECT nullif(current_setting('{name}', true), '') AS value"),
    ))
    .await
    .expect("setting query should execute")
    .expect("setting query should return a row")
    .try_get::<Option<String>>("", "value")
    .expect("setting should be text")
}

fn is_rls_violation(error: &DbErr) -> bool {
    error.to_string().contains("row-level security")
}

#[tokio::test]
#[serial_test::file_serial]
async fn an_empty_scope_sees_and_writes_no_tenant_rows() {
    let app = support::TestApp::boot().await;
    fixtures(&app).await;

    let tx = scope::begin(app.app_db(), Scope::none()).await.unwrap();
    for table in [
        "workspaces",
        "members",
        "wallets",
        "projects",
        "audit_log_entries",
    ] {
        assert_eq!(
            count(tx.conn(), &format!("SELECT count(*) FROM {table}")).await,
            0,
            "{table} must be empty without scope"
        );
    }
    let error = tx
        .conn()
        .execute_unprepared("INSERT INTO workspaces (name, slug) VALUES ('Nope', 'nope')")
        .await
        .expect_err("an unscoped insert must be refused");
    assert!(is_rls_violation(&error), "{error}");
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_workspace_scope_sees_only_that_workspace() {
    let app = support::TestApp::boot().await;
    fixtures(&app).await;

    let tx = scope::begin(app.app_db(), Scope::workspace(WORKSPACE_A, USER_A))
        .await
        .unwrap();
    assert_eq!(count(tx.conn(), "SELECT count(*) FROM wallets").await, 1);
    assert_eq!(
        count(
            tx.conn(),
            &format!("SELECT count(*) FROM wallets WHERE workspace_id = '{WORKSPACE_B}'")
        )
        .await,
        0
    );
    let renamed = tx
        .conn()
        .execute_unprepared(&format!(
            "UPDATE workspaces SET name = 'Taken' WHERE id = '{WORKSPACE_B}'"
        ))
        .await
        .unwrap();
    assert_eq!(
        renamed.rows_affected(),
        0,
        "another workspace must not be writable"
    );

    let error = tx
        .conn()
        .execute_unprepared(&format!(
            "INSERT INTO members (workspace_id, user_id, role) VALUES ('{WORKSPACE_B}', '{USER_A}', 'owner')"
        ))
        .await
        .expect_err("joining another workspace must be refused");
    assert!(is_rls_violation(&error), "{error}");
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_user_scope_sees_only_their_own_memberships() {
    let app = support::TestApp::boot().await;
    fixtures(&app).await;

    let tx = scope::begin(app.app_db(), Scope::user(USER_A))
        .await
        .unwrap();
    assert_eq!(count(tx.conn(), "SELECT count(*) FROM workspaces").await, 1);
    assert_eq!(count(tx.conn(), "SELECT count(*) FROM members").await, 1);
    assert_eq!(count(tx.conn(), "SELECT count(*) FROM wallets").await, 0);
}

#[tokio::test]
#[serial_test::file_serial]
async fn scope_does_not_outlive_its_transaction_on_a_pooled_connection() {
    let app = support::TestApp::boot().await;
    fixtures(&app).await;

    let mut options = ConnectOptions::new(app.app_role_url());
    options.max_connections(1).min_connections(1);
    let pool: DatabaseConnection = Database::connect(options).await.unwrap();

    let tx = scope::begin(&pool, Scope::workspace(WORKSPACE_A, USER_A))
        .await
        .unwrap();
    assert_eq!(
        setting(tx.conn(), "ryokai.workspace_id").await,
        Some(WORKSPACE_A.to_string())
    );
    tx.commit().await.unwrap();

    assert_eq!(setting(&pool, "ryokai.workspace_id").await, None);
    assert_eq!(setting(&pool, "ryokai.user_id").await, None);
    assert_eq!(count(&pool, "SELECT count(*) FROM wallets").await, 0);
}

#[tokio::test]
#[serial_test::file_serial]
async fn a_dropped_transaction_rolls_back_and_leaves_no_scope() {
    let app = support::TestApp::boot().await;
    fixtures(&app).await;

    let mut options = ConnectOptions::new(app.app_role_url());
    options.max_connections(1).min_connections(1);
    let pool: DatabaseConnection = Database::connect(options).await.unwrap();

    {
        let tx = scope::begin(&pool, Scope::workspace(WORKSPACE_A, USER_A))
            .await
            .unwrap();
        tx.conn()
            .execute_unprepared("UPDATE workspaces SET name = 'Uncommitted'")
            .await
            .unwrap();
    }

    assert_eq!(setting(&pool, "ryokai.workspace_id").await, None);
    assert_eq!(
        count(
            app.owner(),
            "SELECT count(*) FROM workspaces WHERE name = 'Uncommitted'"
        )
        .await,
        0
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn rescoping_creates_a_workspace_under_its_own_scope() {
    let app = support::TestApp::boot().await;
    fixtures(&app).await;
    let new_workspace = Uuid::from_u128(0xC);

    let tx = scope::begin(app.app_db(), Scope::user(USER_A))
        .await
        .unwrap();
    tx.rescope(Scope::workspace(new_workspace, USER_A))
        .await
        .unwrap();
    let created = count(
        tx.conn(),
        &format!(
            "WITH created AS (INSERT INTO workspaces (id, name, slug)
                 VALUES ('{new_workspace}', 'Charlie', 'charlie') RETURNING id)
             SELECT count(*) FROM created"
        ),
    )
    .await;
    assert_eq!(created, 1);
    tx.commit().await.unwrap();

    assert_eq!(
        count(
            app.owner(),
            "SELECT count(*) FROM workspaces WHERE slug = 'charlie'"
        )
        .await,
        1
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_identity_path_reads_credentials_but_no_tenant_rows() {
    let app = support::TestApp::boot().await;
    fixtures(&app).await;

    let tx = identity::begin(app.app_db()).await.unwrap();
    assert_eq!(count(tx.conn(), "SELECT count(*) FROM users").await, 1);
    assert_eq!(count(tx.conn(), "SELECT count(*) FROM workspaces").await, 0);
    assert_eq!(setting(tx.conn(), "ryokai.workspace_id").await, None);
}
