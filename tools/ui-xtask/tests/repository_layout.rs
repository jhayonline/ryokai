use std::{fs, path::Path};

fn repo() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("repository root")
}

fn files_with_extension(root: &Path, extension: &str) -> Vec<std::path::PathBuf> {
    let mut matches = Vec::new();
    let Ok(entries) = fs::read_dir(root) else {
        return matches;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            matches.extend(files_with_extension(&path, extension));
        } else if path.extension().is_some_and(|value| value == extension) {
            matches.push(path);
        }
    }

    matches
}

#[test]
fn canonical_web_is_leptos_and_next_is_backend_only() {
    let repo = repo();
    let web = repo.join("apps/web");
    let next = repo.join("apps/next-server");

    assert!(web.join("Cargo.toml").is_file(), "apps/web must be Leptos");
    assert!(!repo.join("apps/web-rs").exists(), "temporary app must be gone");
    assert!(next.join("package.json").is_file(), "Next backend package must exist");
    assert!(next.join("src/app/api").is_dir(), "Next API routes must be retained");
    assert!(next.join("src/server").is_dir(), "Next server modules must be retained");
    assert_eq!(
        files_with_extension(&next.join("src/app/api"), "ts")
            .into_iter()
            .filter(|path| path.file_name().is_some_and(|name| name == "route.ts"))
            .count(),
        38,
        "all Next route handlers must survive the cutover"
    );
    assert!(
        files_with_extension(&next, "tsx").is_empty(),
        "Next UI files must not remain in the backend package"
    );

    let workspace = fs::read_to_string(repo.join("Cargo.toml")).expect("workspace manifest");
    assert!(workspace.contains("apps/web"));
    assert!(!workspace.contains("apps/web-rs"));

    let scripts = fs::read_to_string(repo.join("package.json")).expect("root package");
    assert!(scripts.contains("cargo leptos watch -p ryokai-web-ui"));

    let package = fs::read_to_string(next.join("package.json")).expect("Next package");
    assert!(package.contains("@ryokai/next-server"));
}
