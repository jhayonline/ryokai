mod support;

use sea_orm::{ConnectionTrait, DbBackend, Statement};

async fn scalar<C: ConnectionTrait>(db: &C, sql: &str) -> String {
    db.query_one_raw(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
        .await
        .expect("query should execute")
        .expect("query should return a row")
        .try_get_by_index::<String>(0)
        .expect("first column should be text")
}

#[tokio::test]
#[serial_test::file_serial]
async fn the_web_process_connects_as_the_non_owner_application_role() {
    let app = support::TestApp::boot().await;
    assert_eq!(
        scalar(app.app_db(), "SELECT current_user::text").await,
        "ryokai_app"
    );
    assert_eq!(
        scalar(
            app.app_db(),
            "SELECT rolbypassrls::text FROM pg_roles WHERE rolname = current_user"
        )
        .await,
        "false"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn unscoped_application_reads_see_no_tenant_rows() {
    let app = support::TestApp::boot().await;
    app.owner()
        .execute_unprepared(
            "INSERT INTO workspaces (name, slug) VALUES ('Owner fixture', 'owner-fixture')",
        )
        .await
        .expect("owner should insert a fixture workspace");
    assert_eq!(
        scalar(app.owner(), "SELECT count(*)::text FROM workspaces").await,
        "1"
    );
    assert_eq!(
        scalar(app.app_db(), "SELECT count(*)::text FROM workspaces").await,
        "0"
    );
}
