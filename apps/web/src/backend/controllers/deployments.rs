//! `/api/workspaces/{slug}/deployments/**`, environments' deploy and rollback, and a
//! project's detail.

use axum::{
    Json,
    extract::{Path, Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
};
use loco_rs::{app::AppContext, controller::Routes};
use sea_orm::prelude::{DateTimeWithTimeZone, Uuid};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{error::Result, workspaces::resolve};
use crate::backend::{
    auth::extract::{CurrentUser, request_context},
    flows,
    services::{
        deployments::{self, DeploymentRow},
        projects,
    },
};

pub fn routes() -> Routes {
    use axum::routing::{get, post};

    Routes::new()
        .add("/api/workspaces/{slug}/projects/{project}", get(project))
        .add("/api/workspaces/{slug}/deployments", get(list))
        .add("/api/workspaces/{slug}/deployments/{id}", get(detail))
        .add("/api/workspaces/{slug}/deployments/{id}/log", get(log))
        .add(
            "/api/workspaces/{slug}/environments/{environment}/revisions",
            get(revisions),
        )
        .add(
            "/api/workspaces/{slug}/environments/{environment}/deployments",
            post(deploy),
        )
        .add(
            "/api/workspaces/{slug}/environments/{environment}/rollback",
            post(roll_back),
        )
}

#[derive(Deserialize)]
struct ListQuery {
    project: Option<String>,
    before: Option<Uuid>,
}

#[derive(Deserialize)]
struct LogQuery {
    after: Option<i32>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RollbackRequest {
    revision_id: Uuid,
}

fn timestamp(value: &DateTimeWithTimeZone) -> String {
    value.to_rfc3339()
}

fn row_json(row: &DeploymentRow) -> Value {
    json!({
        "id": row.id,
        "project": { "slug": row.project_slug, "name": row.project_name },
        "environment": { "id": row.environment_id, "name": row.environment_name },
        "status": row.status,
        "trigger": row.trigger,
        "branch": row.branch,
        "commit": row.commit,
        "message": row.message,
        "framework": row.framework,
        "failureReason": row.failure_reason,
        "queuedAt": timestamp(&row.queued_at),
        "finishedAt": row.finished_at.as_ref().map(timestamp),
    })
}

async fn project(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path((slug, project)): Path<(String, String)>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let found = projects::detail(&ctx.db, access.workspace.id, user.user_id, &project).await??;
    Ok(Json(json!({
        "project": {
            "id": found.id,
            "name": found.name,
            "slug": found.slug,
            "repository": found.repository,
            "branch": found.branch,
            "region": found.region,
            "environmentId": found.environment_id,
            "status": found.status,
            "url": found.public_url,
            "activeVersion": found.active_version,
            "publishedAt": found.published_at.as_ref().map(timestamp),
        }
    }))
    .into_response())
}

async fn list(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path(slug): Path<String>,
    Query(query): Query<ListQuery>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let page = deployments::list(
        &ctx.db,
        access.workspace.id,
        user.user_id,
        query.project.as_deref(),
        query.before,
    )
    .await??;
    let rows: Vec<Value> = page.rows.iter().map(row_json).collect();
    Ok(Json(json!({ "deployments": rows, "next": page.next })).into_response())
}

async fn detail(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path((slug, id)): Path<(String, Uuid)>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let found = deployments::detail(&ctx.db, access.workspace.id, user.user_id, id).await??;
    let mut body = row_json(&found.row);
    body["startedAt"] = json!(found.started_at.as_ref().map(timestamp));
    body["buildStartedAt"] = json!(found.build_started_at.as_ref().map(timestamp));
    body["buildFinishedAt"] = json!(found.build_finished_at.as_ref().map(timestamp));
    body["revision"] = json!(found.revision_version);
    Ok(Json(json!({ "deployment": body })).into_response())
}

async fn log(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path((slug, id)): Path<(String, Uuid)>,
    Query(query): Query<LogQuery>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let lines =
        deployments::log(&ctx.db, access.workspace.id, user.user_id, id, query.after).await??;
    let lines: Vec<Value> = lines
        .iter()
        .map(|line| {
            json!({
                "sequence": line.sequence,
                "stream": line.stream,
                "message": line.message,
                "at": timestamp(&line.at),
            })
        })
        .collect();
    Ok(Json(json!({ "lines": lines })).into_response())
}

async fn revisions(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path((slug, environment)): Path<(String, Uuid)>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let found =
        deployments::revisions(&ctx.db, access.workspace.id, user.user_id, environment).await??;
    let found: Vec<Value> = found
        .iter()
        .map(|revision| {
            json!({
                "id": revision.id,
                "version": revision.version,
                "commit": revision.commit,
                "imageDigest": revision.image_digest,
                "createdAt": timestamp(&revision.created_at),
                "serving": revision.serving,
            })
        })
        .collect();
    Ok(Json(json!({ "revisions": found })).into_response())
}

async fn deploy(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    headers: HeaderMap,
    Path((slug, environment)): Path<(String, Uuid)>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let queued = flows::deploy(
        &ctx,
        access.workspace.id,
        &user,
        environment,
        request_context(&headers),
    )
    .await??;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "deployment": { "id": queued.deployment_id, "superseded": queued.superseded }
        })),
    )
        .into_response())
}

async fn roll_back(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    headers: HeaderMap,
    Path((slug, environment)): Path<(String, Uuid)>,
    Json(body): Json<RollbackRequest>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let queued = flows::roll_back(
        &ctx,
        access.workspace.id,
        &user,
        environment,
        body.revision_id,
        request_context(&headers),
    )
    .await??;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "deployment": { "id": queued.deployment_id, "superseded": queued.superseded }
        })),
    )
        .into_response())
}
