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
    fn the_variable_is_the_one_steward_writes() {
        assert_eq!(variable_name("main", "postgres"), "MAIN_DATABASE_URL");
        assert_eq!(variable_name("sessions", "valkey"), "SESSIONS_REDIS_URL");
    }
}
