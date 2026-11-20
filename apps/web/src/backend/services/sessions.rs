//! Sessions and refresh-token rotation.
//!
//! Every refresh issues a replacement and consumes the token presented. A consumed
//! token presented again means two parties hold it, which means it leaked, so the
//! whole session is revoked rather than the single request merely refused. The
//! replacement chain is kept, so a theft is visible afterwards instead of inferred
//! from a support ticket.
//!
//! These tables are credentials, not tenant data. A refresh arrives before any
//! workspace is chosen, so everything here goes through [`identity`].

use loco_rs::auth::jwt::JWT;
use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};

use super::RequestContext;
use crate::backend::{
    auth::tokens::{self, REFRESH_TOKEN_TTL_SECONDS},
    db::identity::{self, IdentityTx},
    models::enums::SessionRevocationReason,
};

pub struct IssuedTokens {
    pub session_id: Uuid,
    pub access_token: String,
    /// Sent to the client once, in a cookie. Never stored.
    pub refresh_token: String,
    pub refresh_expires_at: DateTimeWithTimeZone,
}

impl std::fmt::Debug for IssuedTokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IssuedTokens")
            .field("session_id", &self.session_id)
            .field("refresh_expires_at", &self.refresh_expires_at)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub enum Rotation {
    Rotated(IssuedTokens),
    /// Unknown, expired, or belonging to a revoked session.
    Rejected,
    /// The token had already been used. Its session has now been revoked.
    ReuseDetected {
        session_id: Uuid,
        user_id: Uuid,
    },
}

/// Starts a session for a user who has just proved who they are.
///
/// # Errors
///
/// Returns an error if the database write or token signing fails.
pub async fn create(
    db: &DatabaseConnection,
    jwt: &JWT,
    user_id: Uuid,
    context: &RequestContext,
) -> loco_rs::Result<IssuedTokens> {
    let tx = identity::begin(db).await?;
    let session_id: Uuid = tx
        .conn()
        .query_one_raw(statement(
            "INSERT INTO sessions (user_id, user_agent, ip_address)
             VALUES ($1, $2, $3) RETURNING id",
            vec![
                user_id.into(),
                context.user_agent.clone().into(),
                context.ip_address.clone().into(),
            ],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("session insert returned no row"))?
        .try_get("", "id")?;

    let refresh = issue_refresh_token(&tx, session_id).await?;
    tx.commit().await?;

    Ok(IssuedTokens {
        session_id,
        access_token: mint(jwt, user_id, session_id)?,
        refresh_token: refresh.token,
        refresh_expires_at: refresh.expires_at,
    })
}

/// Exchanges a refresh token for a new pair.
///
/// # Errors
///
/// Returns an error if the database or token signing fails. An invalid token is not
/// an error; it is [`Rotation::Rejected`].
pub async fn rotate(
    db: &DatabaseConnection,
    jwt: &JWT,
    presented: &str,
) -> loco_rs::Result<Rotation> {
    let tx = identity::begin(db).await?;

    // FOR UPDATE on the token row: two refreshes racing with one token must not both
    // succeed. That would issue two live tokens from one and make reuse detection
    // meaningless. The loser waits here, then sees the token consumed.
    let Some(row) = tx
        .conn()
        .query_one_raw(statement(
            "SELECT rt.id, rt.session_id, s.user_id,
                    rt.consumed_at IS NOT NULL AS consumed,
                    rt.expires_at <= now() AS expired,
                    s.revoked_at IS NOT NULL AS session_revoked
             FROM refresh_tokens rt
             JOIN sessions s ON s.id = rt.session_id
             WHERE rt.token_hash = $1
             FOR UPDATE OF rt",
            vec![tokens::hash_opaque(presented).to_vec().into()],
        ))
        .await?
    else {
        return Ok(Rotation::Rejected);
    };

    let token_id: Uuid = row.try_get("", "id")?;
    let session_id: Uuid = row.try_get("", "session_id")?;
    let user_id: Uuid = row.try_get("", "user_id")?;

    if row.try_get::<bool>("", "consumed")? {
        // Revoke the entire session, not just this token. The legitimate holder's
        // current token descends from this one, so leaving it live would leave the
        // thief's access in place beside it.
        revoke_in(&tx, session_id, SessionRevocationReason::RefreshTokenReuse).await?;
        tx.commit().await?;
        return Ok(Rotation::ReuseDetected {
            session_id,
            user_id,
        });
    }
    if row.try_get::<bool>("", "session_revoked")? || row.try_get::<bool>("", "expired")? {
        return Ok(Rotation::Rejected);
    }

    let refresh = issue_refresh_token(&tx, session_id).await?;
    tx.conn()
        .execute_raw(statement(
            "UPDATE refresh_tokens SET consumed_at = now(), replaced_by_id = $2 WHERE id = $1",
            vec![token_id.into(), refresh.id.into()],
        ))
        .await?;
    tx.conn()
        .execute_raw(statement(
            "UPDATE sessions SET last_used_at = now() WHERE id = $1",
            vec![session_id.into()],
        ))
        .await?;
    tx.commit().await?;

    Ok(Rotation::Rotated(IssuedTokens {
        session_id,
        access_token: mint(jwt, user_id, session_id)?,
        refresh_token: refresh.token,
        refresh_expires_at: refresh.expires_at,
    }))
}

/// Ends one session. Its access tokens stop working at the next liveness check and
/// its refresh tokens are refused.
///
/// # Errors
///
/// Returns the database error if the update fails.
pub async fn revoke(
    db: &DatabaseConnection,
    session_id: Uuid,
    reason: SessionRevocationReason,
) -> loco_rs::Result<()> {
    let tx = identity::begin(db).await?;
    revoke_in(&tx, session_id, reason).await?;
    tx.commit().await?;
    Ok(())
}

/// Ends the session a refresh token belongs to. Used at sign-out when the access
/// token has already expired but the refresh cookie is still present. Returns the
/// session that was ended, if the token was known.
///
/// # Errors
///
/// Returns the database error if the update fails.
pub async fn revoke_by_refresh_token(
    db: &DatabaseConnection,
    presented: &str,
    reason: SessionRevocationReason,
) -> loco_rs::Result<Option<Uuid>> {
    let tx = identity::begin(db).await?;
    let session = tx
        .conn()
        .query_one_raw(statement(
            "SELECT session_id FROM refresh_tokens WHERE token_hash = $1",
            vec![tokens::hash_opaque(presented).to_vec().into()],
        ))
        .await?
        .map(|row| row.try_get::<Uuid>("", "session_id"))
        .transpose()?;
    if let Some(session_id) = session {
        revoke_in(&tx, session_id, reason).await?;
    }
    tx.commit().await?;
    Ok(session)
}

/// Ends every live session of a user, optionally sparing the one making the
/// request. Returns how many were revoked.
///
/// # Errors
///
/// Returns the database error if the update fails.
pub async fn revoke_all(
    db: &DatabaseConnection,
    user_id: Uuid,
    reason: SessionRevocationReason,
    except: Option<Uuid>,
) -> loco_rs::Result<u64> {
    let tx = identity::begin(db).await?;
    let result = tx
        .conn()
        .execute_raw(statement(
            "UPDATE sessions
             SET revoked_at = now(), revoked_reason = $2::session_revocation_reason
             WHERE user_id = $1 AND revoked_at IS NULL
               AND ($3::uuid IS NULL OR id <> $3::uuid)",
            vec![user_id.into(), reason_text(reason).into(), except.into()],
        ))
        .await?;
    tx.commit().await?;
    Ok(result.rows_affected())
}

/// Whether the session behind an access token is still live.
///
/// # Errors
///
/// Returns the database error if the query fails.
pub async fn is_live(db: &DatabaseConnection, session_id: Uuid) -> loco_rs::Result<bool> {
    let row = db
        .query_one_raw(statement(
            "SELECT 1 AS live FROM sessions WHERE id = $1 AND revoked_at IS NULL",
            vec![session_id.into()],
        ))
        .await?;
    Ok(row.is_some())
}

struct IssuedRefresh {
    id: Uuid,
    token: String,
    expires_at: DateTimeWithTimeZone,
}

async fn issue_refresh_token(tx: &IdentityTx, session_id: Uuid) -> loco_rs::Result<IssuedRefresh> {
    let refresh = tokens::new_opaque();
    let row = tx
        .conn()
        .query_one_raw(statement(
            "INSERT INTO refresh_tokens (session_id, token_hash, expires_at)
             VALUES ($1, $2, now() + make_interval(secs => $3))
             RETURNING id, expires_at",
            vec![
                session_id.into(),
                refresh.hash.to_vec().into(),
                f64::from(u32::try_from(REFRESH_TOKEN_TTL_SECONDS).unwrap_or(u32::MAX)).into(),
            ],
        ))
        .await?
        .ok_or_else(|| loco_rs::Error::string("refresh token insert returned no row"))?;
    Ok(IssuedRefresh {
        id: row.try_get("", "id")?,
        token: refresh.token,
        expires_at: row.try_get("", "expires_at")?,
    })
}

async fn revoke_in(
    tx: &IdentityTx,
    session_id: Uuid,
    reason: SessionRevocationReason,
) -> loco_rs::Result<()> {
    tx.conn()
        .execute_raw(statement(
            "UPDATE sessions
             SET revoked_at = now(), revoked_reason = $2::session_revocation_reason
             WHERE id = $1 AND revoked_at IS NULL",
            vec![session_id.into(), reason_text(reason).into()],
        ))
        .await?;
    Ok(())
}

fn mint(jwt: &JWT, user_id: Uuid, session_id: Uuid) -> loco_rs::Result<String> {
    tokens::mint_access(jwt, user_id, session_id).map_err(loco_rs::Error::wrap)
}

fn reason_text(reason: SessionRevocationReason) -> String {
    use sea_orm::ActiveEnum;
    reason.to_value()
}

fn statement(sql: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, sql, values)
}
