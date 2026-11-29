//! Reading a repository to work out how it builds.
//!
//! A shallow clone into a temporary directory, a bounded walk of the tree, and the
//! contents of the two or three files detection actually parses. Nothing in the
//! repository is executed — not a script, not a hook, not a Makefile — because this
//! runs in the worker rather than in the build sandbox.
//!
//! The build Job clones again, pinned to the commit read here, rather than sharing
//! this checkout. That is one extra
//! shallow clone, accepted deliberately: sharing it would mean the worker handing a
//! writable volume to the sandbox, and the sandbox is the one thing that executes
//! customer code.

use crate::detect::Repository;
use crate::github::GitAuth;
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};
use tokio::process::Command;

/// Files detection parses rather than merely notices.
const READ_FILES: [&str; 4] = [
    "package.json",
    "Procfile",
    "composer.json",
    ".python-version",
];

/// How deep the walk goes.
///
/// Every signal detection looks for is at the build root or one level down
/// (`config/application.rb`, `shop/wsgi.py`). Going deeper costs time on a large
/// repository and finds only vendored copies that would mislead it.
const MAX_DEPTH: usize = 3;

/// A ceiling on how many paths are collected, so a repository with a committed
/// node_modules cannot exhaust memory here.
const MAX_ENTRIES: usize = 20_000;

/// The largest file worth reading. A package.json beyond this is not one.
const MAX_READ_BYTES: u64 = 512 * 1024;

#[derive(Debug)]
pub struct Checkout {
    directory: PathBuf,
    pub commit: String,
    pub subject: String,
    pub repository: Repository,
}

impl Checkout {
    /// Shallow-clones a single branch and reads what detection needs.
    ///
    /// `auth`, for a private repository, goes to git as a header setting on the
    /// command line, never through a shell and never into the checkout's config.
    pub async fn fetch(
        clone_url: &str,
        auth: Option<&GitAuth>,
        branch: &str,
        root_directory: &str,
    ) -> Result<Self> {
        let directory = std::env::temp_dir().join(format!("ryokai-forge-{}", uuid::Uuid::new_v4()));

        let clone = Command::new("git")
            // Only the credentials given here: no credential helper (a developer's
            // keychain would quietly answer for a repository the app cannot read),
            // and no prompt, which would wait forever for a person who is not there.
            .args(["-c", "credential.helper="])
            .env("GIT_TERMINAL_PROMPT", "0")
            .args(auth.map(GitAuth::git_args).into_iter().flatten())
            .args([
                "clone",
                "--depth",
                "1",
                "--single-branch",
                "--branch",
                branch,
                clone_url,
            ])
            .arg(&directory)
            .output()
            .await
            .context("running git clone")?;

        if !clone.status.success() {
            // The URL may contain a token, so git's own message is not passed through
            // verbatim to anything a customer reads; the caller turns this into one
            // line about the repository being unreachable.
            let _ = tokio::fs::remove_dir_all(&directory).await;
            bail!("could not clone {branch}");
        }

        let commit = git_output(&directory, &["rev-parse", "HEAD"]).await?;
        let subject = git_output(&directory, &["log", "-1", "--pretty=%s"])
            .await
            .unwrap_or_default();

        let root = if root_directory.is_empty() {
            directory.clone()
        } else {
            directory.join(root_directory.trim_matches('/'))
        };

        if !root.is_dir() {
            let _ = tokio::fs::remove_dir_all(&directory).await;
            bail!("the directory {root_directory} does not exist in this repository");
        }

        let repository = read_tree(&root).await?;

        Ok(Self {
            directory,
            commit,
            subject,
            repository,
        })
    }

    /// Removes the checkout. Called explicitly rather than on drop, because deleting a
    /// directory is async and a Drop that blocks is worse than one that is forgotten.
    pub async fn discard(self) {
        if let Err(error) = tokio::fs::remove_dir_all(&self.directory).await {
            tracing::warn!(path = %self.directory.display(), %error, "could not remove checkout");
        }
    }
}

async fn git_output(directory: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(directory)
        .args(args)
        .output()
        .await
        .context("running git")?;

    if !output.status.success() {
        bail!("git {} failed", args.join(" "));
    }

    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
}

/// Collects the paths detection looks at, plus the contents of the few it parses.
async fn read_tree(root: &Path) -> Result<Repository> {
    let mut paths = Vec::new();
    let mut queue = vec![(root.to_path_buf(), 0usize)];

    while let Some((directory, depth)) = queue.pop() {
        if depth > MAX_DEPTH || paths.len() >= MAX_ENTRIES {
            continue;
        }

        let mut entries = match tokio::fs::read_dir(&directory).await {
            Ok(entries) => entries,
            Err(_) => continue,
        };

        while let Ok(Some(entry)) = entries.next_entry().await {
            let path = entry.path();
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_string();

            // Nothing in here is a signal about the project, and node_modules alone
            // can be a hundred thousand paths.
            if matches!(
                name.as_str(),
                ".git" | "node_modules" | "vendor" | "target" | ".venv"
            ) {
                continue;
            }

            let is_dir = entry.file_type().await.map(|t| t.is_dir()).unwrap_or(false);
            if is_dir {
                queue.push((path.clone(), depth + 1));
            } else {
                paths.push(relative.to_string_lossy().to_string());
            }
        }
    }

    let mut repository = Repository::new(paths.clone());

    for name in READ_FILES {
        if !paths.iter().any(|path| path == name) {
            continue;
        }

        let path = root.join(name);
        let within_limit = tokio::fs::metadata(&path)
            .await
            .map(|meta| meta.len() <= MAX_READ_BYTES)
            .unwrap_or(false);

        if !within_limit {
            continue;
        }

        if let Ok(contents) = tokio::fs::read_to_string(&path).await {
            repository = repository.with_file(name, &contents);
        }
    }

    Ok(repository)
}
