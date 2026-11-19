use std::{fs, path::Path};

fn repository_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("apps/web has a repository root")
}

#[test]
fn loco_is_pinned_postgres_only_and_ssr_only() {
    let root_manifest = fs::read_to_string(repository_root().join("Cargo.toml"))
        .expect("read the workspace manifest");
    let web_manifest = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"))
        .expect("read the web manifest");

    assert!(root_manifest.contains("loco-rs = { version = \"=1.3.1\""));
    assert!(web_manifest.contains("loco-rs = { workspace = true, optional = true }"));
    assert!(root_manifest.contains("default-features = false"));

    for feature in [
        "auth",
        "auth_session",
        "cli",
        "with-db",
        "db-postgres",
        "compression",
        "mailer",
        "worker_redis",
    ] {
        assert!(
            root_manifest.contains(&format!("\"{feature}\"")),
            "missing required Loco feature {feature}"
        );
    }

    for forbidden in [
        "db-sqlite",
        "generators",
        "cache_inmem",
        "auth_oauth",
        "notifications",
    ] {
        assert!(
            !root_manifest.contains(&format!("\"{forbidden}\"")),
            "forbidden Loco feature {forbidden} is enabled"
        );
    }

    let hydrate = web_manifest
        .split("hydrate = [")
        .nth(1)
        .expect("hydrate feature exists")
        .split(']')
        .next()
        .expect("hydrate feature closes");
    assert!(!hydrate.contains("loco"));
    assert!(!hydrate.contains("sea-orm"));
    assert!(!hydrate.contains("ryokai-migration"));
}

#[test]
fn toolchain_matches_loco_msrv() {
    let toolchain = fs::read_to_string(repository_root().join("rust-toolchain.toml"))
        .expect("read rust-toolchain.toml");
    assert!(toolchain.contains("channel = \"1.94.0\""));
    assert!(toolchain.contains("wasm32-unknown-unknown"));
}
