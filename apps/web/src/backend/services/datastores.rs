//! Managed databases and caches, from the customer's side.
//!
//! This service only asks and lists. A row it inserts is a request; `steward` (a
//! separate process holding the tenant clusters' superuser) creates the database and
//! role, writes the connection string into the environment's namespace, and marks it
//! available. The connection string never passes through here: the dashboard shows
//! the name of the variable it arrives as, not its value.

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

/// At most this many per environment. Each is real capacity on a shared cluster.
pub const MAX_PER_ENVIRONMENT: usize = 5;

/// One datastore, as anyone who can see the project sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Datastore {
    pub id: Uuid,
    pub name: String,
    /// `postgres` or `valkey`.
    pub engine: String,
    /// `requested`, `provisioning`, `available`, `restoring`, `failed`, `deleting`.
    pub status: String,
    pub failure_reason: Option<String>,
    pub created_at: DateTimeWithTimeZone,
    pub available_at: Option<DateTimeWithTimeZone>,
}

impl Datastore {
    /// The variable the application reads its connection string from.
    #[must_use]
    pub fn variable(&self) -> String {
        variable_name(&self.name, &self.engine)
    }

    /// For a cache, the variable holding the key prefix it is confined to.
    #[must_use]
    pub fn prefix_variable(&self) -> Option<String> {
        (self.engine == "valkey").then(|| format!("{}_PREFIX", self.name.to_uppercase()))
    }
}

/// `MAIN_DATABASE_URL` for a Postgres called `main`, `CACHE_REDIS_URL` for a cache
/// called `cache`. The same rule `steward` writes the Secret with.
#[must_use]
pub fn variable_name(name: &str, engine: &str) -> String {
    let suffix = if engine == "valkey" {
        "REDIS_URL"
    } else {
        "DATABASE_URL"
    };
    format!("{}_{suffix}", name.to_uppercase())
}

/// Why a name cannot be used, or `None`. The database enforces the same rule; this is
/// the same rule said in words.
#[must_use]
pub fn complaint_about(name: &str) -> Option<&'static str> {
    let valid_shape = name.len() >= 2
        && name.len() <= 40
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && name.ends_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
    (!valid_shape)
        .then_some("Use 2 to 40 lowercase letters, digits and underscores, starting with a letter.")
}

fn invalid(field: &'static str, message: &str) -> Refused {
    Refused::Invalid(vec![FieldError {
        field,
        message: message.to_owned(),
    }])
}

async fn allowed(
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

async fn environment_exists(
    tx: &ScopedTx,
    workspace_id: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<bool> {
    // Locked: two requests for the same name or past the limit happen in turn.
    Ok(tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT id FROM environments
              WHERE id = $1 AND workspace_id = $2 AND deleted_at IS NULL FOR UPDATE",
            [environment_id.into(), workspace_id.into()],
        ))
        .await?
        .is_some())
}

async fn rows(tx: &ScopedTx, environment_id: Uuid) -> loco_rs::Result<Vec<Datastore>> {
    let found = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT id, name, engine::text AS engine, status::text AS status, failure_reason,
                    created_at, available_at
               FROM datastores
              WHERE environment_id = $1 AND deleted_at IS NULL
              ORDER BY created_at",
            [environment_id.into()],
        ))
        .await?;
    found
        .iter()
        .map(|row| {
            Ok(Datastore {
                id: row.try_get("", "id")?,
                name: row.try_get("", "name")?,
                engine: row.try_get("", "engine")?,
                status: row.try_get("", "status")?,
                failure_reason: row.try_get("", "failure_reason")?,
                created_at: row.try_get("", "created_at")?,
                available_at: row.try_get("", "available_at")?,
            })
        })
        .collect()
}

/// An environment's datastores, oldest first.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn list(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
) -> loco_rs::Result<Result<Vec<Datastore>, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentView).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    let found = rows(&tx, environment_id).await?;
    tx.commit().await?;
    Ok(Ok(found))
}

/// Every datastore in the workspace, with the project it belongs to, newest first.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn list_workspace(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<Vec<(String, String, Datastore)>, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentView).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    let found = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT d.id, d.name, d.engine::text AS engine, d.status::text AS status,
                    d.failure_reason, d.created_at, d.available_at,
                    p.slug AS project_slug, p.name AS project_name
               FROM datastores d
               JOIN environments e ON e.id = d.environment_id AND e.deleted_at IS NULL
               JOIN projects p ON p.id = e.project_id AND p.deleted_at IS NULL
              WHERE d.workspace_id = $1 AND d.deleted_at IS NULL
              ORDER BY d.created_at DESC",
            [workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    let rows = found
        .iter()
        .map(|row| {
            Ok((
                row.try_get("", "project_slug")?,
                row.try_get("", "project_name")?,
                Datastore {
                    id: row.try_get("", "id")?,
                    name: row.try_get("", "name")?,
                    engine: row.try_get("", "engine")?,
                    status: row.try_get("", "status")?,
                    failure_reason: row.try_get("", "failure_reason")?,
                    created_at: row.try_get("", "created_at")?,
                    available_at: row.try_get("", "available_at")?,
                },
            ))
        })
        .collect::<loco_rs::Result<Vec<_>>>()?;
    Ok(Ok(rows))
}

/// Asks for a new datastore. `steward` does the rest, usually within seconds.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn create(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    name: &str,
    engine: &str,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<Uuid, Refused>> {
    let name = name.trim();
    if let Some(complaint) = complaint_about(name) {
        return Ok(Err(invalid("name", complaint)));
    }
    if !matches!(engine, "postgres" | "valkey") {
        return Ok(Err(invalid("engine", "Choose PostgreSQL or Valkey.")));
    }
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentCreate).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !environment_exists(&tx, workspace_id, environment_id).await? {
        return Ok(Err(Refused::NotFound));
    }
    let existing = rows(&tx, environment_id).await?;
    if existing.iter().any(|datastore| datastore.name == name) {
        return Ok(Err(invalid(
            "name",
            "This project already has a database by that name.",
        )));
    }
    if existing.len() >= MAX_PER_ENVIRONMENT {
        return Ok(Err(invalid(
            "name",
            "A project can have at most five databases and caches.",
        )));
    }
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!(
                "INSERT INTO datastores (workspace_id, environment_id, engine, name)
                 VALUES ($1, $2, '{engine}'::datastore_engine, $3)
                 RETURNING id"
            ),
            [workspace_id.into(), environment_id.into(), name.into()],
        ))
        .await?;
    let Some(row) = row else {
        return Ok(Err(Refused::NotFound));
    };
    let id: Uuid = row.try_get("", "id")?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::DatastoreCreated,
            subject_type: "Datastore",
            subject_id: Some(id),
            before: None,
            after: Some(json!({
                "environmentId": environment_id,
                "name": name,
                "engine": engine,
                "variable": variable_name(name, engine),
            })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(id))
}

/// Removes a datastore and everything in it. `steward` drops the database and role;
/// the row stays, marked deleted, as the record of whose backups those were.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn remove(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    datastore_id: Uuid,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<(), Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentDelete).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !environment_exists(&tx, workspace_id, environment_id).await? {
        return Ok(Err(Refused::NotFound));
    }
    let existing = rows(&tx, environment_id).await?;
    let Some(datastore) = existing
        .iter()
        .find(|datastore| datastore.id == datastore_id)
    else {
        return Ok(Err(Refused::NotFound));
    };
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "UPDATE datastores SET status = 'deleting', deleted_at = now(), updated_at = now()
              WHERE id = $1 AND workspace_id = $2",
            [datastore_id.into(), workspace_id.into()],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::DatastoreRemoved,
            subject_type: "Datastore",
            subject_id: Some(datastore_id),
            before: Some(json!({ "name": datastore.name, "engine": datastore.engine })),
            after: None,
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(()))
}

/// What a database can be restored to, and what has been restored from it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recovery {
    /// The earliest moment it can be restored to: the end of its oldest completed
    /// backup. `None` until the first backup has completed, and until then nothing
    /// can be restored.
    pub earliest: Option<DateTimeWithTimeZone>,
    pub backups: Vec<BackupRow>,
    pub restores: Vec<RestoreRow>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupRow {
    pub completed_at: DateTimeWithTimeZone,
    pub size_bytes: i64,
    pub expires_at: DateTimeWithTimeZone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreRow {
    pub recovery_target: DateTimeWithTimeZone,
    pub target_name: String,
    pub started_at: DateTimeWithTimeZone,
    pub completed_at: Option<DateTimeWithTimeZone>,
    pub failure_reason: Option<String>,
}

/// A database's backups and the restores made from it, newest first.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn recovery(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    datastore_id: Uuid,
) -> loco_rs::Result<Result<Recovery, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentView).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    // Only completed and unexpired backups: an incomplete one is not a restore point.
    // And only those taken after the database existed. A backup is of the whole shared
    // cluster and is recorded against every database on it, so one taken before this
    // database was created would offer a moment it cannot be restored to.
    let backups = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT b.completed_at, b.size_bytes, b.expires_at FROM datastore_backups b
               JOIN datastores d ON d.id = b.datastore_id
              WHERE b.datastore_id = $1 AND b.completed_at IS NOT NULL
                AND b.failure_reason IS NULL AND b.expires_at > now()
                AND d.available_at IS NOT NULL AND b.started_at >= d.available_at
              ORDER BY b.completed_at DESC",
            [datastore_id.into()],
        ))
        .await?
        .iter()
        .map(|row| {
            Ok(BackupRow {
                completed_at: row.try_get("", "completed_at")?,
                size_bytes: row.try_get("", "size_bytes")?,
                expires_at: row.try_get("", "expires_at")?,
            })
        })
        .collect::<loco_rs::Result<Vec<_>>>()?;
    let restores = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT r.recovery_target, target.name AS target_name, r.started_at,
                    r.completed_at, r.failure_reason
               FROM datastore_restores r
               JOIN datastores target ON target.id = r.target_datastore_id
              WHERE r.source_datastore_id = $1
              ORDER BY r.started_at DESC
              LIMIT 10",
            [datastore_id.into()],
        ))
        .await?
        .iter()
        .map(|row| {
            Ok(RestoreRow {
                recovery_target: row.try_get("", "recovery_target")?,
                target_name: row.try_get("", "target_name")?,
                started_at: row.try_get("", "started_at")?,
                completed_at: row.try_get("", "completed_at")?,
                failure_reason: row.try_get("", "failure_reason")?,
            })
        })
        .collect::<loco_rs::Result<Vec<_>>>()?;
    tx.commit().await?;
    Ok(Ok(Recovery {
        earliest: backups.last().map(|backup| backup.completed_at),
        backups,
        restores,
    }))
}

/// The name a restored copy gets: the source's, with the moment it was restored to.
/// Kept within the 40-character rule names follow.
#[must_use]
pub fn restored_name(source: &str, at: chrono::DateTime<chrono::Utc>) -> String {
    let stem: String = source.chars().take(22).collect();
    let stem = stem.trim_end_matches('_');
    format!("{stem}_at_{}", at.format("%m%d_%H%M"))
}

/// Restores a database to a moment in the past, into a new database beside it.
///
/// The original is left exactly as it is: a restore to a misjudged moment is only
/// recoverable while the original still exists, so the customer gets both and
/// decides which to keep. `steward` creates the new database, recovers the cluster
/// at that moment and copies this one database across.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn restore(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    environment_id: Uuid,
    source_id: Uuid,
    at: chrono::DateTime<chrono::Utc>,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<String, Refused>> {
    let tx = match allowed(db, workspace_id, actor, Capability::EnvironmentCreate).await? {
        Ok(tx) => tx,
        Err(refused) => return Ok(Err(refused)),
    };
    if !environment_exists(&tx, workspace_id, environment_id).await? {
        return Ok(Err(Refused::NotFound));
    }
    let existing = rows(&tx, environment_id).await?;
    let Some(source) = existing.iter().find(|datastore| datastore.id == source_id) else {
        return Ok(Err(Refused::NotFound));
    };
    if source.engine != "postgres" || source.status != "available" {
        return Ok(Err(invalid(
            "at",
            "Only a ready PostgreSQL database can be restored.",
        )));
    }
    if at > chrono::Utc::now() {
        return Ok(Err(invalid("at", "Choose a moment in the past.")));
    }
    // The newest completed backup at or before the moment: recovery starts from it
    // and replays the archived WAL forward to the moment.
    let base = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT b.id FROM datastore_backups b
               JOIN datastores d ON d.id = b.datastore_id
              WHERE b.datastore_id = $1 AND b.completed_at IS NOT NULL
                AND b.failure_reason IS NULL AND b.expires_at > now() AND b.completed_at <= $2
                AND d.available_at IS NOT NULL AND b.started_at >= d.available_at
              ORDER BY b.completed_at DESC LIMIT 1",
            [source_id.into(), at.into()],
        ))
        .await?;
    let Some(base) = base else {
        return Ok(Err(invalid(
            "at",
            "There is no backup from before that moment. Choose a later one.",
        )));
    };
    let backup_id: Uuid = base.try_get("", "id")?;
    if existing.len() >= MAX_PER_ENVIRONMENT {
        return Ok(Err(invalid(
            "at",
            "This project already has five databases. Remove one to make room for the restored copy.",
        )));
    }
    let mut name = restored_name(&source.name, at);
    if existing.iter().any(|datastore| datastore.name == name) {
        name = format!("{name}_2");
    }
    let target = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO datastores (workspace_id, environment_id, engine, name)
             VALUES ($1, $2, 'postgres', $3) RETURNING id",
            [
                workspace_id.into(),
                environment_id.into(),
                name.clone().into(),
            ],
        ))
        .await?;
    let Some(target) = target else {
        return Ok(Err(Refused::NotFound));
    };
    let target_id: Uuid = target.try_get("", "id")?;
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO datastore_restores
                 (workspace_id, source_datastore_id, target_datastore_id, backup_id,
                  recovery_target, requested_by_user_id)
             VALUES ($1, $2, $3, $4, $5, $6)",
            [
                workspace_id.into(),
                source_id.into(),
                target_id.into(),
                backup_id.into(),
                at.into(),
                actor.into(),
            ],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::DatastoreRestored,
            subject_type: "Datastore",
            subject_id: Some(source_id),
            before: None,
            after: Some(json!({
                "from": source.name,
                "into": name,
                "recoveryTarget": at.to_rfc3339(),
            })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_follow_the_rule_the_database_enforces() {
        for good in ["main", "db", "sessions_2", "a1"] {
            assert_eq!(complaint_about(good), None, "{good}");
        }
        for bad in ["", "m", "Main", "1db", "main_", "main-db", &"a".repeat(41)] {
            assert!(complaint_about(bad).is_some(), "{bad}");
        }
    }

    #[test]
    fn a_restored_copy_is_named_for_its_moment_and_stays_valid() {
        use chrono::TimeZone as _;
        let at = chrono::Utc
            .with_ymd_and_hms(2026, 11, 24, 14, 5, 0)
            .single()
            .unwrap_or_else(|| unreachable!());
        assert_eq!(restored_name("main", at), "main_at_1124_1405");
        let long = restored_name(&"a".repeat(40), at);
        assert!(
            long.len() <= 40 && complaint_about(&long).is_none(),
            "{long}"
        );
    }

    #[test]
    fn the_variable_is_the_one_steward_writes() {
        assert_eq!(variable_name("main", "postgres"), "MAIN_DATABASE_URL");
        assert_eq!(variable_name("sessions", "valkey"), "SESSIONS_REDIS_URL");
    }
}
