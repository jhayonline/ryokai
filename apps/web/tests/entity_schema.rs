//! Entities are hand-written against `db/migration`. This test fails when a migration
//! changes a table and its entity is not updated, instead of failing at runtime.

mod support;

use std::collections::BTreeMap;

use ryokai_web_ui::backend::models::{
    artifacts, audit_log_entries, deployment_log_lines, deployments, email_verification_tokens,
    enums::{
        Builder, DeploymentFailureKind, DeploymentStatus, DeploymentTrigger, EnvironmentKind,
        EnvironmentStatus, Framework, GitProvider, LogStream, MemberRole, SleepBlocker,
    },
    environments, git_sources, github_installations, members, password_reset_tokens, projects,
    refresh_tokens, revisions, sessions, user_credentials, users, wallets, workspaces,
};
use sea_orm::{
    ActiveEnum, ColumnTrait, ColumnType, ConnectionTrait, DatabaseConnection, DbBackend,
    EntityTrait, IdenStatic, Iterable, Statement,
};

/// (nullable, coarse PostgreSQL type) per column name.
type Shape = BTreeMap<String, (bool, String)>;

fn coarse(column_type: &ColumnType) -> String {
    match column_type {
        ColumnType::Uuid => "uuid",
        ColumnType::String(_) | ColumnType::Text => "text",
        ColumnType::Integer => "int4",
        ColumnType::BigInteger => "int8",
        ColumnType::Boolean => "bool",
        ColumnType::TimestampWithTimeZone => "timestamptz",
        ColumnType::Binary(_) | ColumnType::VarBinary(_) | ColumnType::Blob => "bytea",
        ColumnType::Json | ColumnType::JsonBinary => "json",
        ColumnType::Enum { .. } => "enum",
        other => panic!("add a coarse mapping for {other:?}"),
    }
    .to_owned()
}

fn entity_shape<E: EntityTrait>() -> Shape {
    E::Column::iter()
        .map(|column| {
            let def = column.def();
            (
                column.as_str().to_owned(),
                (def.is_null(), coarse(def.get_column_type())),
            )
        })
        .collect()
}

async fn table_shape(db: &DatabaseConnection, table: &str) -> Shape {
    let rows = db
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT column_name::text, (is_nullable = 'YES') AS nullable,
                    CASE WHEN data_type = 'USER-DEFINED' THEN 'enum'
                         WHEN udt_name IN ('json', 'jsonb') THEN 'json'
                         ELSE udt_name::text END AS kind
             FROM information_schema.columns
             WHERE table_schema = 'public' AND table_name = $1",
            [table.into()],
        ))
        .await
        .expect("catalog query should run");
    rows.into_iter()
        .map(|row| {
            (
                row.try_get::<String>("", "column_name").unwrap(),
                (
                    row.try_get::<bool>("", "nullable").unwrap(),
                    row.try_get::<String>("", "kind").unwrap(),
                ),
            )
        })
        .collect()
}

async fn assert_matches<E: EntityTrait + Default>(db: &DatabaseConnection) {
    let table = E::default().table_name().to_owned();
    assert_eq!(
        entity_shape::<E>(),
        table_shape(db, &table).await,
        "entity for `{table}` has drifted from the migrated schema"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn identity_and_tenancy_entities_match_the_migrated_schema() {
    let app = support::TestApp::boot().await;
    let db = app.owner();
    assert_matches::<workspaces::Entity>(db).await;
    assert_matches::<users::Entity>(db).await;
    assert_matches::<members::Entity>(db).await;
    assert_matches::<wallets::Entity>(db).await;
    assert_matches::<audit_log_entries::Entity>(db).await;
    assert_matches::<user_credentials::Entity>(db).await;
    assert_matches::<sessions::Entity>(db).await;
    assert_matches::<refresh_tokens::Entity>(db).await;
    assert_matches::<email_verification_tokens::Entity>(db).await;
    assert_matches::<password_reset_tokens::Entity>(db).await;
    assert_matches::<projects::Entity>(db).await;
    assert_matches::<github_installations::Entity>(db).await;
    assert_matches::<git_sources::Entity>(db).await;
    assert_matches::<environments::Entity>(db).await;
    assert_matches::<deployments::Entity>(db).await;
    assert_matches::<revisions::Entity>(db).await;
    assert_matches::<artifacts::Entity>(db).await;
    assert_matches::<deployment_log_lines::Entity>(db).await;
}

/// The Rust enum's values, in declaration order, against PostgreSQL's labels in
/// theirs. Order matters where a type is compared, as `MemberRole` is.
async fn assert_enum<E>(db: &DatabaseConnection)
where
    E: ActiveEnum<Value = String> + Iterable,
{
    let name = E::name().to_string();
    let rust: Vec<String> = E::iter().map(|value| value.to_value()).collect();
    let postgres: Vec<String> = db
        .query_all_raw(Statement::from_string(
            DbBackend::Postgres,
            format!("SELECT unnest(enum_range(NULL::{name}))::text AS label"),
        ))
        .await
        .unwrap()
        .into_iter()
        .map(|row| row.try_get("", "label").unwrap())
        .collect();
    assert_eq!(
        rust, postgres,
        "enum `{name}` has drifted from the migrated schema"
    );
}

#[tokio::test]
#[serial_test::file_serial]
async fn enums_match_the_migrated_schema() {
    let app = support::TestApp::boot().await;
    let db = app.owner();
    assert_enum::<MemberRole>(db).await;
    assert_enum::<GitProvider>(db).await;
    assert_enum::<EnvironmentKind>(db).await;
    assert_enum::<EnvironmentStatus>(db).await;
    assert_enum::<DeploymentTrigger>(db).await;
    assert_enum::<DeploymentFailureKind>(db).await;
    assert_enum::<DeploymentStatus>(db).await;
    assert_enum::<Builder>(db).await;
    assert_enum::<Framework>(db).await;
    assert_enum::<SleepBlocker>(db).await;
    assert_enum::<LogStream>(db).await;
}
