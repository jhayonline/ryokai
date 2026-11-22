//! `secret_bundles`: the web tier writes the next version and reads old ones, and
//! can never change or remove a version once written.

mod support;

use ryokai_migration::Migrator;
use sea_orm_migration::{
    MigratorTrait,
    sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, DbErr, Statement, TransactionTrait},
};
use support::{connect_owner, postgres};

const WORKSPACE: &str = "00000000-0000-0000-0000-00000000000a";
const OTHER: &str = "00000000-0000-0000-0000-00000000000b";
const PROJECT: &str = "00000000-0000-0000-0000-000000000100";
const ENVIRONMENT: &str = "00000000-0000-0000-0000-000000000200";

async fn migrated() -> (support::TestDatabase, DatabaseConnection) {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    Migrator::up(&database, None)
        .await
        .expect("migrations should apply");
    run(&database, &format!(
            "INSERT INTO workspaces (id, name, slug) VALUES ('{WORKSPACE}', 'Mine', 'mine'), ('{OTHER}', 'Other', 'other');
             INSERT INTO projects (id, workspace_id, name, slug) VALUES ('{PROJECT}', '{WORKSPACE}', 'web', 'web');
             INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, root_directory, region)
                 VALUES ('{ENVIRONMENT}', '{PROJECT}', '{WORKSPACE}', 'production', 'production', 'main', '', 'accra-1');
             INSERT INTO secret_bundles (workspace_id, environment_id, version, encrypted_values, key_count)
                 VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 1, decode(repeat('00', 40), 'hex'), 1)"
    ))
    .await
    .expect("owner should insert fixtures");
    (container, database)
}

async fn run<C: ConnectionTrait>(connection: &C, sql: &str) -> Result<u64, DbErr> {
    let mut affected = 0;
    for statement in sql.split(';').map(str::trim).filter(|s| !s.is_empty()) {
        affected += connection
            .execute_raw(Statement::from_string(
                DbBackend::Postgres,
                statement.to_owned(),
            ))
            .await?
            .rows_affected();
    }
    Ok(affected)
}

/// Runs `sql` as `role`, scoped to `workspace`, in a transaction that is rolled back.
async fn as_role(
    database: &DatabaseConnection,
    role: &str,
    workspace: &str,
    sql: &str,
) -> Result<u64, DbErr> {
    let transaction = database.begin().await?;
    run(&transaction, &format!("SET ROLE {role}")).await?;
    run(
        &transaction,
        &format!("SELECT set_config('ryokai.workspace_id', '{workspace}', true)"),
    )
    .await?;
    let result = run(&transaction, sql).await;
    transaction.rollback().await?;
    result
}

#[tokio::test]
async fn the_web_tier_adds_versions_and_never_changes_one() {
    let (_container, database) = migrated().await;
    let next = format!(
        "INSERT INTO secret_bundles (workspace_id, environment_id, version, encrypted_values, key_count)
         VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 2, decode(repeat('11', 40), 'hex'), 2)"
    );
    assert_eq!(
        as_role(&database, "ryokai_app", WORKSPACE, &next)
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        as_role(
            &database,
            "ryokai_app",
            WORKSPACE,
            "SELECT * FROM secret_bundles"
        )
        .await
        .unwrap(),
        1
    );

    for sql in [
        "UPDATE secret_bundles SET key_count = 5",
        "DELETE FROM secret_bundles",
    ] {
        let error = as_role(&database, "ryokai_app", WORKSPACE, sql)
            .await
            .expect_err(sql);
        assert!(
            error.to_string().contains("permission denied"),
            "{sql}: {error}"
        );
    }

    let error = as_role(&database, "ryokai_app", OTHER, &next)
        .await
        .expect_err("another workspace's environment");
    assert!(error.to_string().contains("row-level security"), "{error}");
}
