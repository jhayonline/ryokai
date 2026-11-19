use ryokai_migration::Migrator;
use sea_orm_migration::MigratorTrait;

#[test]
fn migration_history_keeps_all_versions_in_order() {
    let names = Migrator::migrations()
        .iter()
        .map(|migration| migration.name().to_string())
        .collect::<Vec<_>>();

    assert_eq!(names.len(), 39);
    assert_eq!(
        names.first().map(String::as_str),
        Some("m0001_foundations")
    );
    assert_eq!(
        names.last().map(String::as_str),
        Some("m0039_preview_environments")
    );
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
}

#[test]
fn migration_crate_uses_the_workspace_seaorm_version() {
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.contains("sea-orm-migration.workspace = true"));
    assert!(!manifest.contains("1.1.19"));
}
