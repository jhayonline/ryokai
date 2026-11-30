//! Pictures of people and workspaces, for people who have joined the workspace.
//!
//! As for a site's picture, anyone else gets the same 404 as for one that does not
//! exist. A page links each with `?v=<version>`, so a new picture has a new address.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::{IntoResponse, Response},
};
use loco_rs::{app::AppContext, controller::Routes};
use sea_orm::prelude::Uuid;

use crate::backend::{
    auth::extract::CurrentUser,
    services::{
        avatars::{self, Of},
        workspaces,
    },
};

pub fn routes() -> Routes {
    use axum::routing::get;

    Routes::new()
        .add("/api/workspaces/{slug}/logo.png", get(logo))
        .add(
            "/api/workspaces/{slug}/people/{person}/avatar.png",
            get(person),
        )
}

async fn logo(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path(slug): Path<String>,
) -> Response {
    picture(&ctx, &headers, &slug, Of::Workspace).await
}

async fn person(
    State(ctx): State<AppContext>,
    headers: HeaderMap,
    Path((slug, person)): Path<(String, Uuid)>,
) -> Response {
    picture(&ctx, &headers, &slug, Of::Person(person)).await
}

async fn picture(ctx: &AppContext, headers: &HeaderMap, slug: &str, of: Of) -> Response {
    let not_found = || StatusCode::NOT_FOUND.into_response();
    let Ok(Some(user)) = CurrentUser::resolve(ctx, headers).await else {
        return not_found();
    };
    let Ok(Some(access)) = workspaces::access(&ctx.db, user.user_id, slug).await else {
        return not_found();
    };
    let Ok(Some(image)) = avatars::image(&ctx.db, access.workspace.id, user.user_id, of).await
    else {
        return not_found();
    };
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'"),
            (
                header::CACHE_CONTROL,
                "private, max-age=31536000, immutable",
            ),
        ],
        image,
    )
        .into_response()
}
