//! Entities are hand-written against `db/migration`. This test fails when a migration
//! changes a table and its entity is not updated, instead of failing at runtime.

mod support;

use std::collections::BTreeMap;

use ryokai_web_ui::backend::models::{
    audit_log_entries, email_verification_tokens, members, password_reset_tokens, projects,
    refresh_tokens, sessions, user_credentials, users, wallets, workspaces,
};
use sea_orm::{
    ColumnTrait, ColumnType, ConnectionTrait, DatabaseConnection, DbBackend, EntityTrait,
    IdenStatic, Iterable, Statement,
};

/// (nullable, coarse PostgreSQL type) per column name.
type Shape = BTreeMap<String, (bool, String)>;

fn coarse(column_type: &ColumnType) -> String {
    match column_type {
        ColumnType::Uuid => "uuid",
        ColumnType::String(_) | ColumnType::Text => "text",
        ColumnType::BigInteger => "int8",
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
}
