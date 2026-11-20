//! `/api/auth/**` and `/api/me`.
//!
//! Handlers stay thin: parse, rate-limit, call a service, map the outcome to a stable
//! response. Every error body is `{"error": "<code>"}` so clients branch on a code,
//! never on prose.

use axum::{
    Json,
    extract::State,
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::CookieJar;
use loco_rs::{app::AppContext, controller::Routes};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::backend::{
    auth::{
        cookies::{self, REFRESH},
        extract::{CurrentUser, request_context, signer},
    },
    db::{Scope, scope},
    integrations::rate_limit::{Decision, Policy, RateLimiter},
    mailers::auth::{self as auth_mail, AuthMail, AuthMailKind},
    models::enums::SessionRevocationReason,
    services::{
        accounts::{self, FieldError, SignUp, SignUpInput, normalise_email},
        audit::{self, AuditAction, UserEvent},
        sessions::{self, IssuedTokens, Rotation},
        verification::{self, EmailVerification, PasswordReset},
        workspaces,
    },
};

type Result<T> = std::result::Result<T, ApiError>;

pub fn routes() -> Routes {
    Routes::new()
        .add("/api/auth/sign-up", axum::routing::post(sign_up))
        .add("/api/auth/sign-in", axum::routing::post(sign_in))
        .add("/api/auth/refresh", axum::routing::post(refresh))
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

// --- handlers ----------------------------------------------------------------

async fn sign_up(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
    Json(body): Json<SignUpRequest>,
) -> Result<Response> {
    let request = request_context(&headers);
    let ip = request.ip_address.clone().unwrap_or_default();
    limit(&ctx, Policy::SignUp, &ip).await?;

    let email = normalise_email(&body.email);
    let outcome = accounts::sign_up(
        &ctx.db,
        SignUpInput {
            email: body.email,
            name: body.name.clone(),
            password: body.password,
            workspace_name: body.workspace_name,
            request: request.clone(),
        },
    )
    .await?;
    let created = match outcome {
        SignUp::Created(created) => created,
        SignUp::EmailTaken => return Err(ApiError::new(StatusCode::CONFLICT, "email_taken")),
        SignUp::Invalid(fields) => return Err(ApiError::invalid(fields)),
    };

    let tokens = sessions::create(&ctx.db, &signer(&ctx)?, created.user_id, &request).await?;
    send_mail(
        &ctx,
        AuthMail {
            kind: AuthMailKind::Verification,
            to: email.clone(),
            name: body.name.trim().to_owned(),
            token: created.verification_token,
        },
    )
    .await;

    Ok((
        StatusCode::CREATED,
        with_session(&ctx, jar, &tokens),
        Json(json!({
            "user": {
                "id": created.user_id,
                "name": body.name.trim(),
                "email": email,
                "emailVerified": false,
            },
            "workspace": { "id": created.workspace_id, "slug": created.workspace_slug },
        })),
    )
        .into_response())
}

async fn sign_in(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
    Json(body): Json<SignInRequest>,
) -> Result<Response> {
    let email = normalise_email(&body.email);
    limit(&ctx, Policy::SignIn, &email).await?;

    let Some(signed_in) = accounts::verify_credentials(&ctx.db, &email, &body.password).await?
    else {
        return Err(ApiError::new(
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
        ));
    };
    RateLimiter::from_context(&ctx)
        .reset(Policy::SignIn, &email)
        .await;
    let tokens = sessions::create(
        &ctx.db,
        &signer(&ctx)?,
        signed_in.user_id,
        &request_context(&headers),
    )
    .await?;

    Ok((
        with_session(&ctx, jar, &tokens),
        Json(json!({
            "user": {
                "id": signed_in.user_id,
                "name": signed_in.name,
                "email": email,
                "emailVerified": signed_in.email_verified,
            },
        })),
    )
        .into_response())
}

async fn refresh(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
) -> Result<Response> {
    let ip = request_context(&headers).ip_address.unwrap_or_default();
    limit(&ctx, Policy::Refresh, &ip).await?;

    let Some(presented) = jar.get(REFRESH).map(|cookie| cookie.value().to_owned()) else {
        return Err(session_ended(&ctx, jar));
    };
    match sessions::rotate(&ctx.db, &signer(&ctx)?, &presented).await? {
        Rotation::Rotated(tokens) => Ok((
            with_session(&ctx, jar, &tokens),
            Json(json!({ "status": "refreshed" })),
        )
            .into_response()),
        Rotation::Rejected => Err(session_ended(&ctx, jar)),
        Rotation::ReuseDetected { user_id, .. } => {
            // A refresh token was presented twice, so two parties hold it. The
            // session is already revoked; make the event visible to every workspace
            // the user belongs to.
            let tx = scope::begin(&ctx.db, Scope::none()).await?;
            audit::record_across_user_workspaces(
                &tx,
                user_id,
                UserEvent {
                    action: AuditAction::SessionRevoked,
                    request: Some(request_context(&headers)),
                },
            )
            .await?;
            tx.commit().await?;
            Err(session_ended(&ctx, jar))
        }
    }
}

async fn sign_out(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
) -> Result<Response> {
    if let Some(user) = CurrentUser::resolve(&ctx, &headers).await? {
        sessions::revoke(&ctx.db, user.session_id, SessionRevocationReason::SignedOut).await?;
    } else if let Some(refresh) = jar.get(REFRESH).map(|cookie| cookie.value().to_owned()) {
        sessions::revoke_by_refresh_token(&ctx.db, &refresh, SessionRevocationReason::SignedOut)
            .await?;
    }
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
    sessions::revoke_all(
        &ctx.db,
        user.user_id,
        SessionRevocationReason::SignedOut,
        None,
    )
    .await?;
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
    let status = match verification::verify_email(&ctx.db, &body.token).await? {
        EmailVerification::Verified { .. } => "verified",
        EmailVerification::AlreadyVerified { .. } => "already_verified",
        EmailVerification::Invalid => {
            return Err(ApiError::new(StatusCode::BAD_REQUEST, "invalid_token"));
        }
    };
    Ok(Json(json!({ "status": status })).into_response())
}

async fn resend_verification(State(ctx): State<AppContext>, user: CurrentUser) -> Result<Response> {
    limit(&ctx, Policy::EmailVerification, &user.user_id.to_string()).await?;
    if let Some(token) = verification::issue_email_verification(&ctx.db, user.user_id).await? {
        send_mail(
            &ctx,
            AuthMail {
                kind: AuthMailKind::Verification,
                to: user.email,
                name: user.name,
                token,
            },
        )
        .await;
    }
    Ok(accepted())
}

async fn forgot_password(
    State(ctx): State<AppContext>,
    Json(body): Json<EmailRequest>,
) -> Result<Response> {
    let email = normalise_email(&body.email);
    limit(&ctx, Policy::PasswordReset, &email).await?;
    if let Some(reset) = verification::request_password_reset(&ctx.db, &email).await? {
        send_mail(
            &ctx,
            AuthMail {
                kind: AuthMailKind::PasswordReset,
                to: email,
                name: reset.name.clone(),
                token: reset.token,
            },
        )
        .await;
    }
    // Identical for known and unknown addresses: the form must not reveal who has
    // an account.
    Ok(accepted())
}

async fn reset_password(
    State(ctx): State<AppContext>,
    jar: CookieJar,
    headers: HeaderMap,
    Json(body): Json<ResetRequest>,
) -> Result<Response> {
    match verification::reset_password(
        &ctx.db,
        &body.token,
        body.password,
        request_context(&headers),
    )
    .await?
    {
        PasswordReset::Reset { .. } => Ok((
            cookies::clear(jar, cookies::secure(&ctx)),
            Json(json!({ "status": "reset" })),
        )
            .into_response()),
        PasswordReset::WeakPassword(message) => Err(ApiError::invalid(vec![FieldError {
            field: "password",
            message,
        }])),
        PasswordReset::Invalid => Err(ApiError::new(StatusCode::BAD_REQUEST, "invalid_token")),
    }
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

fn with_session(ctx: &AppContext, jar: CookieJar, tokens: &IssuedTokens) -> CookieJar {
    cookies::set_session(
        jar,
        &tokens.access_token,
        &tokens.refresh_token,
        cookies::secure(ctx),
    )
}

fn session_ended(ctx: &AppContext, jar: CookieJar) -> ApiError {
    ApiError::new(StatusCode::UNAUTHORIZED, "session_ended")
        .with_cookies(cookies::clear(jar, cookies::secure(ctx)))
}

fn accepted() -> Response {
    (StatusCode::ACCEPTED, Json(json!({ "status": "accepted" }))).into_response()
}

async fn limit(ctx: &AppContext, policy: Policy, identity: &str) -> Result<()> {
    let decision = RateLimiter::from_context(ctx)
        .consume(policy, identity)
        .await;
    if decision.allowed {
        Ok(())
    } else {
        Err(ApiError::rate_limited(decision))
    }
}

/// Mail is sent after the change it reports has committed. A failure to queue it is
/// logged rather than failing the request: the account exists, and the person can
/// ask for the message again.
async fn send_mail(ctx: &AppContext, mail: AuthMail) {
    let kind = mail.kind;
    if let Err(error) = auth_mail::send(ctx, mail).await {
        tracing::error!(?kind, %error, "could not send auth mail");
    }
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

    fn rate_limited(decision: Decision) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            body: json!({ "error": "rate_limited", "retryAfter": decision.retry_after_seconds }),
            retry_after: Some(decision.retry_after_seconds),
            cookies: None,
        }
    }

    fn with_cookies(mut self, jar: CookieJar) -> Self {
        self.cookies = Some(jar);
        self
    }
}

impl From<loco_rs::Error> for ApiError {
    fn from(error: loco_rs::Error) -> Self {
        tracing::error!(%error, "auth request failed");
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal")
    }
}

impl From<sea_orm::DbErr> for ApiError {
    fn from(error: sea_orm::DbErr) -> Self {
        loco_rs::Error::from(error).into()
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
