//! Email verification and password reset.
//!
//! Both use single-use tokens stored as hashes, in separate tables, so one cannot be
//! redeemed at the other's endpoint. Neither flow reveals whether an address is
//! registered: the caller answers identically either way, which is why
//! [`request_password_reset`] returns `None` rather than an error.

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};

use super::{
    RequestContext,
    accounts::normalise_email,
    audit::{self, AuditAction, UserEvent},
    memberships,
};
use crate::backend::{
    auth::{
        password,
        tokens::{self, EMAIL_VERIFICATION_TTL_SECONDS, PASSWORD_RESET_TTL_SECONDS},
    },
    db::{Scope, identity, scope},
    models::enums::SessionRevocationReason,
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmailVerification {
    Verified {
        user_id: Uuid,
    },
    AlreadyVerified {
        user_id: Uuid,
    },
    /// Unknown, expired, superseded or already used.
    Invalid,
}

pub struct ResetRequest {
    /// Sent by email. Held here once, never stored in plaintext.
    pub token: String,
    pub user_id: Uuid,
    pub name: String,
}

impl std::fmt::Debug for ResetRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResetRequest")
            .field("user_id", &self.user_id)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PasswordReset {
    Reset {
        user_id: Uuid,
        sessions_revoked: u64,
        memberships_accepted: u64,
    },
    /// The new password breaks the policy. The token is left unspent.
    WeakPassword(String),
    /// Unknown, expired, superseded or already used.
    Invalid,
}

/// Issues a fresh verification token, retiring any outstanding one. `None` when the
/// user is unknown or already verified.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn issue_email_verification(
    db: &DatabaseConnection,
    user_id: Uuid,
) -> loco_rs::Result<Option<String>> {
    let tx = identity::begin(db).await?;
    let unverified = tx
        .conn()
        .query_one_raw(statement(
            "SELECT 1 AS unverified FROM users
             WHERE id = $1 AND deleted_at IS NULL AND email_verified_at IS NULL
             FOR UPDATE",
            vec![user_id.into()],
        ))
        .await?;
    if unverified.is_none() {
        return Ok(None);
    }
    let token = tokens::new_opaque();
    retire_and_insert(
        tx.conn(),
        "email_verification_tokens",
        user_id,
        &token.hash,
        EMAIL_VERIFICATION_TTL_SECONDS,
    )
    .await?;
    tx.commit().await?;
    Ok(Some(token.token))
}

/// Redeems a verification token.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn verify_email(
    db: &DatabaseConnection,
    presented: &str,
) -> loco_rs::Result<EmailVerification> {
    let tx = scope::begin(db, Scope::none()).await?;
    let Some(row) = tx
        .conn()
        .query_one_raw(statement(
            "SELECT t.id, t.user_id,
                    u.email_verified_at IS NOT NULL AS verified,
                    t.consumed_at IS NULL AND t.expires_at > now() AS usable
             FROM email_verification_tokens t
             JOIN users u ON u.id = t.user_id
             WHERE t.token_hash = $1 AND u.deleted_at IS NULL
             FOR UPDATE OF t",
            vec![tokens::hash_opaque(presented).to_vec().into()],
        ))
        .await?
    else {
        return Ok(EmailVerification::Invalid);
    };
    let token_id: Uuid = row.try_get("", "id")?;
    let user_id: Uuid = row.try_get("", "user_id")?;
    if row.try_get::<bool>("", "verified")? {
        return Ok(EmailVerification::AlreadyVerified { user_id });
    }
    if !row.try_get::<bool>("", "usable")? {
        return Ok(EmailVerification::Invalid);
    }

    execute(
        tx.conn(),
        "UPDATE email_verification_tokens SET consumed_at = now() WHERE id = $1",
        vec![token_id.into()],
    )
    .await?;
    execute(
        tx.conn(),
        "UPDATE users SET email_verified_at = now() WHERE id = $1",
        vec![user_id.into()],
    )
    .await?;
    audit::record_across_user_workspaces(
        &tx,
        user_id,
        UserEvent {
            action: AuditAction::EmailVerified,
            request: None,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(EmailVerification::Verified { user_id })
}

/// Issues a reset token for a known address, retiring any outstanding one. `None`
/// for an unknown address; the caller must answer identically in both cases.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn request_password_reset(
    db: &DatabaseConnection,
    email: &str,
) -> loco_rs::Result<Option<ResetRequest>> {
    let tx = identity::begin(db).await?;
    let Some(user) = tx
        .conn()
        .query_one_raw(statement(
            "SELECT id, name FROM users WHERE email = $1 AND deleted_at IS NULL FOR UPDATE",
            vec![normalise_email(email).into()],
        ))
        .await?
    else {
        return Ok(None);
    };
    let user_id: Uuid = user.try_get("", "id")?;
    let token = tokens::new_opaque();
    retire_and_insert(
        tx.conn(),
        "password_reset_tokens",
        user_id,
        &token.hash,
        PASSWORD_RESET_TTL_SECONDS,
    )
    .await?;
    tx.commit().await?;
    Ok(Some(ResetRequest {
        token: token.token,
        user_id,
        name: user.try_get("", "name")?,
    }))
}

/// Sets a new password from a reset token.
///
/// In one transaction: the token and every other outstanding reset token for the user
/// are consumed, the password changes, pending invitations are accepted, the event is
/// audited in every workspace, and **every** session is revoked. Revoking inside the
/// transaction means there is no moment where the new password exists alongside a
/// session the old one opened.
///
/// # Errors
///
/// Returns an error if hashing or a query fails.
pub async fn reset_password(
    db: &DatabaseConnection,
    presented: &str,
    new_password: String,
    request: RequestContext,
) -> loco_rs::Result<PasswordReset> {
    if let Some(complaint) = password::complaint(&new_password) {
        return Ok(PasswordReset::WeakPassword(complaint));
    }
    let password_hash = password::hash(new_password).await?;

    let tx = scope::begin(db, Scope::none()).await?;
    let Some(row) = tx
        .conn()
        .query_one_raw(statement(
            "SELECT t.user_id, t.consumed_at IS NULL AND t.expires_at > now() AS usable
             FROM password_reset_tokens t
             JOIN users u ON u.id = t.user_id
             WHERE t.token_hash = $1 AND u.deleted_at IS NULL
             FOR UPDATE OF t",
            vec![tokens::hash_opaque(presented).to_vec().into()],
        ))
        .await?
    else {
        return Ok(PasswordReset::Invalid);
    };
    if !row.try_get::<bool>("", "usable")? {
        return Ok(PasswordReset::Invalid);
    }
    let user_id: Uuid = row.try_get("", "user_id")?;

    execute(
        tx.conn(),
        "UPDATE password_reset_tokens
         SET consumed_at = now(),
             redeemed_ip = CASE WHEN token_hash = $2 THEN $3 ELSE redeemed_ip END
         WHERE user_id = $1 AND consumed_at IS NULL",
        vec![
            user_id.into(),
            tokens::hash_opaque(presented).to_vec().into(),
            request.ip_address.clone().into(),
        ],
    )
    .await?;
    // An insert as well as an update: someone invited before they had an account
    // has no credentials row yet, and this is how they first get one. An update
    // alone would change nothing and still report success.
    execute(
        tx.conn(),
        "INSERT INTO user_credentials (user_id, password_hash, password_changed_at)
         VALUES ($1, $2, now())
         ON CONFLICT (user_id) DO UPDATE
         SET password_hash = EXCLUDED.password_hash, password_changed_at = now()",
        vec![user_id.into(), password_hash.into()],
    )
    .await?;
    // The token arrived by email, so using it proves control of the address. An
    // invited person would otherwise be asked to confirm the address they just used.
    execute(
        tx.conn(),
        "UPDATE users SET email_verified_at = now()
         WHERE id = $1 AND email_verified_at IS NULL",
        vec![user_id.into()],
    )
    .await?;
    let memberships_accepted = memberships::accept_pending(&tx, user_id).await?;
    audit::record_across_user_workspaces(
        &tx,
        user_id,
        UserEvent {
            action: AuditAction::PasswordReset,
            request: Some(request),
        },
    )
    .await?;
    let sessions_revoked = tx
        .conn()
        .execute_raw(statement(
            "UPDATE sessions
             SET revoked_at = now(), revoked_reason = $2::session_revocation_reason
             WHERE user_id = $1 AND revoked_at IS NULL",
            vec![
                user_id.into(),
                sea_orm::ActiveEnum::to_value(&SessionRevocationReason::PasswordChanged).into(),
            ],
        ))
        .await?
        .rows_affected();
    tx.commit().await?;

    Ok(PasswordReset::Reset {
        user_id,
        sessions_revoked,
        memberships_accepted,
    })
}

/// Consumes a user's outstanding tokens in `table` and inserts a new one.
pub(super) async fn retire_and_insert<C: ConnectionTrait>(
    conn: &C,
    table: &'static str,
    user_id: Uuid,
    hash: &[u8; 32],
    ttl_seconds: u64,
) -> loco_rs::Result<()> {
    execute(
        conn,
        &format!(
            "UPDATE {table} SET consumed_at = now() WHERE user_id = $1 AND consumed_at IS NULL"
        ),
        vec![user_id.into()],
    )
    .await?;
    execute(
        conn,
        &format!(
            "INSERT INTO {table} (user_id, token_hash, expires_at)
             VALUES ($1, $2, now() + make_interval(secs => $3))"
        ),
        vec![
            user_id.into(),
            hash.to_vec().into(),
            f64::from(u32::try_from(ttl_seconds).unwrap_or(u32::MAX)).into(),
        ],
    )
    .await
}

async fn execute<C: ConnectionTrait>(
    conn: &C,
    sql: &str,
    values: Vec<sea_orm::Value>,
) -> loco_rs::Result<()> {
    conn.execute_raw(statement(sql, values)).await?;
    Ok(())
}

fn statement(sql: &str, values: Vec<sea_orm::Value>) -> Statement {
    Statement::from_sql_and_values(DbBackend::Postgres, sql, values)
}
