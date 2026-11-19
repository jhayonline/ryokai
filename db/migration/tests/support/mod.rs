#![allow(dead_code)]

use ryokai_migration::Migrator;
use sea_orm_migration::{
    MigratorTrait,
    sea_orm::{ConnectionTrait, Database, DatabaseConnection, DbBackend, DbErr, Statement},
};
use std::path::Path;
use testcontainers::{ContainerAsync, ImageExt, runners::AsyncRunner};
use testcontainers_modules::postgres::Postgres;

pub struct TestDatabase {
    container: ContainerAsync<Postgres>,
}

pub async fn postgres() -> TestDatabase {
    let container = Postgres::default()
        .with_tag("18-alpine")
        .start()
        .await
        .expect("PostgreSQL 18 test container should start");
    TestDatabase { container }
}

pub async fn connect_owner(database: &TestDatabase) -> DatabaseConnection {
    let host = database
        .container
        .get_host()
        .await
        .expect("container host should resolve");
    let port = database
        .container
        .get_host_port_ipv4(5432)
        .await
        .expect("PostgreSQL port should be mapped");
    let admin = Database::connect(format!(
        "postgres://postgres:postgres@{host}:{port}/postgres"
    ))
    .await
    .expect("admin connection should succeed");
    admin
        .execute_unprepared("CREATE DATABASE ryokai")
        .await
        .expect("isolated test database should be created");
    Database::connect(format!("postgres://postgres:postgres@{host}:{port}/ryokai"))
        .await
        .expect("owner connection should succeed")
}

pub async fn apply_through(database: &DatabaseConnection, count: u32) {
    Migrator::up(database, Some(count))
        .await
        .expect("migrations should apply");
}

pub async fn apply_legacy_sql(
    database: &DatabaseConnection,
    migration_dir: &Path,
) -> Result<(), DbErr> {
    let mut migrations = std::fs::read_dir(migration_dir)
        .map_err(|error| DbErr::Custom(format!("read {}: {error}", migration_dir.display())))?
        .map(|entry| {
            entry
                .map(|entry| entry.path())
                .map_err(|error| DbErr::Custom(format!("read migration entry: {error}")))
        })
        .collect::<Result<Vec<_>, _>>()?;
    migrations.retain(|path| path.extension().is_some_and(|extension| extension == "sql"));
    migrations.sort();

    for path in migrations {
        let sql = std::fs::read_to_string(&path)
            .map_err(|error| DbErr::Custom(format!("read {}: {error}", path.display())))?;
        database.execute_unprepared(&sql).await.map_err(|error| {
            DbErr::Custom(format!(
                "apply legacy migration {}: {error}",
                path.display()
            ))
        })?;
    }
    Ok(())
}

#[derive(Debug, Eq, PartialEq)]
pub struct CatalogSnapshot {
    pub tables: Vec<String>,
    pub columns: Vec<String>,
    pub constraints: Vec<String>,
    pub indexes: Vec<String>,
    pub enums: Vec<String>,
    pub functions: Vec<String>,
    pub triggers: Vec<String>,
    pub policies: Vec<String>,
    pub roles: Vec<String>,
    pub table_grants: Vec<String>,
    pub column_grants: Vec<String>,
    pub default_privileges: Vec<String>,
    pub fixed_seed_rows: Vec<String>,
}

async fn signatures(database: &DatabaseConnection, sql: &str) -> Result<Vec<String>, DbErr> {
    database
        .query_all(Statement::from_string(DbBackend::Postgres, sql.to_owned()))
        .await?
        .into_iter()
        .map(|row| row.try_get("", "signature"))
        .collect()
}

pub async fn catalog_snapshot(database: &DatabaseConnection) -> Result<CatalogSnapshot, DbErr> {
    let tables = signatures(database, r#"
        SELECT concat_ws('|', c.relname, c.relrowsecurity::text, c.relforcerowsecurity::text) AS signature
        FROM pg_class c
        JOIN pg_namespace n ON n.oid = c.relnamespace
        WHERE n.nspname = 'public' AND c.relkind IN ('r', 'p') AND c.relname <> 'seaql_migrations'
        ORDER BY c.relname
    "#).await?;
    let columns = signatures(
        database,
        r#"
        SELECT concat_ws('|', table_name, ordinal_position::text, column_name, udt_name,
                         is_nullable, coalesce(column_default, '')) AS signature
        FROM information_schema.columns
        WHERE table_schema = 'public' AND table_name <> 'seaql_migrations'
        ORDER BY table_name, ordinal_position
    "#,
    )
    .await?;
    let constraints = signatures(
        database,
        r#"
        SELECT concat_ws('|', c.relname, con.conname, con.contype::text,
                         pg_get_constraintdef(con.oid, true)) AS signature
        FROM pg_constraint con
        JOIN pg_class c ON c.oid = con.conrelid
        JOIN pg_namespace n ON n.oid = c.relnamespace
        WHERE n.nspname = 'public' AND c.relname <> 'seaql_migrations'
        ORDER BY c.relname, con.conname
    "#,
    )
    .await?;
    let indexes = signatures(
        database,
        r#"
        SELECT concat_ws('|', tablename, indexname, indexdef) AS signature
        FROM pg_indexes
        WHERE schemaname = 'public' AND tablename <> 'seaql_migrations'
        ORDER BY tablename, indexname
    "#,
    )
    .await?;
    let enums = signatures(
        database,
        r#"
        SELECT concat_ws('|', t.typname, e.enumsortorder::text, e.enumlabel) AS signature
        FROM pg_type t
        JOIN pg_namespace n ON n.oid = t.typnamespace
        JOIN pg_enum e ON e.enumtypid = t.oid
        WHERE n.nspname = 'public'
        ORDER BY t.typname, e.enumsortorder
    "#,
    )
    .await?;
    let functions = signatures(
        database,
        r#"
        SELECT concat_ws('|', p.proname, pg_get_function_identity_arguments(p.oid),
                         pg_get_function_result(p.oid), l.lanname, p.provolatile::text,
                         p.prosecdef::text,
                         regexp_replace(btrim(p.prosrc), '[[:space:]]+', ' ', 'g')) AS signature
        FROM pg_proc p
        JOIN pg_namespace n ON n.oid = p.pronamespace
        JOIN pg_language l ON l.oid = p.prolang
        WHERE n.nspname = 'public'
        ORDER BY p.proname, pg_get_function_identity_arguments(p.oid)
    "#,
    )
    .await?;
    let triggers = signatures(
        database,
        r#"
        SELECT concat_ws('|', c.relname, t.tgname, pg_get_triggerdef(t.oid, true)) AS signature
        FROM pg_trigger t
        JOIN pg_class c ON c.oid = t.tgrelid
        JOIN pg_namespace n ON n.oid = c.relnamespace
        WHERE n.nspname = 'public' AND NOT t.tgisinternal
        ORDER BY c.relname, t.tgname
    "#,
    )
    .await?;
    let policies = signatures(
        database,
        r#"
        SELECT concat_ws('|', tablename, policyname, permissive, roles::text, cmd,
                         coalesce(qual, ''), coalesce(with_check, '')) AS signature
        FROM pg_policies
        WHERE schemaname = 'public'
        ORDER BY tablename, policyname
    "#,
    )
    .await?;
    let roles = signatures(
        database,
        r#"
        SELECT concat_ws('|', rolname, rolsuper::text, rolbypassrls::text, rolcreatedb::text,
                         rolcreaterole::text, rolinherit::text, rolcanlogin::text) AS signature
        FROM pg_roles
        WHERE rolname LIKE 'ryokai\_%' ESCAPE '\'
        ORDER BY rolname
    "#,
    )
    .await?;
    let table_grants = signatures(
        database,
        r#"
        SELECT concat_ws('|', grantee, table_name, privilege_type, is_grantable) AS signature
        FROM information_schema.table_privileges
        WHERE table_schema = 'public' AND grantee LIKE 'ryokai\_%' ESCAPE '\'
          AND table_name <> 'seaql_migrations'
        ORDER BY grantee, table_name, privilege_type, is_grantable
    "#,
    )
    .await?;
    let column_grants = signatures(database, r#"
        SELECT concat_ws('|', grantee, table_name, column_name, privilege_type, is_grantable) AS signature
        FROM information_schema.column_privileges
        WHERE table_schema = 'public' AND grantee LIKE 'ryokai\_%' ESCAPE '\'
          AND table_name <> 'seaql_migrations'
        ORDER BY grantee, table_name, column_name, privilege_type, is_grantable
    "#).await?;
    let default_privileges = signatures(database, r#"
        SELECT concat_ws('|', coalesce(n.nspname, ''), d.defaclobjtype::text,
                         grantee.rolname, privileges.privilege_type, privileges.is_grantable::text) AS signature
        FROM pg_default_acl d
        LEFT JOIN pg_namespace n ON n.oid = d.defaclnamespace
        CROSS JOIN LATERAL aclexplode(d.defaclacl) privileges
        JOIN pg_roles grantee ON grantee.oid = privileges.grantee
        WHERE grantee.rolname LIKE 'ryokai\_%' ESCAPE '\'
        ORDER BY coalesce(n.nspname, ''), d.defaclobjtype, grantee.rolname,
                 privileges.privilege_type, privileges.is_grantable
    "#).await?;

    Ok(CatalogSnapshot {
        tables,
        columns,
        constraints,
        indexes,
        enums,
        functions,
        triggers,
        policies,
        roles,
        table_grants,
        column_grants,
        default_privileges,
        // The legacy history contains no fixed seed INSERTs. Keep this field in the
        // comparison so adding one requires an explicit parity query here.
        fixed_seed_rows: Vec::new(),
    })
}
