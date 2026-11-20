//! Transactions carrying a row-level security scope.

use sea_orm::{
    ConnectionTrait, DatabaseConnection, DatabaseTransaction, DbBackend, DbErr, Statement,
    TransactionTrait, prelude::Uuid,
};

/// Who a transaction acts as. Both fields are optional because some flows legitimately
/// run with only part of a scope: signing up has a user before it has a workspace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Scope {
    pub workspace_id: Option<Uuid>,
    pub user_id: Option<Uuid>,
}

impl Scope {
    /// No identity at all. Tenant tables read as empty and refuse writes.
    #[must_use]
    pub const fn none() -> Self {
        Self {
            workspace_id: None,
            user_id: None,
        }
    }

    /// An authenticated user who has not chosen a workspace. Sees the workspaces and
    /// member rows they belong to, and nothing else.
    #[must_use]
    pub const fn user(user_id: Uuid) -> Self {
        Self {
            workspace_id: None,
            user_id: Some(user_id),
        }
    }

    /// A user acting inside one workspace.
    #[must_use]
    pub const fn workspace(workspace_id: Uuid, user_id: Uuid) -> Self {
        Self {
            workspace_id: Some(workspace_id),
            user_id: Some(user_id),
        }
    }
}

/// A transaction whose tenant scope has been set.
///
/// Dropping it without [`ScopedTx::commit`] rolls back, and the scope goes with it.
pub struct ScopedTx {
    tx: DatabaseTransaction,
}

/// Opens a transaction and sets its scope before any query can run in it.
///
/// # Errors
///
/// Returns the database error if the transaction cannot begin or the scope cannot be
/// set.
pub async fn begin(db: &DatabaseConnection, scope: Scope) -> Result<ScopedTx, DbErr> {
    let tx = ScopedTx {
        tx: db.begin().await?,
    };
    tx.rescope(scope).await?;
    Ok(tx)
}

impl ScopedTx {
    /// The connection to run queries on.
    #[must_use]
    pub fn conn(&self) -> &DatabaseTransaction {
        &self.tx
    }

    /// Replaces the scope for the rest of this transaction.
    ///
    /// Signing up needs this: the user does not exist until it is inserted, the
    /// workspace cannot be inserted until a user scope exists, and the membership
    /// cannot be inserted until a workspace scope exists. Three scopes, one
    /// transaction, so a failure part-way leaves no half-built account.
    ///
    /// The settings are made with `is_local = true`. Session-level settings would
    /// outlive the transaction on a pooled connection and hand one request's scope to
    /// the next request that reuses the connection.
    ///
    /// # Errors
    ///
    /// Returns the database error if the settings cannot be applied.
    pub async fn rescope(&self, scope: Scope) -> Result<(), DbErr> {
        self.tx
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "SELECT set_config('ryokai.workspace_id', $1, true),
                        set_config('ryokai.user_id', $2, true)",
                [
                    as_setting(scope.workspace_id).into(),
                    as_setting(scope.user_id).into(),
                ],
            ))
            .await?;
        Ok(())
    }

    /// # Errors
    ///
    /// Returns the database error if the commit fails.
    pub async fn commit(self) -> Result<(), DbErr> {
        self.tx.commit().await
    }

    /// # Errors
    ///
    /// Returns the database error if the rollback fails.
    pub async fn rollback(self) -> Result<(), DbErr> {
        self.tx.rollback().await
    }
}

/// `current_workspace_id()` and `current_user_id()` treat an empty string as NULL.
fn as_setting(id: Option<Uuid>) -> String {
    id.map(|id| id.to_string()).unwrap_or_default()
}
