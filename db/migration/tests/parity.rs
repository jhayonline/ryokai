mod support;

use std::path::PathBuf;

use ryokai_migration::Migrator;
use sea_orm_migration::MigratorTrait;

use support::{apply_legacy_sql, catalog_snapshot, connect_owner, postgres};

fn assert_category(name: &str, seaorm: &[String], legacy: &[String]) {
    if seaorm == legacy {
        return;
    }
    let only_seaorm: Vec<&String> = seaorm
        .iter()
        .filter(|item| !legacy.contains(item))
        .collect();
    let only_legacy: Vec<&String> = legacy
        .iter()
        .filter(|item| !seaorm.contains(item))
        .collect();
    panic!(
        "catalog mismatch in {name}\nonly SeaORM ({seaorm_count}): {only_seaorm:#?}\nonly legacy SQL ({legacy_count}): {only_legacy:#?}",
        seaorm_count = only_seaorm.len(),
        legacy_count = only_legacy.len(),
    );
}

#[tokio::test]
async fn seaorm_catalog_matches_legacy_catalog() {
    let legacy_container = postgres().await;
    let seaorm_container = postgres().await;
    let legacy = connect_owner(&legacy_container).await;
    let seaorm = connect_owner(&seaorm_container).await;
    let legacy_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../migrations");

    apply_legacy_sql(&legacy, &legacy_dir)
        .await
        .expect("legacy SQL should apply");
    Migrator::up(&seaorm, None)
        .await
        .expect("SeaORM migrations should apply");

    let legacy_snapshot = catalog_snapshot(&legacy)
        .await
        .expect("legacy catalog should normalize");
    let seaorm_snapshot = catalog_snapshot(&seaorm)
        .await
        .expect("SeaORM catalog should normalize");

    assert_category("tables", &seaorm_snapshot.tables, &legacy_snapshot.tables);
    assert_category(
        "columns",
        &seaorm_snapshot.columns,
        &legacy_snapshot.columns,
    );
    assert_category(
        "constraints",
        &seaorm_snapshot.constraints,
        &legacy_snapshot.constraints,
    );
    assert_category(
        "indexes",
        &seaorm_snapshot.indexes,
        &legacy_snapshot.indexes,
    );
    assert_category("enums", &seaorm_snapshot.enums, &legacy_snapshot.enums);
    assert_category(
        "functions",
        &seaorm_snapshot.functions,
        &legacy_snapshot.functions,
    );
    assert_category(
        "triggers",
        &seaorm_snapshot.triggers,
        &legacy_snapshot.triggers,
    );
    assert_category(
        "policies",
        &seaorm_snapshot.policies,
        &legacy_snapshot.policies,
    );
    assert_category("roles", &seaorm_snapshot.roles, &legacy_snapshot.roles);
    assert_category(
        "table grants",
        &seaorm_snapshot.table_grants,
        &legacy_snapshot.table_grants,
    );
    assert_category(
        "column grants",
        &seaorm_snapshot.column_grants,
        &legacy_snapshot.column_grants,
    );
    assert_category(
        "default privileges",
        &seaorm_snapshot.default_privileges,
        &legacy_snapshot.default_privileges,
    );
    assert_category(
        "fixed seed rows",
        &seaorm_snapshot.fixed_seed_rows,
        &legacy_snapshot.fixed_seed_rows,
    );
}
