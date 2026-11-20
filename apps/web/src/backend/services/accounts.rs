//! Account creation and the sign-in credential check.
//!
//! Signing up builds a complete, usable tenant in one transaction: the user, their
//! credentials, a workspace, an owner membership, a wallet, an email verification
//! token and the audit entry. Partially built accounts are the kind of state found
//! weeks later through a support ticket, so there is deliberately no path that
//! produces one.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr, SqlErr, Statement,
    TransactionTrait, prelude::Uuid,
};
use serde_json::json;

use super::{
    RequestContext,
    audit::{self, AuditAction, AuditEntry},
    slug,
};
use crate::backend::{
    auth::{
        password,
        tokens::{self, EMAIL_VERIFICATION_TTL_SECONDS},
    },
    db::{Scope, identity, scope},
};

pub const NAME_MAX_CHARS: usize = 80;

pub struct SignUpInput {
    pub email: String,
    pub name: String,
    pub password: String,
    pub workspace_name: String,
    pub request: RequestContext,
}

/// A problem with one submitted field. `field` matches the form's input name, so
/// the page can show the message beside it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldError {
    pub field: &'static str,
    pub message: String,
}

pub struct CreatedAccount {
    pub user_id: Uuid,
    pub workspace_id: Uuid,
    pub workspace_slug: String,
    /// Sent by email. Held here once, never stored in plaintext.
    pub verification_token: String,
}

impl std::fmt::Debug for CreatedAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CreatedAccount")
            .field("user_id", &self.user_id)
            .field("workspace_id", &self.workspace_id)
            .field("workspace_slug", &self.workspace_slug)
            .finish_non_exhaustive()
    }
}

#[derive(Debug)]
pub enum SignUp {
    Created(CreatedAccount),
    /// Reported rather than hidden. Hiding it would avoid confirming that an address
    /// is registered, at the cost of a form that appears to work and produces no
    /// account; the sign-in form reveals the same thing to anyone determined.
    EmailTaken,
    Invalid(Vec<FieldError>),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SignedIn {
    pub user_id: Uuid,
    pub name: String,
    pub email_verified: bool,
}

#[must_use]
pub fn normalise_email(email: &str) -> String {
    email.trim().to_lowercase()
}

/// The same shape as the `users_email_shape` constraint: something, `@`, something,
/// a dot, something, and no whitespace anywhere.
fn email_is_plausible(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    let Some((host, tld)) = domain.rsplit_once('.') else {
        return false;
    };
    !email.chars().any(char::is_whitespace)
        && !domain.contains('@')
        && !local.is_empty()
        && !host.is_empty()
        && !tld.is_empty()
}

fn name_complaint(value: &str, what: &str) -> Option<String> {
    let length = value.trim().chars().count();
    if length == 0 {
        Some(format!("Enter {what}."))
    } else if length > NAME_MAX_CHARS {
        Some(format!("Keep {what} to {NAME_MAX_CHARS} characters."))
    } else {
        None
    }
}

fn validate(input: &SignUpInput) -> Vec<FieldError> {
    let mut errors = Vec::new();
    if let Some(message) = name_complaint(&input.name, "your name") {
        errors.push(FieldError {
            field: "name",
            message,
        });
    }
    if !email_is_plausible(&normalise_email(&input.email)) {
        errors.push(FieldError {
            field: "email",
            message: "Enter an email address, like ama@example.com.".to_owned(),
        });
    }
    if let Some(message) = name_complaint(&input.workspace_name, "a workspace name") {
        errors.push(FieldError {
            field: "workspaceName",
            message,
        });
    }
    if let Some(message) = password::complaint(&input.password) {
        errors.push(FieldError {
            field: "password",
            message,
        });
    }
    errors
}

/// Creates a user and their first workspace, or reports why it could not.
///
/// # Errors
///
/// Returns an error for database or hashing failures. Invalid input and a taken
/// email are outcomes, not errors.
pub async fn sign_up(db: &DatabaseConnection, input: SignUpInput) -> loco_rs::Result<SignUp> {
    let errors = validate(&input);
    if !errors.is_empty() {
        return Ok(SignUp::Invalid(errors));
    }

    let email = normalise_email(&input.email);
    let name = input.name.trim().to_owned();
    let workspace_name = input.workspace_name.trim().to_owned();
    // Hashed before the transaction opens, so a deliberately slow hash does not hold
    // a database connection and its locks.
    let password_hash = password::hash(input.password).await?;
    let verification = tokens::new_opaque();

    let tx = scope::begin(db, Scope::none()).await?;
    let Some(user_id) = insert_user(tx.conn(), &email, &name).await? else {
        return Ok(SignUp::EmailTaken);
    };
    execute(
        tx.conn(),
        "INSERT INTO user_credentials (user_id, password_hash) VALUES ($1, $2)",
        vec![user_id.into(), password_hash.into()],
    )
    .await?;

    // The id is generated here rather than by the database so the scope can name it
    // before the row exists. Under row-level security, `INSERT ... RETURNING` needs
    // the new row to be visible, and a workspace inserted outside its own scope is
    // visible through no policy.
    let workspace_id = Uuid::new_v4();
    tx.rescope(Scope::workspace(workspace_id, user_id)).await?;
    let workspace_slug = insert_workspace(tx.conn(), workspace_id, &workspace_name).await?;

    execute(
        tx.conn(),
        "INSERT INTO members (workspace_id, user_id, role, accepted_at)
         VALUES ($1, $2, 'owner', now())",
        vec![workspace_id.into(), user_id.into()],
    )
    .await?;
    execute(
        tx.conn(),
        "INSERT INTO wallets (workspace_id) VALUES ($1)",
        vec![workspace_id.into()],
    )
    .await?;
    execute(
        tx.conn(),
        "INSERT INTO email_verification_tokens (user_id, token_hash, expires_at)
         VALUES ($1, $2, now() + make_interval(secs => $3))",
        vec![
            user_id.into(),
            verification.hash.to_vec().into(),
            seconds(EMAIL_VERIFICATION_TTL_SECONDS).into(),
        ],
    )
    .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(user_id),
            action: AuditAction::WorkspaceCreated,
            subject_type: "Workspace",
            subject_id: Some(workspace_id),
            before: None,
            after: Some(json!({ "name": workspace_name, "slug": workspace_slug })),
            request: Some(input.request),
        },
    )
    .await?;
    tx.commit().await?;

    Ok(SignUp::Created(CreatedAccount {
        user_id,
        workspace_id,
        workspace_slug,
        verification_token: verification.token,
    }))
}

/// Checks a password. `None` for an unknown address and for a wrong password alike,
/// having spent comparable time on either.
///
/// # Errors
///
/// Returns the database error if the lookup fails.
pub async fn verify_credentials(
    db: &DatabaseConnection,
    email: &str,
    password_attempt: &str,
) -> loco_rs::Result<Option<SignedIn>> {
    let tx = identity::begin(db).await?;
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT u.id, u.name, u.email_verified_at IS NOT NULL AS verified, c.password_hash
             FROM users u JOIN user_credentials c ON c.user_id = u.id
             WHERE u.email = $1 AND u.deleted_at IS NULL",
            [normalise_email(email).into()],
        ))
        .await?;
    tx.commit().await?;

    let Some(row) = row else {
        // Without this, the response time tells an attacker which addresses exist.
        password::burn_verification_time(password_attempt.to_owned()).await;
        return Ok(None);
    };
    let hash: String = row.try_get("", "password_hash")?;
    if !password::verify(password_attempt.to_owned(), hash).await {
        return Ok(None);
    }
    Ok(Some(SignedIn {
        user_id: row.try_get("", "id")?,
        name: row.try_get("", "name")?,
        email_verified: row.try_get("", "verified")?,
    }))
}

/// `None` when the address is already registered.
///
/// The unique index covers live users only, so a deleted address becomes available
/// again. A partial index cannot be an `ON CONFLICT` target, and checking first
/// would race, which leaves catching the violation. It runs in a savepoint because
/// in PostgreSQL a failed statement aborts the whole transaction; rolling back the
/// savepoint keeps the outer transaction usable.
async fn insert_user(
    conn: &DatabaseTransaction,
    email: &str,
    name: &str,
) -> Result<Option<Uuid>, DbErr> {
    let savepoint = conn.begin().await?;
    let inserted = savepoint
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO users (email, name) VALUES ($1, $2) RETURNING id",
            [email.into(), name.into()],
        ))
        .await;
    match inserted {
        Ok(Some(row)) => {
            let id = row.try_get("", "id")?;
            savepoint.commit().await?;
            Ok(Some(id))
        }
        Ok(None) => Err(DbErr::Custom("user insert returned no row".to_owned())),
        Err(error) if matches!(error.sql_err(), Some(SqlErr::UniqueConstraintViolation(_))) => {
            savepoint.rollback().await?;
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

async fn insert_workspace<C: ConnectionTrait>(
    conn: &C,
    id: Uuid,
    name: &str,
) -> loco_rs::Result<String> {
    for candidate in slug::candidates(name) {
        let inserted = conn
            .query_one_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "INSERT INTO workspaces (id, name, slug) VALUES ($1, $2, $3)
                 ON CONFLICT (slug) DO NOTHING RETURNING slug",
                [id.into(), name.into(), candidate.into()],
            ))
            .await?;
        if let Some(row) = inserted {
            return Ok(row.try_get("", "slug")?);
        }
    }
    Err(loco_rs::Error::string(
        "could not find an available workspace slug",
    ))
}

async fn execute<C: ConnectionTrait>(
    conn: &C,
    sql: &str,
    values: Vec<sea_orm::Value>,
) -> Result<(), DbErr> {
    conn.execute_raw(Statement::from_sql_and_values(
        DbBackend::Postgres,
        sql,
        values,
    ))
    .await?;
    Ok(())
}

fn seconds(value: u64) -> f64 {
    f64::from(u32::try_from(value).unwrap_or(u32::MAX))
}
