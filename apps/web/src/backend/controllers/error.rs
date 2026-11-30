//! The error half of every `/api/**` response.
//!
//! Every error body is `{"error": "<code>", ...}` so clients branch on a code, never
//! on prose.

use axum::{
    Json,
    http::{HeaderValue, StatusCode, header},
    response::{IntoResponse, Response},
};
use axum_extra::extract::cookie::CookieJar;
use serde_json::{Value, json};

use crate::backend::{
    flows::{Refusal, WorkspaceRefusal},
    integrations::rate_limit::Decision,
    services::{GithubProblem, Refused, accounts::FieldError},
};

pub type Result<T> = std::result::Result<T, ApiError>;

/// An API failure with a stable machine-readable code.
pub struct ApiError {
    status: StatusCode,
    body: Value,
    retry_after: Option<u64>,
    cookies: Option<CookieJar>,
}

impl ApiError {
    pub(super) fn new(status: StatusCode, code: &'static str) -> Self {
        Self {
            status,
            body: json!({ "error": code }),
            retry_after: None,
            cookies: None,
        }
    }

    pub(super) fn invalid(fields: Vec<FieldError>) -> Self {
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

    pub(super) fn with_cookies(mut self, jar: CookieJar) -> Self {
        self.cookies = Some(jar);
        self
    }
}

impl From<Refusal> for ApiError {
    fn from(refusal: Refusal) -> Self {
        match refusal {
            Refusal::RateLimited(decision) => Self::rate_limited(decision),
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
        tracing::error!(%error, "api request failed");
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

impl ApiError {
    fn rate_limited(decision: Decision) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            body: json!({ "error": "rate_limited", "retryAfter": decision.retry_after_seconds }),
            retry_after: Some(decision.retry_after_seconds),
            cookies: None,
        }
    }

    fn with(status: StatusCode, body: Value) -> Self {
        Self {
            status,
            body,
            retry_after: None,
            cookies: None,
        }
    }
}

impl From<Refused> for ApiError {
    fn from(refused: Refused) -> Self {
        match refused {
            Refused::Forbidden(capability) => Self::with(
                StatusCode::FORBIDDEN,
                json!({ "error": "forbidden", "capability": capability.as_str() }),
            ),
            Refused::CannotGrant(role) => Self::with(
                StatusCode::FORBIDDEN,
                json!({ "error": "cannot_grant", "role": role.as_str() }),
            ),
            Refused::OutranksYou(role) => Self::with(
                StatusCode::FORBIDDEN,
                json!({ "error": "outranks_you", "role": role.as_str() }),
            ),
            Refused::OwnRole => Self::new(StatusCode::FORBIDDEN, "own_role"),
            Refused::LastOwner => Self::new(StatusCode::CONFLICT, "last_owner"),
            Refused::AlreadyMember => Self::new(StatusCode::CONFLICT, "already_member"),
            Refused::AlreadyServing => Self::new(StatusCode::CONFLICT, "already_serving"),
            Refused::StillStarting => Self::new(StatusCode::CONFLICT, "still_starting"),
            Refused::OutOfDate => Self::new(StatusCode::CONFLICT, "out_of_date"),
            Refused::MovedOn => Self::new(StatusCode::CONFLICT, "moved_on"),
            Refused::NotFound => Self::new(StatusCode::NOT_FOUND, "not_found"),
            Refused::Invalid(fields) => Self::invalid(fields),
            Refused::Github(problem) => {
                let (status, code) = match problem {
                    GithubProblem::NotConfigured => {
                        (StatusCode::SERVICE_UNAVAILABLE, "github_not_configured")
                    }
                    GithubProblem::Unavailable => (StatusCode::BAD_GATEWAY, "github_unavailable"),
                    GithubProblem::BadState => (StatusCode::FORBIDDEN, "github_bad_state"),
                    GithubProblem::CodeRejected => (StatusCode::FORBIDDEN, "github_code_rejected"),
                    GithubProblem::NotVisible => (StatusCode::FORBIDDEN, "github_not_visible"),
                };
                Self::new(status, code)
            }
        }
    }
}

impl From<WorkspaceRefusal> for ApiError {
    fn from(refusal: WorkspaceRefusal) -> Self {
        match refusal {
            WorkspaceRefusal::RateLimited(decision) => Self::rate_limited(decision),
            WorkspaceRefusal::Refused(refused) => refused.into(),
        }
    }
}
