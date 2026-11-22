//! `/api/workspaces/{slug}/github/**`, and creating a project from a repository.

use axum::{
    Json,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use chrono::Utc;
use loco_rs::{app::AppContext, controller::Routes};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{error::Result, workspaces::resolve};
use crate::backend::{
    auth::extract::{CurrentUser, request_context},
    flows,
    integrations::github::Github,
    services::{
        github::{self, Setup},
        projects::ConnectInput,
    },
};

pub fn routes() -> Routes {
    use axum::routing::{get, post};

    Routes::new()
        .add("/api/workspaces/{slug}/github", get(status))
        .add(
            "/api/workspaces/{slug}/github/repositories",
            get(repositories),
        )
        .add("/api/workspaces/{slug}/github/installations", post(install))
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct InstallRequest {
    installation_id: String,
    code: String,
    state: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct ProjectRequest {
    installation_id: String,
    repository_id: String,
    #[serde(default)]
    branch: String,
    #[serde(default)]
    root_directory: String,
}

/// Whether GitHub is connected, and where to connect it.
async fn status(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path(slug): Path<String>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let installations = github::installations(&ctx.db, access.workspace.id, user.user_id).await??;
    let github_client = Github::from_context(&ctx);
    let secret = flows::github_state_secret(&ctx)?;
    // Offered even when something is connected: a workspace can need a second
    // installation for a second organization.
    let install_url = github::install_url(&github_client, &secret, access.workspace.id, Utc::now())
        .await
        .ok();
    let installations: Vec<Value> = installations
        .iter()
        .map(|installation| {
            json!({
                "id": installation.id,
                "installationId": installation.installation_id,
                "account": installation.account_login,
                "accountType": installation.account_type,
                "suspended": installation.suspended,
            })
        })
        .collect();
    Ok(Json(json!({
        "configured": github_client.is_configured(),
        "installations": installations,
        "installUrl": install_url,
    }))
    .into_response())
}

async fn repositories(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path(slug): Path<String>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let github_client = Github::from_context(&ctx);
    let found =
        github::repositories(&ctx.db, &github_client, access.workspace.id, user.user_id).await??;
    let found: Vec<Value> = found
        .iter()
        .map(|repository| {
            json!({
                "id": repository.id,
                "installationId": repository.installation_id,
                "fullName": repository.full_name,
                "defaultBranch": repository.default_branch,
                "private": repository.private,
                "pushedAt": repository.pushed_at,
            })
        })
        .collect();
    Ok(Json(json!({ "repositories": found })).into_response())
}

/// The API form of GitHub's Setup URL, for clients that handle the redirect
/// themselves. The state must have been issued for this workspace.
async fn install(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(body): Json<InstallRequest>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let secret = flows::github_state_secret(&ctx)?;
    if github::verify_state(&secret, &body.state, Utc::now()) != Some(access.workspace.id) {
        return Err(crate::backend::services::Refused::Github(
            crate::backend::services::GithubProblem::BadState,
        )
        .into());
    }
    let setup = Setup {
        installation_id: body.installation_id,
        code: body.code,
        state: body.state,
    };
    let connected =
        flows::complete_github_setup(&ctx, &user, &setup, request_context(&headers)).await??;
    Ok((
        StatusCode::CREATED,
        Json(json!({ "workspace": connected.workspace_slug, "account": connected.account_login })),
    )
        .into_response())
}

/// `POST /api/workspaces/{slug}/projects`: a project, its production environment and
/// its first deployment, from a repository.
pub(super) async fn create_project(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(body): Json<ProjectRequest>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let input = ConnectInput {
        installation_id: body.installation_id,
        repository_id: body.repository_id,
        branch: body.branch,
        root_directory: body.root_directory,
    };
    let connected = flows::connect_project(
        &ctx,
        access.workspace.id,
        &user,
        input,
        request_context(&headers),
    )
    .await??;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "project": {
                "id": connected.project_id,
                "slug": connected.project_slug,
                "environmentId": connected.environment_id,
                "deploymentId": connected.deployment_id,
            }
        })),
    )
        .into_response())
}
