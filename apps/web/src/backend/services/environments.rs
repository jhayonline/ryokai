//! An environment's build settings: the branch it deploys, the folder it builds, and
//! the page a release must answer before the site is switched to it.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};
use serde_json::json;

use super::{
    GithubProblem, Refused, RequestContext,
    accounts::FieldError,
    audit::{self, AuditAction, AuditEntry},
    deployments,
    workspaces::role_in,
};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
    integrations::github::{Github, GithubError},
};

/// What the settings form changes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BuildSettings {
    pub branch: String,
    /// Relative to the repository root; empty for the root itself.
    pub root_directory: String,
    /// A path on the site, such as `/ready`; empty to check only that it starts.
    pub release_check_path: String,
}

impl BuildSettings {
    /// Trims each, and drops slashes at either end of the folder, so `/site/` and
    /// `site` are the same folder.
    #[must_use]
    pub fn normalized(branch: &str, root_directory: &str, release_check_path: &str) -> Self {
        Self {
            branch: branch.trim().to_owned(),
            root_directory: root_directory.trim().trim_matches('/').to_owned(),
            release_check_path: release_check_path.trim().to_owned(),
        }
    }
}

/// Why a branch name cannot be right, before asking GitHub.
#[must_use]
pub fn branch_complaint(branch: &str) -> Option<&'static str> {
    if branch.is_empty() {
        Some("Name the branch to deploy.")
    } else if branch.len() > 255
        || branch.starts_with('-')
        || branch.contains("..")
        || branch.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        Some("That is not a branch name Git allows.")
    } else {
        None
    }
}

/// Why a folder cannot be built from: it must stay inside the repository.
#[must_use]
pub fn folder_complaint(folder: &str) -> Option<&'static str> {
    if folder.is_empty() {
        return None;
    }
    if folder.len() > 255
        || folder.contains('\\')
        || folder.chars().any(char::is_control)
        || folder
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        Some("Use a folder inside the repository, such as site or apps/web.")
    } else {
        None
    }
}

/// Why a release check page cannot be asked for, as the `release_check_path`
/// constraints would refuse it. A path on this site only: `//host` is another one.
#[must_use]
pub fn release_check_complaint(path: &str) -> Option<&'static str> {
    if path.is_empty() {
        return None;
    }
    if path.len() > 255
        || !path.starts_with('/')
        || path.starts_with("//")
        || !path.chars().all(|c| c.is_ascii_graphic())
    {
        Some("Use a path on your site that starts with /, such as /ready.")
    } else {
        None
    }
}

fn invalid(field: &'static str, message: String) -> Refused {
    Refused::Invalid(vec![FieldError { field, message }])
}

/// Saves the branch, folder and release check page for the next deploy.
///
/// A changed branch is checked against GitHub first, outside any transaction, so a
/// typo is refused now rather than failing the next build. Returns whether anything
/// changed.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn update_build(
    db: &DatabaseConnection,
    github: &Github,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    settings: BuildSettings,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<bool, Refused>> {
    let mut problems = Vec::new();
    if let Some(complaint) = branch_complaint(&settings.branch) {
        problems.push(FieldError {
            field: "branch",
            message: complaint.to_owned(),
        });
    }
    if let Some(complaint) = folder_complaint(&settings.root_directory) {
        problems.push(FieldError {
            field: "root_directory",
            message: complaint.to_owned(),
        });
    }
    if let Some(complaint) = release_check_complaint(&settings.release_check_path) {
        problems.push(FieldError {
            field: "release_check_path",
            message: complaint.to_owned(),
        });
    }
    if !problems.is_empty() {
        return Ok(Err(Refused::Invalid(problems)));
    }

    // Who may, and where the code comes from, before anything is asked of GitHub.
    {
        let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
        let Some(role) = role_in(&tx, workspace_id, actor).await? else {
            return Ok(Err(Refused::NotFound));
        };
        if let Err(forbidden) = rbac::require(role, Capability::EnvironmentDeploy) {
            return Ok(Err(Refused::Forbidden(forbidden.0)));
        }
        tx.commit().await?;
    }
    let Some(source) = deployments::source(db, workspace_id, actor, environment_id).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if source.branch != settings.branch {
        match github
            .head_commit(
                &source.installation_id,
                &source.repository_full_name,
                &settings.branch,
            )
            .await
        {
            Ok(_) => {}
            Err(GithubError::NotFound) => {
                return Ok(Err(invalid(
                    "branch",
                    format!(
                        "There is no branch called {} in {}.",
                        settings.branch, source.repository_full_name
                    ),
                )));
            }
            Err(GithubError::NotConfigured | GithubError::Misconfigured) => {
                return Ok(Err(Refused::Github(GithubProblem::NotConfigured)));
            }
            Err(_) => return Ok(Err(Refused::Github(GithubProblem::Unavailable))),
        }
    }

    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(current) = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT branch, root_directory, release_check_path FROM environments
             WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL
             FOR UPDATE",
            [environment_id.into(), workspace_id.into()],
        ))
        .await?
    else {
        return Ok(Err(Refused::NotFound));
    };
    let before = BuildSettings {
        branch: current.try_get("", "branch")?,
        root_directory: current.try_get("", "root_directory")?,
        release_check_path: current.try_get("", "release_check_path")?,
    };
    if before == settings {
        tx.commit().await?;
        return Ok(Ok(false));
    }
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE environments
             SET branch = $1, root_directory = $2, release_check_path = $5,
                 updated_at = now()
             WHERE id = $3 AND workspace_id = $4",
            [
                settings.branch.clone().into(),
                settings.root_directory.clone().into(),
                environment_id.into(),
                workspace_id.into(),
                settings.release_check_path.clone().into(),
            ],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::EnvironmentUpdated,
            subject_type: "Environment",
            subject_id: Some(environment_id),
            before: Some(json!({
                "branch": before.branch,
                "root_directory": before.root_directory,
                "release_check_path": before.release_check_path,
            })),
            after: Some(json!({
                "branch": settings.branch,
                "root_directory": settings.root_directory,
                "release_check_path": settings.release_check_path,
            })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(true))
}
