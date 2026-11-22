//! `site_previews`: the web tier can ask for a picture and read its workspace's, and
//! only `lens` can record one.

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
const DEPLOYMENT: &str = "00000000-0000-0000-0000-000000000400";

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
             INSERT INTO deployments (id, workspace_id, environment_id, trigger, status, source_branch, started_at, finished_at)
                 VALUES ('{DEPLOYMENT}', '{WORKSPACE}', '{ENVIRONMENT}', 'manual', 'live', 'main', now(), now());"
    ))
    .await
    .expect("owner should insert fixtures");
    (container, database)
}

/// Runs each `;`-separated statement in `sql`, one at a time: a prepared statement
/// holds exactly one. Returns the rows they affected together.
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
async fn the_web_tier_can_ask_for_a_picture_and_nothing_more() {
    let (_container, database) = migrated().await;
    let ask = format!(
        "INSERT INTO site_previews (workspace_id, environment_id) VALUES ('{WORKSPACE}', '{ENVIRONMENT}')"
    );
    assert_eq!(
        as_role(&database, "ryokai_app", WORKSPACE, &ask)
            .await
            .unwrap(),
        1
    );

    for (what, sql) in [
        (
            "a finished picture",
            format!(
                "INSERT INTO site_previews (workspace_id, environment_id, status, object_key, width, height, captured_at)
                 VALUES ('{WORKSPACE}', '{ENVIRONMENT}', 'captured', 'previews/{ENVIRONMENT}/{DEPLOYMENT}.webp', 640, 400, now())"
            ),
        ),
        (
            "one tied to a deployment",
            format!("INSERT INTO site_previews (workspace_id, environment_id, deployment_id) VALUES ('{WORKSPACE}', '{ENVIRONMENT}', '{DEPLOYMENT}')"),
        ),
        ("another workspace's", ask.clone()),
    ] {
        let workspace = if what == "another workspace's" { OTHER } else { WORKSPACE };
        let error = as_role(&database, "ryokai_app", workspace, &sql).await.expect_err(what);
        assert!(error.to_string().contains("row-level security"), "{what}: {error}");
    }

    let update = "UPDATE site_previews SET status = 'captured'";
    let error = as_role(&database, "ryokai_app", WORKSPACE, update)
        .await
        .expect_err("no updates");
    assert!(error.to_string().contains("permission denied"), "{error}");
}

#[tokio::test]
async fn lens_records_one_picture_per_deployment() {
    let (_container, database) = migrated().await;
    let queue = format!(
        "INSERT INTO site_previews (workspace_id, environment_id, deployment_id) VALUES ('{WORKSPACE}', '{ENVIRONMENT}', '{DEPLOYMENT}')"
    );
    let record = format!(
        "{queue};
         UPDATE site_previews SET status = 'captured', object_key = 'previews/{ENVIRONMENT}/{DEPLOYMENT}.webp',
                width = 640, height = 400, captured_at = now()
         WHERE deployment_id = '{DEPLOYMENT}'"
    );
    // One row queued, then the same row recorded.
    assert_eq!(
        as_role(&database, "ryokai_lens", "", &record)
            .await
            .unwrap(),
        2
    );

    let twice = format!("{queue}; {queue}");
    let error = as_role(&database, "ryokai_lens", "", &twice)
        .await
        .expect_err("one per deployment");
    assert!(
        error
            .to_string()
            .contains("site_previews_once_per_deployment"),
        "{error}"
    );

    let without_image = format!("{queue}; UPDATE site_previews SET status = 'captured'");
    let error = as_role(&database, "ryokai_lens", "", &without_image)
        .await
        .expect_err("image required");
    assert!(
        error
            .to_string()
            .contains("site_previews_captured_has_an_image"),
        "{error}"
    );

    let wrong_key = format!(
        "{queue}; UPDATE site_previews SET status = 'captured', object_key = '../../etc/passwd', width = 1, height = 1, captured_at = now()"
    );
    let error = as_role(&database, "ryokai_lens", "", &wrong_key)
        .await
        .expect_err("key shape");
    assert!(
        error.to_string().contains("site_previews_object_key_shape"),
        "{error}"
    );

    let secrets = "SELECT * FROM user_credentials";
    let error = as_role(
        &database,
        "ryokai_lens",
        "",
        &format!("UPDATE workspaces SET name = 'x'; {secrets}"),
    )
    .await
    .expect_err("lens cannot write elsewhere");
    assert!(error.to_string().contains("permission denied"), "{error}");
}
