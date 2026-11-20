//! `/api/auth/**` and `/api/me`.
//!
//! Handlers stay thin: parse, call a flow, map the outcome to a stable response.
//! Every error body is `{"error": "<code>"}` so clients branch on a code, never on
//! prose.

use axum::{
    Json,
    extract::{Query, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Redirect, Response},
};
use axum_extra::extract::cookie::CookieJar;
use loco_rs::{app::AppContext, controller::Routes};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::backend::{
    auth::{
        cookies::{self, REFRESH},
        extract::{CurrentUser, request_context},
        redirect::safe_next,
    },
    flows::{self, Refusal, SignUpForm, Started, UserView},
    services::{accounts::FieldError, sessions::IssuedTokens, workspaces},
};

type Result<T> = std::result::Result<T, ApiError>;

pub fn routes() -> Routes {
    Routes::new()
        .add("/api/auth/sign-up", axum::routing::post(sign_up))
        .add("/api/auth/sign-in", axum::routing::post(sign_in))
        .add("/api/auth/refresh", axum::routing::post(refresh))
        .add("/api/auth/resume", axum::routing::get(resume))
        .add("/api/auth/sign-out", axum::routing::post(sign_out))
        .add(
            "/api/auth/sign-out-everywhere",
            axum::routing::post(sign_out_everywhere),
        )
        .add("/api/auth/verify-email", axum::routing::post(verify_email))
        .add(
            "/api/auth/resend-verification",
            axum::routing::post(resend_verification),
        )
        .add(
            "/api/auth/forgot-password",
            axum::routing::post(forgot_password),
        )
        .add(
            "/api/auth/reset-password",
            axum::routing::post(reset_password),
        )
        .add("/api/me", axum::routing::get(me))
}

// --- requests ----------------------------------------------------------------

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct SignUpRequest {
    name: String,
    email: String,
    workspace_name: String,
    password: String,
}

#[derive(Deserialize)]
struct SignInRequest {
    email: String,
    password: String,
}

#[derive(Deserialize)]
struct TokenRequest {
    token: String,
}

#[derive(Deserialize)]
struct EmailRequest {
    email: String,
}

#[derive(Deserialize)]
struct ResetRequest {
    token: String,
    password: String,
}

#[derive(Deserialize)]
struct ResumeQuery {
    next: Option<String>,
}

// --- handlers ----------------------------------------------------------------

async fn sign_up(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
    Json(body): Json<SignUpRequest>,
) -> Result<Response> {
    let started = flows::sign_up(
        &ctx,
        SignUpForm {
            name: body.name,
            email: body.email,
            workspace_name: body.workspace_name,
            password: body.password,
        },
        request_context(&headers),
    )
    .await??;
    let workspace = started
        .workspace
        .as_ref()
        .map(|workspace| json!({ "id": workspace.id, "slug": workspace.slug }));
    Ok((
        StatusCode::CREATED,
        with_session(&ctx, jar, &started.tokens),
        Json(json!({ "user": user_json(&started.user), "workspace": workspace })),
    )
        .into_response())
}

async fn sign_in(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
    Json(body): Json<SignInRequest>,
) -> Result<Response> {
    let Started { tokens, user, .. } =
        flows::sign_in(&ctx, &body.email, &body.password, request_context(&headers)).await??;
    Ok((
        with_session(&ctx, jar, &tokens),
        Json(json!({ "user": user_json(&user) })),
    )
        .into_response())
}

async fn refresh(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
) -> Result<Response> {
    let presented = jar.get(REFRESH).map(|cookie| cookie.value().to_owned());
    match flows::refresh(&ctx, presented.as_deref(), request_context(&headers)).await? {
        Ok(tokens) => Ok((
            with_session(&ctx, jar, &tokens),
            Json(json!({ "status": "refreshed" })),
        )
            .into_response()),
        Err(Refusal::SessionEnded) => Err(ApiError::from(Refusal::SessionEnded)
            .with_cookies(cookies::clear(jar, cookies::secure(&ctx)))),
        Err(refusal) => Err(refusal.into()),
    }
}

/// Resumes a session for a page load whose access token has expired.
///
/// Pages never see the refresh cookie, which is scoped to `/api/auth`, so the page
/// guard sends a signed-out request here first. A live refresh token is rotated and
/// the browser returns to `next` signed in; otherwise it goes to sign-in.
///
/// Safe as a `GET`: the refresh cookie is `SameSite=Strict`, so a request started by
/// another site carries no cookie and changes nothing.
async fn resume(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
    Query(query): Query<ResumeQuery>,
) -> Result<Response> {
    let next = safe_next(query.next.as_deref());
    let presented = jar.get(REFRESH).map(|cookie| cookie.value().to_owned());
    match flows::refresh(&ctx, presented.as_deref(), request_context(&headers)).await? {
        Ok(tokens) => Ok((with_session(&ctx, jar, &tokens), Redirect::to(&next)).into_response()),
        Err(_) => Ok((
            cookies::clear(jar, cookies::secure(&ctx)),
            Redirect::to(&format!("/sign-in?next={}", encode(&next))),
        )
            .into_response()),
    }
}

async fn sign_out(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
) -> Result<Response> {
    let user = CurrentUser::resolve(&ctx, &headers).await?;
    let refresh = jar.get(REFRESH).map(|cookie| cookie.value().to_owned());
    flows::sign_out(&ctx, user.as_ref(), refresh.as_deref()).await?;
    Ok((
        StatusCode::NO_CONTENT,
        cookies::clear(jar, cookies::secure(&ctx)),
    )
        .into_response())
}

async fn sign_out_everywhere(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    user: CurrentUser,
) -> Result<Response> {
    flows::sign_out_everywhere(&ctx, &user).await?;
    Ok((
        StatusCode::NO_CONTENT,
        cookies::clear(jar, cookies::secure(&ctx)),
    )
        .into_response())
}

async fn verify_email(
    State(ctx): State<AppContext>,
    Json(body): Json<TokenRequest>,
) -> Result<Response> {
    let status = flows::verify_email(&ctx, &body.token).await??;
    Ok(Json(json!({ "status": status })).into_response())
}

async fn resend_verification(State(ctx): State<AppContext>, user: CurrentUser) -> Result<Response> {
    flows::resend_verification(&ctx, &user).await??;
    Ok(accepted())
}

async fn forgot_password(
    State(ctx): State<AppContext>,
    Json(body): Json<EmailRequest>,
) -> Result<Response> {
    flows::forgot_password(&ctx, &body.email).await??;
    Ok(accepted())
}

async fn reset_password(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
    Json(body): Json<ResetRequest>,
) -> Result<Response> {
    flows::reset_password(&ctx, &body.token, body.password, request_context(&headers)).await??;
    Ok((
        cookies::clear(jar, cookies::secure(&ctx)),
        Json(json!({ "status": "reset" })),
    )
        .into_response())
}

async fn me(State(ctx): State<AppContext>, user: CurrentUser) -> Result<Response> {
    let workspaces = workspaces::list_for(&ctx.db, user.user_id).await?;
    Ok(Json(json!({
        "user": {
            "id": user.user_id,
            "name": user.name,
            "email": user.email,
            "emailVerified": user.email_verified,
        },
        "workspaces": workspaces,
    }))
    .into_response())
}

// --- helpers -----------------------------------------------------------------

fn user_json(user: &UserView) -> Value {
    json!({
        "id": user.id,
        "name": user.name,
        "email": user.email,
        "emailVerified": user.email_verified,
    })
}

fn with_session(ctx: &AppContext, jar: CookieJar, tokens: &IssuedTokens) -> CookieJar {
    cookies::set_session(
        jar,
        &tokens.access_token,
        &tokens.refresh_token,
        cookies::secure(ctx),
    )
}

fn accepted() -> Response {
    (StatusCode::ACCEPTED, Json(json!({ "status": "accepted" }))).into_response()
}

/// Percent-encodes everything outside the unreserved set.
fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect()
}

// --- errors ------------------------------------------------------------------

/// An API failure with a stable machine-readable code.
pub struct ApiError {
    status: StatusCode,
    body: Value,
    retry_after: Option<u64>,
    cookies: Option<CookieJar>,
}

impl ApiError {
    fn new(status: StatusCode, code: &'static str) -> Self {
        Self {
            status,
            body: json!({ "error": code }),
            retry_after: None,
            cookies: None,
        }
    }

    fn invalid(fields: Vec<FieldError>) -> Self {
        let fields: Vec<Value> = fields
            .into_iter()
            .map(|error| json!({ "field": error.field, "message": error.message }))
            .collect();
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            body: json!({ "error": "invalid", "fields": fields }),
            retry_after: None,
            cookies: None,
        }
    }

    fn with_cookies(mut self, jar: CookieJar) -> Self {
        self.cookies = Some(jar);
        self
    }
}

impl From<Refusal> for ApiError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::RateLimited(decision) => Self {
                status: StatusCode::TOO_MANY_REQUESTS,
                body: json!({ "error": "rate_limited", "retryAfter": decision.retry_after_seconds }),
                retry_after: Some(decision.retry_after_seconds),
                cookies: None,
            },
            Refusal::Invalid(fields) => Self::invalid(fields),
            Refusal::EmailTaken => Self::new(StatusCode::CONFLICT, "email_taken"),
            Refusal::InvalidCredentials => {
                Self::new(StatusCode::UNAUTHORIZED, "invalid_credentials")
            }
            Refusal::InvalidToken => Self::new(StatusCode::BAD_REQUEST, "invalid_token"),
            Refusal::SessionEnded => Self::new(StatusCode::UNAUTHORIZED, "session_ended"),
        }
    }
}

impl From<loco_rs::Error> for ApiError {
    fn from(error: loco_rs::Error) -> Self {
        tracing::error!(%error, "auth request failed");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal")
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut response = match self.cookies {
            Some(jar) => (self.status, jar, Json(self.body)).into_response(),
            None => (self.status, Json(self.body)).into_response(),
        };
        if let Some(seconds) = self.retry_after
            && let Ok(value) = HeaderValue::from_str(&seconds.to_string())
        {
            response.headers_mut().insert(header::RETRY_AFTER, value);
        }
        response
    }
}
