//! Membership transitions shared by identity flows.
//!
//! The rest of membership management (invite, change role, remove) arrives with the
//! workspace and team plan.

use sea_orm::{ConnectionTrait, DbBackend, Statement, prelude::Uuid};

use crate::backend::db::{Scope, scope::ScopedTx};

/// Accepts every invitation still outstanding for a user. Returns how many.
///
/// An invited person has no password until they set one through a reset link, so
/// completing that reset is what proves they control the invited address. Their
/// invitations are accepted at that moment.
///
/// Reading the pending rows needs only the user's scope (`members_own`). Updating one
/// needs that workspace's scope (`members_in_scope`), so the scope is set per row. The
/// transaction is left scoped to the user alone.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn accept_pending(tx: &ScopedTx, user_id: Uuid) -> loco_rs::Result<u64> {
    tx.rescope(Scope::user(user_id)).await?;
    let pending: Vec<Uuid> = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT workspace_id FROM members
             WHERE user_id = $1 AND accepted_at IS NULL
             ORDER BY workspace_id",
            [user_id.into()],
        ))
        .await?
        .into_iter()
        .map(|row| row.try_get("", "workspace_id"))
        .collect::<Result<_, _>>()?;

    let mut accepted = 0;
    for workspace_id in pending {
        tx.rescope(Scope::workspace(workspace_id, user_id)).await?;
        accepted += tx
            .conn()
            .execute_raw(Statement::from_sql_and_values(
                DbBackend::Postgres,
                "UPDATE members SET accepted_at = now()
                 WHERE workspace_id = $1 AND user_id = $2 AND accepted_at IS NULL",
                [workspace_id.into(), user_id.into()],
            ))
            .await?
            .rows_affected();
    }
    tx.rescope(Scope::user(user_id)).await?;
    Ok(accepted)
}
