//! Transactions for the identity and credential tables.

use sea_orm::{DatabaseConnection, DatabaseTransaction, DbErr, TransactionTrait};

/// A transaction with no tenant scope.
///
/// For the few operations that come before any workspace: finding a user by email at
/// sign-in, rotating a refresh token, redeeming a verification or reset token. Those
/// tables are identity, not tenant data, and carry no policy.
///
/// Reading a tenant table through this returns nothing. That is the design, not a
/// limitation: use [`super::scope`] for tenant data.
pub struct IdentityTx {
    tx: DatabaseTransaction,
}

/// # Errors
///
/// Returns the database error if the transaction cannot begin.
pub async fn begin(db: &DatabaseConnection) -> Result<IdentityTx, DbErr> {
    Ok(IdentityTx {
        tx: db.begin().await?,
    })
}

impl IdentityTx {
    /// The connection to run queries on.
    #[must_use]
    pub fn conn(&self) -> &DatabaseTransaction {
        &self.tx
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
