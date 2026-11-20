//! Request extractors for authenticated handlers.

use axum::{
    extract::FromRequestParts,
    http::{StatusCode, header, request::Parts},
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::CookieJar;
use loco_rs::{app::AppContext, auth::jwt::JWT};
use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};
use serde_json::json;

use super::{cookies::ACCESS, tokens};
use crate::backend::services::{RequestContext, sessions};

/// The application's access-token signer.
///
/// # Errors
///
/// Returns an error when no JWT secret is configured.
pub fn signer(ctx: &AppContext) -> loco_rs::Result<JWT> {
    let secret = &ctx
        .config
        .auth
        .as_ref()
        .and_then(|auth| auth.jwt.as_ref())
        .ok_or_else(|| loco_rs::Error::string("auth.jwt is not configured"))?
        .secret;
    Ok(JWT::new(secret))
}

/// Where a request came from, for session records and audit entries.
///
/// The client address is the right-most `X-Forwarded-For` entry: the one appended
/// by the ingress in front of the application. Entries to its left were supplied by
/// the client and cannot be trusted.
#[must_use]
pub fn request_context(headers: &axum::http::HeaderMap) -> RequestContext {
    RequestContext {
        ip_address: headers
            .get_all("x-forwarded-for")
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(','))
            .map(str::trim)
            .rfind(|entry| !entry.is_empty())
            .map(str::to_owned),
        user_agent: headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .map(|value| value.chars().take(512).collect()),
    }
}

/// The signed-in user behind a request.
///
/// Requires a valid access token, a session that has not been revoked, and a user
/// that has not been deleted. Identity only: workspace access is checked separately.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CurrentUser {
    pub user_id: Uuid,
    pub session_id: Uuid,
    pub email: String,
    pub name: String,
    pub email_verified: bool,
}

impl CurrentUser {
    /// Resolves the user from a request's cookies, or `None` when not signed in.
    ///
    /// # Errors
    ///
    /// Returns an error only for infrastructure failures.
    pub async fn resolve(
        ctx: &AppContext,
        headers: &axum::http::HeaderMap,
    ) -> loco_rs::Result<Option<Self>> {
        let jar = CookieJar::from_headers(headers);
        let Some(token) = jar.get(ACCESS).map(|cookie| cookie.value().to_owned()) else {
            return Ok(None);
        };
        let Some(claims) = tokens::verify_access(&signer(ctx)?, &token) else {
            return Ok(None);
        };
        if !sessions::is_live(&ctx.db, claims.session_id).await? {
            return Ok(None);
        }
        let Some(row) = ctx
            .db
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT email, name, email_verified_at IS NOT NULL AS verified
                 FROM users WHERE id = $1 AND deleted_at IS NULL",
                [claims.user_id.into()],
            ))
            .await?
        else {
            return Ok(None);
        };
        Ok(Some(Self {
            user_id: claims.user_id,
            session_id: claims.session_id,
            email: row.try_get("", "email")?,
            name: row.try_get("", "name")?,
            email_verified: row.try_get("", "verified")?,
        }))
    }
}

impl FromRequestParts<AppContext> for CurrentUser {
    type Rejection = Response;

    async fn from_request_parts(
        parts: &mut Parts,
        ctx: &AppContext,
    ) -> Result<Self, Self::Rejection> {
        match Self::resolve(ctx, &parts.headers).await {
            Ok(Some(user)) => Ok(user),
            Ok(None) => Err((
                StatusCode::UNAUTHORIZED,
                axum::Json(json!({ "error": "unauthenticated" })),
            )
                .into_response()),
            Err(error) => {
                tracing::error!(%error, "could not resolve the current user");
                Err((
                    StatusCode::INTERNAL_SERVER_ERROR,
                    axum::Json(json!({ "error": "internal" })),
                )
                    .into_response())
            }
        }
    }
}
