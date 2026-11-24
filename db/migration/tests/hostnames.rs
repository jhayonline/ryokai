//! `hostnames`: the web tier claims a domain and may later remove it or make it
//! primary, but only the controller, having found the TXT record, says it is proved.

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
const CLAIM: &str = "00000000-0000-0000-0000-000000000300";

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
             INSERT INTO hostnames (id, workspace_id, environment_id, hostname, verification_token)
                 VALUES ('{CLAIM}', '{WORKSPACE}', '{ENVIRONMENT}', 'shop.example.com', 'token-1');
             UPDATE hostnames SET verification = 'verified', verified_at = now() WHERE id = '{CLAIM}'"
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
async fn a_verified_domain_can_be_removed_and_made_primary() {
    let (_container, database) = migrated().await;
    for sql in [
        format!("UPDATE hostnames SET \"primary\" = true, updated_at = now() WHERE id = '{CLAIM}'"),
        format!("UPDATE hostnames SET deleted_at = now(), updated_at = now() WHERE id = '{CLAIM}'"),
    ] {
        assert_eq!(
            as_role(&database, "ryokai_app", WORKSPACE, &sql)
                .await
                .unwrap(),
            1,
            "{sql}"
        );
    }
}

#[tokio::test]
async fn the_web_tier_cannot_prove_a_domain_itself() {
    let (_container, database) = migrated().await;
    for sql in [
        "UPDATE hostnames SET verification = 'verified'",
        "UPDATE hostnames SET verified_at = now()",
        "UPDATE hostnames SET certificate = 'issued'",
        "UPDATE hostnames SET hostname = 'bank.example.com'",
        "DELETE FROM hostnames",
    ] {
        let error = as_role(&database, "ryokai_app", WORKSPACE, sql)
            .await
            .expect_err(sql);
        assert!(
            error.to_string().contains("permission denied"),
            "{sql}: {error}"
        );
    }

    // A claim starts unproved, whatever the insert says.
    let forged = format!(
        "INSERT INTO hostnames (workspace_id, environment_id, hostname, verification_token, verification, verified_at)
         VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'www.example.com', 't', 'verified', now())"
    );
    let error = as_role(&database, "ryokai_app", WORKSPACE, &forged)
        .await
        .expect_err("a claim inserted as verified");
    assert!(error.to_string().contains("row-level security"), "{error}");

    let honest = format!(
        "INSERT INTO hostnames (workspace_id, environment_id, hostname, verification_token)
         VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'www.example.com', 't')"
    );
    assert_eq!(
        as_role(&database, "ryokai_app", WORKSPACE, &honest)
            .await
            .unwrap(),
        1
    );

    // Another workspace cannot see or touch the claim at all.
    assert_eq!(
        as_role(
            &database,
            "ryokai_app",
            OTHER,
            &format!("UPDATE hostnames SET deleted_at = now() WHERE id = '{CLAIM}'")
        )
        .await
        .unwrap(),
        0
    );
}
