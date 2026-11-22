mod support;

use ryokai_migration::{
    Migrator,
    cli::{Command, run},
};
use sea_orm_migration::{
    MigrationName, MigrationTrait, MigratorTrait, SchemaManager,
    async_trait::async_trait,
    prelude::DbErr,
    sea_orm::{
        ConnectionTrait, DatabaseConnection, DbBackend, Statement, TransactionTrait,
        sea_query::{Alias, ColumnDef, Table},
    },
};

use support::{catalog_snapshot, connect_owner, owner_url, postgres};

async fn execute_sql<C>(connection: &C, sql: &str) -> Result<(), DbErr>
where
    C: ConnectionTrait,
{
    connection
        .execute_raw(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
        .await
        .map(|_| ())
}

async fn count(database: &DatabaseConnection, query: &str) -> i64 {
    database
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            query.to_owned(),
        ))
        .await
        .expect("catalog query should run")
        .expect("catalog count should return a row")
        .try_get("", "count")
        .expect("catalog count should be an integer")
}

struct BrokenMigration;

impl MigrationName for BrokenMigration {
    fn name(&self) -> &str {
        "m0001_broken"
    }
}

#[async_trait]
impl MigrationTrait for BrokenMigration {
    async fn up(&self, manager: &SchemaManager) -> Result<(), DbErr> {
        manager
            .create_table(
                Table::create()
                    .table(Alias::new("should_rollback"))
                    .col(
                        ColumnDef::new(Alias::new("id"))
                            .integer()
                            .not_null()
                            .primary_key(),
                    )
                    .to_owned(),
            )
            .await?;
        execute_sql(manager.get_connection(), "CREATE TABL deliberately_invalid").await?;
        Ok(())
    }

    async fn down(&self, _manager: &SchemaManager) -> Result<(), DbErr> {
        Ok(())
    }
}

struct BrokenMigrator;

#[async_trait]
impl MigratorTrait for BrokenMigrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![Box::new(BrokenMigration)]
    }
}

#[tokio::test]
async fn existing_role_with_wrong_attributes_fails_closed() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    execute_sql(&database, "CREATE ROLE ryokai_app SUPERUSER LOGIN")
        .await
        .expect("unsafe pre-existing role should be created for the test");

    let error = Migrator::up(&database, None)
        .await
        .expect_err("migration must reject an unsafe pre-existing role")
        .to_string();

    assert!(error.contains("unexpected security attributes"), "{error}");
    assert!(error.contains("superuser"), "{error}");
    assert!(error.contains("true"), "{error}");
}

#[tokio::test]
async fn successful_predecessors_survive_a_failing_successor() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    execute_sql(&database, "CREATE ROLE ryokai_steward SUPERUSER LOGIN")
        .await
        .expect("unsafe later role should be created for the test");

    let error = run(Command::Up, &owner_url(&container).await)
        .await
        .expect_err("migration 0034 should reject the unsafe steward")
        .to_string();
    assert!(error.contains("ryokai_steward"), "{error}");

    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'workspaces'").await,
        1,
        "migration 0002 should remain committed"
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM seaql_migrations"
        )
        .await,
        33,
        "only the fully applied predecessors should be recorded"
    );
}

#[tokio::test]
async fn failed_migration_is_atomic() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    BrokenMigrator::install(&database)
        .await
        .expect("ledger should install before the failing transaction");

    BrokenMigrator::up(&database, None)
        .await
        .expect_err("invalid DDL should fail the migration");

    assert_eq!(
        count(&database, "SELECT count(*)::bigint AS count FROM information_schema.tables WHERE table_schema = 'public' AND table_name = 'should_rollback'").await,
        0
    );
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM seaql_migrations"
        )
        .await,
        0
    );
}

#[tokio::test]
async fn up_is_idempotent_and_records_exact_history() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    Migrator::up(&database, None)
        .await
        .expect("first migration run should succeed");
    let first = catalog_snapshot(&database)
        .await
        .expect("first catalog should normalize");

    Migrator::up(&database, None)
        .await
        .expect("second migration run should be a no-op");
    let second = catalog_snapshot(&database)
        .await
        .expect("second catalog should normalize");

    assert_eq!(second, first);
    assert_eq!(
        count(
            &database,
            "SELECT count(*)::bigint AS count FROM seaql_migrations"
        )
        .await,
        40
    );
}

#[tokio::test]
async fn unscoped_application_role_fails_closed() {
    let container = postgres().await;
    let database = connect_owner(&container).await;
    Migrator::up(&database, None)
        .await
        .expect("migrations should apply");
    execute_sql(
        &database,
        "INSERT INTO workspaces (id, name, slug) VALUES ('00000000-0000-0000-0000-000000000001', 'Visible only when scoped', 'scoped')",
    )
        .await
        .expect("owner should create the fixture workspace");

    let transaction = database.begin().await.expect("transaction should begin");
    execute_sql(&transaction, "SET ROLE ryokai_app")
        .await
        .expect("owner should assume the application role");
    let visible: i64 = transaction
        .query_one_raw(Statement::from_string(
            DbBackend::Postgres,
            "SELECT count(*)::bigint AS count FROM workspaces".to_owned(),
        ))
        .await
        .expect("unscoped read should execute")
        .expect("count should return a row")
        .try_get("", "count")
        .expect("count should be an integer");
    assert_eq!(visible, 0);

    let insert_error = execute_sql(
        &transaction,
        "INSERT INTO workspaces (id, name, slug) VALUES ('00000000-0000-0000-0000-000000000002', 'Must fail', 'must-fail')",
    )
        .await
        .expect_err("unscoped application writes must fail");
    assert!(
        insert_error.to_string().contains("row-level security"),
        "{insert_error}"
    );
    transaction
        .rollback()
        .await
        .expect("failed transaction should roll back");
}
