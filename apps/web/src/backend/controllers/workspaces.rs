//! `/api/workspaces/**`: workspaces, their members, audit log and projects.
//!
//! Every route needs a signed-in user. A workspace is addressed by slug and resolved
//! to the caller's membership first: a slug that does not exist and one the caller
//! cannot see both answer 404, so the API is not a directory of who uses Ryokai. The
//! services then check the capability again inside their own transaction.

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

use super::error::Result;
use crate::backend::{
    auth::extract::{CurrentUser, request_context},
    flows,
    models::enums::MemberRole,
    services::{
        Refused,
        accounts::FieldError,
        audit, memberships, projects,
        workspaces::{self, WorkspaceAccess, WorkspaceSummary},
    },
};

pub fn routes() -> Routes {
    use axum::routing::{get, patch};

    Routes::new()
        .add("/api/workspaces", get(list).post(create))
        .add("/api/workspaces/{slug}", get(show).patch(rename))
        .add(
            "/api/workspaces/{slug}/members",
            get(list_members).post(invite),
        )
        .add(
            "/api/workspaces/{slug}/members/{member_id}",
            patch(change_role).delete(remove),
        )
        .add("/api/workspaces/{slug}/audit-log", get(audit_log))
        .add(
            "/api/workspaces/{slug}/projects",
            get(list_projects).post(super::github::create_project),
        )
}

// --- requests ----------------------------------------------------------------

#[derive(Deserialize)]
struct NameRequest {
    name: String,
}

#[derive(Deserialize)]
struct InviteRequest {
    email: String,
    role: String,
}

#[derive(Deserialize)]
struct RoleRequest {
    role: String,
}

#[derive(Deserialize)]
struct AuditQuery {
    before: Option<Uuid>,
}

// --- handlers ----------------------------------------------------------------

async fn list(State(ctx): State<AppContext>, user: CurrentUser) -> Result<Response> {
    let joined = workspaces::list_for(&ctx.db, user.user_id).await?;
    let joined: Vec<Value> = joined.iter().map(workspace_json).collect();
    Ok(Json(json!({ "workspaces": joined })).into_response())
}

async fn create(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    headers: HeaderMap,
    Json(body): Json<NameRequest>,
) -> Result<Response> {
    let created =
        flows::create_workspace(&ctx, &user, &body.name, request_context(&headers)).await??;
    let summary = WorkspaceSummary {
        id: created.id,
        slug: created.slug,
        name: created.name,
        role: MemberRole::Owner,
    };
    Ok((
        StatusCode::CREATED,
        Json(json!({ "workspace": workspace_json(&summary) })),
    )
        .into_response())
}

async fn show(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path(slug): Path<String>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let capabilities: Vec<&str> = access
        .capabilities
        .iter()
        .map(|capability| capability.as_str())
        .collect();
    Ok(Json(json!({
        "workspace": workspace_json(&access.workspace),
        "capabilities": capabilities,
    }))
    .into_response())
}

async fn rename(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(body): Json<NameRequest>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let renamed = flows::rename_workspace(
        &ctx,
        access.workspace.id,
        &user,
        &body.name,
        request_context(&headers),
    )
    .await??;
    Ok(Json(json!({ "workspace": workspace_json(&renamed) })).into_response())
}

async fn list_members(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path(slug): Path<String>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let members = memberships::list(&ctx.db, access.workspace.id, user.user_id).await??;
    let members: Vec<Value> = members
        .iter()
        .map(|member| {
            json!({
                "id": member.id,
                "userId": member.user_id,
                "name": member.name,
                "email": member.email,
                "role": member.role.as_str(),
                "pending": member.accepted_at.is_none(),
                "joinedAt": member.accepted_at.as_ref().map(timestamp),
                "you": member.user_id == user.user_id,
            })
        })
        .collect();
    Ok(Json(json!({ "members": members })).into_response())
}

async fn invite(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    headers: HeaderMap,
    Path(slug): Path<String>,
    Json(body): Json<InviteRequest>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let role = parse_role(&body.role)?;
    let sent = flows::invite_member(
        &ctx,
        access.workspace.id,
        &user,
        &body.email,
        role,
        request_context(&headers),
    )
    .await??;
    Ok((
        StatusCode::CREATED,
        Json(json!({
            "member": {
                "id": sent.member_id,
                "email": sent.email,
                "role": sent.role.as_str(),
                "pending": sent.pending,
            }
        })),
    )
        .into_response())
}

async fn change_role(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    headers: HeaderMap,
    Path((slug, member_id)): Path<(String, Uuid)>,
    Json(body): Json<RoleRequest>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let role = parse_role(&body.role)?;
    flows::change_member_role(
        &ctx,
        access.workspace.id,
        &user,
        member_id,
        role,
        request_context(&headers),
    )
    .await??;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn remove(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    headers: HeaderMap,
    Path((slug, member_id)): Path<(String, Uuid)>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    flows::remove_member(
        &ctx,
        access.workspace.id,
        &user,
        member_id,
        request_context(&headers),
    )
    .await??;
    Ok(StatusCode::NO_CONTENT.into_response())
}

async fn audit_log(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path(slug): Path<String>,
    Query(query): Query<AuditQuery>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let page = audit::page(&ctx.db, access.workspace.id, user.user_id, query.before).await??;
    let entries: Vec<Value> = page
        .entries
        .iter()
        .map(|entry| {
            json!({
                "id": entry.id,
                "action": entry.action,
                "subjectType": entry.subject_type,
                "subjectId": entry.subject_id,
                "before": entry.before,
                "after": entry.after,
                "createdAt": timestamp(&entry.created_at),
                "actor": entry.actor_email.as_ref().map(|email| json!({
                    "name": entry.actor_name,
                    "email": email,
                })),
            })
        })
        .collect();
    Ok(Json(json!({ "entries": entries, "next": page.next })).into_response())
}

async fn list_projects(
    State(ctx): State<AppContext>,
    user: CurrentUser,
    Path(slug): Path<String>,
) -> Result<Response> {
    let access = resolve(&ctx, &user, &slug).await?;
    let projects = projects::list(&ctx.db, access.workspace.id, user.user_id).await??;
    let projects: Vec<Value> = projects
        .iter()
        .map(|project| {
            json!({
                "id": project.id,
                "name": project.name,
                "slug": project.slug,
                "createdAt": timestamp(&project.created_at),
            })
        })
        .collect();
    Ok(Json(json!({ "projects": projects })).into_response())
}

// --- helpers -----------------------------------------------------------------

/// The caller's access to the workspace at `slug`, or a 404.
pub(super) async fn resolve(
    ctx: &AppContext,
    user: &CurrentUser,
    slug: &str,
) -> Result<WorkspaceAccess> {
    workspaces::access(&ctx.db, user.user_id, slug)
        .await?
        .ok_or_else(|| Refused::NotFound.into())
}

fn parse_role(value: &str) -> std::result::Result<MemberRole, Refused> {
    MemberRole::parse(value).ok_or_else(|| {
        Refused::Invalid(vec![FieldError {
            field: "role",
            message: "Choose observer, engineer, maintainer or owner.".to_owned(),
        }])
    })
}

fn workspace_json(workspace: &WorkspaceSummary) -> Value {
    json!({
        "id": workspace.id,
        "slug": workspace.slug,
        "name": workspace.name,
        "role": workspace.role.as_str(),
    })
}

fn timestamp(value: &DateTimeWithTimeZone) -> String {
    value.to_rfc3339()
}
