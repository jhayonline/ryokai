//! Environment variables: stored encrypted, versioned, one change at a time.
//!
//! An environment's variables are one encrypted set per version in `secret_bundles`.
//! `releaser` attaches the newest version to each new revision and `conductor`
//! decrypts it into the running site's Kubernetes Secret. A rollback uses the newest
//! version too, unless the customer asks for the one the revision shipped with, which
//! can hold values replaced since. Versions are never edited (m0042).
//!
//! The byte layout is `nonce(12) || ciphertext || tag(16)`, AES-256-GCM over a JSON
//! object of strings: exactly what `workers/conductor/src/secrets.rs` opens.
//!
//! Values never appear in a log, an error or an audit entry. The web tier decrypts a
//! set only to apply one change or to reveal one value that someone asked for.

use std::collections::BTreeMap;

use aes_gcm::{
    Aes256Gcm, Key, Nonce,
    aead::{Aead, AeadCore, KeyInit, OsRng},
};
use base64::Engine as _;
use sea_orm::{
    ConnectionTrait, DatabaseConnection, DbBackend, Statement,
    prelude::{DateTimeWithTimeZone, Uuid},
};
use serde_json::json;

use super::{
    Refused, RequestContext,
    accounts::FieldError,
    audit::{self, AuditAction, AuditEntry},
    workspaces::role_in,
};
use crate::backend::{
    auth::rbac::{self, Capability},
    db::{
        Scope,
        scope::{self, ScopedTx},
    },
};

const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

/// Names Ryokai sets itself. Shadowing `PORT` makes the site listen where its
/// Service does not point: it builds, starts, and never becomes ready.
pub const RESERVED: [&str; 4] = [
    "PORT",
    "RYOKAI_ENVIRONMENT",
    "RYOKAI_REVISION",
    "RYOKAI_RELEASE_CHECK",
];

/// A Kubernetes Secret holds at most 1 MB; these keep a set well inside it.
pub const MAX_VARIABLES: usize = 100;
pub const MAX_VALUE_BYTES: usize = 32 * 1024;
const MAX_NAME_LEN: usize = 255;

/// The development key, the same one `deploy/local/workers.sh` gives `conductor`, so
/// a local deploy can open what the local web app sealed. Never used in production.
const DEVELOPMENT_KEY: &str = "cnlva2FpLWxvY2FsLWRldmVsb3BtZW50LWtleS0wMDE=";

/// The 32-byte key, from `RYOKAI_SECRET_KEY` (base64).
///
/// Outside production a missing key falls back to the development one. In
/// production it is required: a made-up key would seal variables nothing can open.
///
/// # Errors
///
/// When the key is missing in production, not base64, or not exactly 32 bytes.
pub fn key_from_env(production: bool) -> loco_rs::Result<[u8; 32]> {
    let raw = match std::env::var("RYOKAI_SECRET_KEY") {
        Ok(value) if !value.trim().is_empty() => value,
        _ if production => return Err(loco_rs::Error::string("RYOKAI_SECRET_KEY is not set")),
        _ => DEVELOPMENT_KEY.to_owned(),
    };
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(raw.trim())
        .map_err(|_| loco_rs::Error::string("RYOKAI_SECRET_KEY is not valid base64"))?;
    <[u8; 32]>::try_from(bytes.as_slice())
        .map_err(|_| loco_rs::Error::string("RYOKAI_SECRET_KEY must decode to exactly 32 bytes"))
}

/// Encrypts a set of variables with a fresh nonce.
///
/// # Errors
///
/// Only if the cipher fails, which it does not for in-memory input.
pub fn seal(key: &[u8; 32], values: &BTreeMap<String, String>) -> loco_rs::Result<Vec<u8>> {
    let cipher = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key));
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let plaintext = serde_json::to_vec(values)?;
    let ciphertext = cipher
        .encrypt(&nonce, plaintext.as_slice())
        .map_err(|_| loco_rs::Error::string("the variables could not be encrypted"))?;
    let mut sealed = nonce.to_vec();
    sealed.extend_from_slice(&ciphertext);
    Ok(sealed)
}

/// Decrypts a set. The error never says why: a failure means the wrong key or
/// tampered bytes, and saying which helps nobody who is entitled to know.
///
/// # Errors
///
/// When the bytes are too short, were sealed with another key, or were altered.
pub fn open(key: &[u8; 32], sealed: &[u8]) -> loco_rs::Result<BTreeMap<String, String>> {
    let unreadable = || loco_rs::Error::string("the environment's variables could not be read");
    if sealed.len() < NONCE_LEN + TAG_LEN {
        return Err(unreadable());
    }
    let (nonce, ciphertext) = sealed.split_at(NONCE_LEN);
    let plaintext = Aes256Gcm::new(Key::<Aes256Gcm>::from_slice(key))
        .decrypt(Nonce::from_slice(nonce), ciphertext)
        .map_err(|_| unreadable())?;
    serde_json::from_slice(&plaintext).map_err(|_| unreadable())
}

/// Why a name cannot be used, if it cannot.
#[must_use]
pub fn complaint_about(name: &str) -> Option<String> {
    let mut chars = name.chars();
    let valid = matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_')
        && chars.all(|c| c.is_ascii_alphanumeric() || c == '_');
    if name.is_empty() {
        Some("Give the variable a name.".to_owned())
    } else if !valid || name.len() > MAX_NAME_LEN {
        Some(
            "Use letters, numbers and underscores, starting with a letter or underscore."
                .to_owned(),
        )
    } else if RESERVED.contains(&name) {
        Some(format!("{name} is set by Ryokai and cannot be overridden."))
    } else {
        None
    }
}

/// Reads variables pasted as a `.env` file: `KEY=value` per line, with blank lines,
/// `#` comments and a leading `export ` allowed, and one pair of matching quotes around
/// a value removed. Every line that is not one of those is reported by number.
///
/// # Errors
///
/// The problems, one per line that could not be read or whose name is not allowed.
pub fn parse_env(text: &str) -> Result<BTreeMap<String, String>, Vec<String>> {
    let mut values = BTreeMap::new();
    let mut problems = Vec::new();
    for (index, raw) in text.lines().enumerate() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let line = line.strip_prefix("export ").unwrap_or(line);
        let Some((name, value)) = line.split_once('=') else {
            problems.push(format!("Line {}: write it as NAME=value.", index + 1));
            continue;
        };
        let name = name.trim();
        if let Some(complaint) = complaint_about(name) {
            problems.push(format!("Line {}: {complaint}", index + 1));
            continue;
        }
        let value = value.trim();
        let value = [('"', '"'), ('\'', '\'')]
            .iter()
            .find_map(|(open, close)| {
                value
                    .strip_prefix(*open)
                    .and_then(|rest| rest.strip_suffix(*close))
            })
            .unwrap_or(value);
        if value.len() > MAX_VALUE_BYTES {
            problems.push(format!(
                "Line {}: values can be at most {} KB.",
                index + 1,
                MAX_VALUE_BYTES / 1024
            ));
            continue;
        }
        values.insert(name.to_owned(), value.to_owned());
    }
    if values.len() > MAX_VARIABLES {
        problems.push(format!(
            "An environment can have at most {MAX_VARIABLES} variables."
        ));
    }
    if problems.is_empty() {
        Ok(values)
    } else {
        Err(problems)
    }
}

/// What everyone who can see the project sees: names, never values.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Listing {
    /// 0 when nothing has ever been set.
    pub version: i32,
    pub names: Vec<String>,
    pub updated_at: Option<DateTimeWithTimeZone>,
}

/// One change, as the audit log and the caller see it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Saved {
    pub version: i32,
    pub count: usize,
}

pub(super) fn invalid(field: &'static str, message: String) -> Refused {
    Refused::Invalid(vec![FieldError { field, message }])
}

pub(super) async fn allowed(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    capability: Capability,
) -> loco_rs::Result<Result<ScopedTx, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, capability) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    Ok(Ok(tx))
}

/// Whether the environment exists in this workspace. With `lock`, it is also held
/// until the transaction ends, so two changes to one environment's variables happen
/// one after the other and neither is lost.
pub(super) async fn environment_exists(
    tx: &ScopedTx,
    workspace_id: Uuid,
    environment_id: Uuid,
    lock: bool,
) -> loco_rs::Result<bool> {
    let sql = format!(
        "SELECT id FROM environments WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL{}",
        if lock { " FOR UPDATE" } else { "" }
    );
    Ok(tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            sql,
            [environment_id.into(), workspace_id.into()],
        ))
        .await?
        .is_some())
}

/// The newest version: its number, its variables and when it was written.
async fn newest(
    tx: &ScopedTx,
    key: &[u8; 32],
    environment_id: Uuid,
) -> loco_rs::Result<(i32, BTreeMap<String, String>, Option<DateTimeWithTimeZone>)> {
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT version, encrypted_values, created_at FROM secret_bundles
             WHERE environment_id = $1 ORDER BY version DESC LIMIT 1",
            [environment_id.into()],
        ))
        .await?;
    match row {
        None => Ok((0, BTreeMap::new(), None)),
        Some(row) => {
            let sealed: Vec<u8> = row.try_get("", "encrypted_values")?;
            Ok((
                row.try_get("", "version")?,
                open(key, &sealed)?,
                Some(row.try_get("", "created_at")?),
            ))
        }
    }
}

/// The names of an environment's variables. Knowing `DATABASE_URL` is set is part of
/// understanding a deployment; knowing what it is, is not.
///
/// # Errors
///
/// Returns the database error if a query fails, or an error if the stored set
/// cannot be decrypted with `key`.
pub async fn list(
    db: &DatabaseConnection,
    key: &[u8; 32],
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<Result<Listing, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::SecretList).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !environment_exists(&tx, workspace_id, environment_id, false).await? {
        return Ok(Err(Refused::NotFound));
    }
    let (version, values, updated_at) = newest(&tx, key, environment_id).await?;
    tx.commit().await?;
    Ok(Ok(Listing {
        version,
        names: values.into_keys().collect(),
        updated_at,
    }))
}

/// One value, asked for by name. One at a time, so reading a secret is a deliberate
/// act that leaves an audit entry naming which one.
///
/// # Errors
///
/// As [`list`].
pub async fn reveal(
    db: &DatabaseConnection,
    key: &[u8; 32],
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    name: &str,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<String, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::SecretRead).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !environment_exists(&tx, workspace_id, environment_id, false).await? {
        return Ok(Err(Refused::NotFound));
    }
    let (_, mut values, _) = newest(&tx, key, environment_id).await?;
    let Some(value) = values.remove(name) else {
        return Ok(Err(Refused::NotFound));
    };
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::SecretRevealed,
            subject_type: "Environment",
            subject_id: Some(environment_id),
            before: None,
            // The name, never the value.
            after: Some(json!({ "name": name })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(value))
}

/// Refuses a name or a value that cannot be saved.
pub(super) fn acceptable(name: &str, value: &str) -> Result<(), Refused> {
    if let Some(complaint) = complaint_about(name) {
        return Err(invalid("name", complaint));
    }
    if value.len() > MAX_VALUE_BYTES {
        return Err(invalid(
            "value",
            format!("Values can be at most {} KB.", MAX_VALUE_BYTES / 1024),
        ));
    }
    Ok(())
}

/// Adds or replaces one value in a set, unless the set is full.
pub(super) fn insert(
    values: &mut BTreeMap<String, String>,
    name: &str,
    value: &str,
) -> Result<(), Refused> {
    if !values.contains_key(name) && values.len() >= MAX_VARIABLES {
        return Err(invalid(
            "name",
            format!("An environment can have at most {MAX_VARIABLES} variables."),
        ));
    }
    values.insert(name.to_owned(), value.to_owned());
    Ok(())
}

/// Adds a variable, or replaces its value. Writes the next version.
///
/// # Errors
///
/// As [`list`].
#[allow(clippy::too_many_arguments)]
pub async fn set(
    db: &DatabaseConnection,
    key: &[u8; 32],
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    name: &str,
    value: &str,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Saved, Refused>> {
    if let Err(refused) = acceptable(name, value) {
        return Ok(Err(refused));
    }
    change(
        db,
        key,
        workspace_id,
        actor,
        environment_id,
        request,
        |values| insert(values, name, value),
    )
    .await
}

/// Adds or replaces several variables at once, as one new version. The names and
/// values are expected to have passed [`parse_env`].
///
/// # Errors
///
/// As [`list`].
#[allow(clippy::too_many_arguments)]
pub async fn set_many(
    db: &DatabaseConnection,
    key: &[u8; 32],
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    additions: BTreeMap<String, String>,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Saved, Refused>> {
    if let Some((name, complaint)) = additions
        .keys()
        .find_map(|name| complaint_about(name).map(|complaint| (name, complaint)))
    {
        return Ok(Err(invalid("variables", format!("{name}: {complaint}"))));
    }
    change(
        db,
        key,
        workspace_id,
        actor,
        environment_id,
        request,
        |values| {
            values.extend(additions);
            if values.len() > MAX_VARIABLES {
                return Err(invalid(
                    "variables",
                    format!("An environment can have at most {MAX_VARIABLES} variables."),
                ));
            }
            Ok(())
        },
    )
    .await
}

/// Removes a variable. Writes the next version.
///
/// # Errors
///
/// As [`list`].
pub async fn remove(
    db: &DatabaseConnection,
    key: &[u8; 32],
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    name: &str,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Saved, Refused>> {
    change(
        db,
        key,
        workspace_id,
        actor,
        environment_id,
        request,
        |values| values.remove(name).map(|_| ()).ok_or(Refused::NotFound),
    )
    .await
}

/// Reads the newest version under a lock on the environment, applies `edit`, and
/// writes the result as the next version, audited by name.
async fn change(
    db: &DatabaseConnection,
    key: &[u8; 32],
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    request: Option<RequestContext>,
    edit: impl FnOnce(&mut BTreeMap<String, String>) -> Result<(), Refused>,
) -> loco_rs::Result<Result<Saved, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::SecretWrite).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !environment_exists(&tx, workspace_id, environment_id, true).await? {
        return Ok(Err(Refused::NotFound));
    }
    let (previous, mut values, _) = newest(&tx, key, environment_id).await?;
    let before: Vec<String> = values.keys().cloned().collect();
    if let Err(refused) = edit(&mut values) {
        return Ok(Err(refused));
    }
    let version = previous + 1;
    let count = values.len();
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO secret_bundles
                 (workspace_id, environment_id, version, encrypted_values, key_count)
             VALUES ($1, $2, $3, $4, $5)",
            [
                workspace_id.into(),
                environment_id.into(),
                version.into(),
                seal(key, &values)?.into(),
                i32::try_from(count).unwrap_or(i32::MAX).into(),
            ],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::SecretUpdated,
            subject_type: "Environment",
            subject_id: Some(environment_id),
            // Names only, on both sides: which variables changed, never their values.
            before: Some(json!({ "version": previous, "names": before })),
            after: Some(json!({ "version": version, "names": values.keys().collect::<Vec<_>>() })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(Saved { version, count }))
}
