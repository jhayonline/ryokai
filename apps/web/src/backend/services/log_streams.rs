//! The short-lived tokens that let the console open a log stream on `relay`.
//!
//! `relay` holds the open connections; this decides who may open one. It verifies a
//! signature and an expiry and nothing else, so the membership and capability rules
//! stay here. The token travels in the query string, because `EventSource` cannot set
//! headers, which makes the URL itself a grant: it is scoped to one build or one
//! environment and expires in minutes.
//!
//! The format must match `workers/relay/src/token.rs` byte for byte:
//! `v1.<base64url(JSON {k, i, w, e})>.<base64url(HMAC-SHA256("v1.<payload>"))>`, keyed
//! with the base64-decoded token signing key. A test pins a token `relay` accepts.

use base64::Engine as _;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use chrono::{DateTime, Duration, Utc};
use hmac::{Hmac, Mac};
use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};
use serde::Serialize;
use sha2::Sha256;

use super::{Refused, workspaces::role_in};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{Scope, scope},
};

/// Long enough to open a stream and reconnect once; short enough not to matter if a
/// URL is pasted somewhere it should not be.
pub const TOKEN_TTL_SECONDS: i64 = 5 * 60;

/// What a token opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StreamScope {
    /// One deployment's build log.
    Build,
    /// One environment's runtime logs.
    Environment,
}

impl StreamScope {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Environment => "env",
        }
    }
}

/// Field order is part of the signed bytes: `relay` and the tokens it has accepted
/// put `k, i, w, e` in this order. A struct keeps it; a JSON map would sort the keys.
#[derive(Serialize)]
struct Payload<'a> {
    k: &'a str,
    i: String,
    w: String,
    e: i64,
}

/// A stream the console can open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LogStream {
    pub url: String,
    pub expires_at: DateTime<Utc>,
}

/// The HMAC key: the token signing key, base64-decoded, exactly as `relay` reads it.
///
/// # Errors
///
/// Returns an error when the configured key is not base64, which `relay` would also
/// refuse at start-up.
pub fn key_from_secret(secret: &str) -> loco_rs::Result<Vec<u8>> {
    STANDARD
        .decode(secret.trim())
        .map_err(|_| loco_rs::Error::string("the token signing key is not valid base64"))
}

/// Signs a token for one resource, expiring at `expires_at` (seconds since the epoch).
#[must_use]
pub fn mint(
    key: &[u8],
    scope: StreamScope,
    subject: Uuid,
    workspace: Uuid,
    expires_at: i64,
) -> String {
    let payload = Payload {
        k: scope.as_str(),
        i: subject.to_string(),
        w: workspace.to_string(),
        e: expires_at,
    };
    let payload = URL_SAFE_NO_PAD
        .encode(serde_json::to_vec(&payload).expect("a struct of strings serializes"));
    let mut mac = Hmac::<Sha256>::new_from_slice(key).expect("HMAC takes any key length");
    mac.update(format!("v1.{payload}").as_bytes());
    format!(
        "v1.{payload}.{}",
        URL_SAFE_NO_PAD.encode(mac.finalize().into_bytes())
    )
}

/// A stream URL for a deployment's build log or an environment's runtime logs, after
/// checking the actor may view environments in the workspace and that the subject
/// belongs to it.
///
/// # Errors
///
/// Returns the database error if a query fails.
#[allow(clippy::too_many_arguments)]
pub async fn open(
    db: &DatabaseConnection,
    key: &[u8],
    relay_origin: &str,
    workspace_id: Uuid,
    actor: Uuid,
    scope: StreamScope,
    subject: Uuid,
    now: DateTime<Utc>,
) -> loco_rs::Result<Result<LogStream, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::EnvironmentView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let table = match scope {
        StreamScope::Build => "deployments",
        StreamScope::Environment => "environments",
    };
    let exists = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!("SELECT 1 AS found FROM {table} WHERE id = $1 AND workspace_id = $2"),
            [subject.into(), workspace_id.into()],
        ))
        .await?
        .is_some();
    tx.commit().await?;
    if !exists {
        return Ok(Err(Refused::NotFound));
    }

    let expires_at = now + Duration::seconds(TOKEN_TTL_SECONDS);
    let token = mint(key, scope, subject, workspace_id, expires_at.timestamp());
    let path = match scope {
        StreamScope::Build => format!("/v1/builds/{subject}/log"),
        StreamScope::Environment => format!("/v1/environments/{subject}/log"),
    };
    Ok(Ok(LogStream {
        url: format!("{}{path}?token={token}", relay_origin.trim_end_matches('/')),
        expires_at,
    }))
}

/// Where `relay` is reachable from the browser. Its own origin, because it is its own
/// process.
#[must_use]
pub fn relay_origin() -> String {
    std::env::var("RELAY_ORIGIN")
        .ok()
        .filter(|origin| !origin.trim().is_empty())
        .unwrap_or_else(|| "http://localhost:8081".to_owned())
}
