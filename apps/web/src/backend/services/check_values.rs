//! Values used in place of an environment's variables only while a release is checked,
//! such as the address of a test database.
//!
//! Sealed like the variables in [`super::secrets`], and with the same permissions. One
//! set per environment, with no versions: what a check should use depends on what there
//! is to test with now, not on when the release was made.
//!
//! They can be replaced or removed, but never read back.

use std::collections::BTreeMap;

use sea_orm::{ConnectionTrait, DatabaseConnection, DbBackend, Statement, prelude::Uuid};
use serde_json::json;

use super::{
    Refused, RequestContext,
    audit::{self, AuditAction, AuditEntry},
    secrets,
};
use crate::backend::{auth::rbac::Capability, db::scope::ScopedTx};

async fn read(
    tx: &ScopedTx,
    key: &[u8; 32],
    environment_id: Uuid,
) -> loco_rs::Result<BTreeMap<String, String>> {
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT encrypted_values FROM release_check_variables WHERE environment_id = $1",
            [environment_id.into()],
        ))
        .await?;
    match row {
        None => Ok(BTreeMap::new()),
        Some(row) => {
            let sealed: Vec<u8> = row.try_get("", "encrypted_values")?;
            secrets::open(key, &sealed)
        }
    }
}

/// The names that have a value for checks.
///
/// # Errors
///
/// As [`secrets::list`].
pub async fn list(
    db: &DatabaseConnection,
    key: &[u8; 32],
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<Result<Vec<String>, Refused>> {
    let tx = match secrets::allowed(db, workspace_id, actor, Capability::SecretList).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !secrets::environment_exists(&tx, workspace_id, environment_id, false).await? {
        return Ok(Err(Refused::NotFound));
    }
    let values = read(&tx, key, environment_id).await?;
    tx.commit().await?;
    Ok(Ok(values.into_keys().collect()))
}

/// Sets one value, or removes it if there is none.
///
/// # Errors
///
/// As [`secrets::list`].
#[allow(clippy::too_many_arguments)]
pub async fn change(
    db: &DatabaseConnection,
    key: &[u8; 32],
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    name: &str,
    value: Option<&str>,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<(), Refused>> {
    if let Some(Err(refused)) = value.map(|value| secrets::acceptable(name, value)) {
        return Ok(Err(refused));
    }
    let tx = match secrets::allowed(db, workspace_id, actor, Capability::SecretWrite).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    // Locked, so that two changes at once both count.
    if !secrets::environment_exists(&tx, workspace_id, environment_id, true).await? {
        return Ok(Err(Refused::NotFound));
    }
    let mut values = read(&tx, key, environment_id).await?;
    let before: Vec<String> = values.keys().cloned().collect();
    let changed = match value {
        Some(value) => secrets::insert(&mut values, name, value),
        None => values.remove(name).map(|_| ()).ok_or(Refused::NotFound),
    };
    if let Err(refused) = changed {
        return Ok(Err(refused));
    }

    // No row when there are none: the release step takes one to mean that checks have
    // something of their own to test with.
    if values.is_empty() {
        tx.conn()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "DELETE FROM release_check_variables WHERE environment_id = $1",
                [environment_id.into()],
            ))
            .await?;
    } else {
        tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO release_check_variables (environment_id, workspace_id, encrypted_values)
             VALUES ($1, $2, $3)
             ON CONFLICT (environment_id) DO UPDATE
                 SET encrypted_values = excluded.encrypted_values, updated_at = now()",
            [
                environment_id.into(),
                workspace_id.into(),
                secrets::seal(key, &values)?.into(),
            ],
        ))
        .await?;
    }
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::SecretUpdated,
            subject_type: "Environment",
            subject_id: Some(environment_id),
            // Names only, never values.
            before: Some(json!({ "release_check": true, "names": before })),
            after: Some(json!({
                "release_check": true,
                "names": values.keys().collect::<Vec<_>>(),
            })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(()))
}
