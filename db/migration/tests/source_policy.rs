use std::path::{Path, PathBuf};

fn visit_files(directory: &Path, files: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(directory).expect("source directory should be readable") {
        let path = entry.expect("directory entry should be readable").path();
        if path.is_dir() {
            visit_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

#[test]
fn database_history_contains_no_raw_sql_migration_files() {
    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("migration crate should live under db/migration")
        .to_path_buf();
    let database_root = repository.join("db");
    let postgres_boundary = database_root.join("migration/src/postgres.rs");
    let unprepared_execution = ["execute", "_unprepared"].concat();
    let mut files = Vec::new();
    visit_files(&database_root, &mut files);

    let sql_migrations: Vec<PathBuf> = files
        .iter()
        .filter(|path| {
            path.extension().is_some_and(|extension| extension == "sql")
                && path
                    .components()
                    .any(|component| component.as_os_str() == "migrations")
        })
        .cloned()
        .collect();
    let raw_sql_outside_boundary: Vec<PathBuf> = files
        .iter()
        .filter(|path| path.extension().is_some_and(|extension| extension == "rs"))
        .filter(|path| **path != postgres_boundary)
        .filter(|path| {
            std::fs::read_to_string(path)
                .expect("Rust source should be readable")
                .contains(&unprepared_execution)
        })
        .cloned()
        .collect();

    assert!(
        sql_migrations.is_empty(),
        "legacy SQL migrations remain: {sql_migrations:#?}"
    );
    assert!(
        raw_sql_outside_boundary.is_empty(),
        "raw PostgreSQL execution escaped postgres.rs: {raw_sql_outside_boundary:#?}"
    );
}
