//! The wallet, from the customer's side: its balance and statement, and starting a
//! top-up. Nothing here moves money.
//!
//! A top-up is written as `pending` before the provider is asked, because the
//! provider's delivery can arrive before that call returns. The delivery is recorded
//! as it arrived; the treasury matches it to the top-up and credits the wallet under
//! its row lock. The web tier's role cannot write the ledger or a balance at all.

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
    db::{Scope, scope},
    integrations::payments::{CHANNELS, Delivery, MAXIMUM_PESEWAS, MINIMUM_PESEWAS},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wallet {
    pub balance: Balance,
    pub entries: Vec<Entry>,
    pub top_ups: Vec<TopUp>,
}

/// What the balance means for the workspace's apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    /// Nothing to warn about, which includes a new workspace's empty balance.
    Fine,
    /// The treasury has warned that it is running out.
    Low,
    /// The treasury has stopped the apps: the balance ran out, or a spending limit was
    /// reached. If the balance is above zero it is either the second, or a top-up that
    /// the treasury has not acted on yet.
    Paused,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Balance {
    pub pesewas: i64,
    pub standing: Standing,
}

/// Wallet `w`'s balance and standing. The treasury decides both, so that this agrees
/// with what it told the customer. It does not clear its warning while nothing has been
/// spent this month, and a workspace that is not spending is not running out.
const BALANCE: &str = "w.balance_pesewas,
     (w.suspended_at IS NOT NULL
      OR EXISTS (SELECT 1 FROM environments e
                  WHERE e.workspace_id = w.workspace_id AND e.deleted_at IS NULL
                    AND e.status = 'suspended')) AS paused,
     (w.low_balance_notified_at IS NOT NULL
      AND EXISTS (SELECT 1 FROM ledger_entries spent
                   WHERE spent.wallet_id = w.id AND spent.kind = 'usage_debit'
                     AND spent.created_at >= date_trunc('month', now()))) AS low";

fn read_balance(row: &sea_orm::QueryResult) -> Result<Balance, sea_orm::DbErr> {
    let pesewas: i64 = row.try_get("", "balance_pesewas")?;
    let standing = if row.try_get("", "paused")? {
        Standing::Paused
    } else if pesewas > 0 && row.try_get("", "low")? {
        Standing::Low
    } else {
        Standing::Fine
    };
    Ok(Balance { pesewas, standing })
}

/// The workspace's balance, without its statement: every page asks for this. None if
/// there is no wallet, or the actor may not see it.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn balance(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Option<Balance>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(None);
    };
    if rbac::require(role, Capability::BillingView).is_err() {
        return Ok(None);
    }
    let row = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!("SELECT {BALANCE} FROM wallets w WHERE w.workspace_id = $1"),
            [workspace_id.into()],
        ))
        .await?;
    tx.commit().await?;
    Ok(row.as_ref().map(read_balance).transpose()?)
}

/// One line of the statement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub kind: String,
    pub amount_pesewas: i64,
    pub balance_after_pesewas: i64,
    pub period_start: Option<DateTimeWithTimeZone>,
    pub period_end: Option<DateTimeWithTimeZone>,
    pub created_at: DateTimeWithTimeZone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TopUp {
    pub reference: String,
    pub channel: String,
    pub status: String,
    pub amount_pesewas: i64,
    pub fee_pesewas: i64,
    pub account_hint: Option<String>,
    pub failure_reason: Option<String>,
    pub created_at: DateTimeWithTimeZone,
}

/// The workspace's wallet: balance, the last statement lines and recent top-ups.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn wallet(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
) -> loco_rs::Result<Result<Option<Wallet>, Refused>> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::BillingView) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let Some(wallet) = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!("SELECT w.id, {BALANCE} FROM wallets w WHERE w.workspace_id = $1"),
            [workspace_id.into()],
        ))
        .await?
    else {
        tx.commit().await?;
        return Ok(Ok(None));
    };
    let wallet_id: Uuid = wallet.try_get("", "id")?;
    let entries = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT kind::text AS kind, amount_pesewas, balance_after_pesewas,
                    period_start, period_end, created_at
               FROM ledger_entries WHERE wallet_id = $1
              ORDER BY created_at DESC LIMIT 50",
            [wallet_id.into()],
        ))
        .await?
        .iter()
        .map(|row| {
            Ok(Entry {
                kind: row.try_get("", "kind")?,
                amount_pesewas: row.try_get("", "amount_pesewas")?,
                balance_after_pesewas: row.try_get("", "balance_after_pesewas")?,
                period_start: row.try_get("", "period_start")?,
                period_end: row.try_get("", "period_end")?,
                created_at: row.try_get("", "created_at")?,
            })
        })
        .collect::<loco_rs::Result<Vec<_>>>()?;
    let top_ups = tx
        .conn()
        .query_all_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT provider_reference, channel::text AS channel, status::text AS status,
                    amount_pesewas, fee_pesewas, account_hint, failure_reason, created_at
               FROM top_ups WHERE wallet_id = $1
              ORDER BY created_at DESC LIMIT 10",
            [wallet_id.into()],
        ))
        .await?
        .iter()
        .map(|row| {
            Ok(TopUp {
                reference: row.try_get("", "provider_reference")?,
                channel: row.try_get("", "channel")?,
                status: row.try_get("", "status")?,
                amount_pesewas: row.try_get("", "amount_pesewas")?,
                fee_pesewas: row.try_get("", "fee_pesewas")?,
                account_hint: row.try_get("", "account_hint")?,
                failure_reason: row.try_get("", "failure_reason")?,
                created_at: row.try_get("", "created_at")?,
            })
        })
        .collect::<loco_rs::Result<Vec<_>>>()?;
    tx.commit().await?;
    Ok(Ok(Some(Wallet {
        balance: read_balance(&wallet)?,
        entries,
        top_ups,
    })))
}

/// A cedi amount as typed ("50", "12.5", "₵20") in pesewas, or why it is not one.
///
/// # Errors
///
/// A message for the amount field.
pub fn pesewas(input: &str) -> Result<i64, &'static str> {
    let cleaned: String = input
        .trim()
        .trim_start_matches('₵')
        .trim_start_matches("GHS")
        .trim()
        .replace(',', "");
    let (whole, part) = cleaned.split_once('.').unwrap_or((&cleaned, ""));
    if whole.is_empty() && part.is_empty() {
        return Err("Enter an amount in cedis.");
    }
    if !whole.chars().all(|c| c.is_ascii_digit())
        || !part.chars().all(|c| c.is_ascii_digit())
        || part.len() > 2
    {
        return Err("Enter an amount in cedis, such as 50 or 12.50.");
    }
    let whole: i64 = if whole.is_empty() {
        0
    } else {
        whole.parse().map_err(|_| "That amount is too large.")?
    };
    let part: i64 = format!("{part:0<2}").parse().unwrap_or(0);
    let amount = whole.saturating_mul(100).saturating_add(part);
    if amount < MINIMUM_PESEWAS {
        return Err("The smallest top-up is ₵5.");
    }
    if amount > MAXIMUM_PESEWAS {
        return Err("The largest single top-up is ₵10,000.");
    }
    Ok(amount)
}

/// Records a top-up as pending, before the provider is asked to take it. Returns
/// the reference the provider will report it by.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn begin_top_up(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    provider: &str,
    amount_pesewas: i64,
    channel: &str,
    request: Option<RequestContext>,
) -> loco_rs::Result<Result<String, Refused>> {
    if !CHANNELS.iter().any(|(value, _)| *value == channel) {
        return Ok(Err(Refused::Invalid(vec![FieldError {
            field: "channel",
            message: "Choose how to pay.".to_owned(),
        }])));
    }
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    let Some(role) = role_in(&tx, workspace_id, actor).await? else {
        return Ok(Err(Refused::NotFound));
    };
    if let Err(forbidden) = rbac::require(role, Capability::BillingManage) {
        return Ok(Err(Refused::Forbidden(forbidden.0)));
    }
    let Some(wallet) = tx
        .conn()
        .query_one_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "SELECT id FROM wallets WHERE workspace_id = $1",
            [workspace_id.into()],
        ))
        .await?
    else {
        return Ok(Err(Refused::NotFound));
    };
    let wallet_id: Uuid = wallet.try_get("", "id")?;
    let reference = format!("rk_{}", Uuid::new_v4().simple());
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            format!(
                "INSERT INTO top_ups (workspace_id, wallet_id, provider, provider_reference,
                                      channel, status, amount_pesewas, initiated_by_user_id)
                 VALUES ($1, $2, $3, $4, '{channel}'::payment_channel, 'pending', $5, $6)"
            ),
            [
                workspace_id.into(),
                wallet_id.into(),
                provider.into(),
                reference.clone().into(),
                amount_pesewas.into(),
                actor.into(),
            ],
        ))
        .await?;
    audit::record(
        &tx,
        AuditEntry {
            workspace_id,
            actor_user_id: Some(actor),
            action: AuditAction::TopUpStarted,
            subject_type: "Wallet",
            subject_id: Some(wallet_id),
            before: None,
            after: Some(json!({
                "reference": reference,
                "amountPesewas": amount_pesewas,
                "channel": channel,
                "provider": provider,
            })),
            request,
        },
    )
    .await?;
    tx.commit().await?;
    Ok(Ok(reference))
}

/// Takes back a pending top-up the provider refused to start, so it does not sit
/// there as a payment that might still arrive.
///
/// # Errors
///
/// Returns the database error if a query fails.
pub async fn abandon_unstarted(
    db: &DatabaseConnection,
    workspace_id: Uuid,
    actor: Uuid,
    reference: &str,
) -> loco_rs::Result<()> {
    let tx = scope::begin(db, Scope::workspace(workspace_id, actor)).await?;
    tx.conn()
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "DELETE FROM top_ups WHERE provider_reference = $1 AND status = 'pending'",
            [reference.into()],
        ))
        .await?;
    tx.commit().await?;
    Ok(())
}

/// Appends a verified delivery for the treasury. A delivery already recorded is the
/// success it looks like: providers retry, and the unique index is the guard.
///
/// # Errors
///
/// Returns the database error if the insert fails for any other reason.
pub async fn record_delivery(
    db: &DatabaseConnection,
    provider: &str,
    delivery: &Delivery,
) -> loco_rs::Result<bool> {
    // Not `ON CONFLICT DO NOTHING`: that clause needs SELECT on the table, and the web
    // tier is deliberately not allowed to read payment events (docs/PAYMENTS.md).
    let inserted = db
        .execute_raw(Statement::from_sql_and_values(
            DbBackend::Postgres,
            "INSERT INTO payment_events (provider, delivery_id, event_name, provider_reference,
                                         provider_status, amount_pesewas, fee_pesewas,
                                         channel, account_hint, payload)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10)",
            [
                provider.into(),
                delivery.delivery_id.clone().into(),
                delivery.event_name.clone().into(),
                delivery.reference.clone().into(),
                delivery.status.clone().into(),
                delivery.amount_pesewas.into(),
                delivery.fee_pesewas.into(),
                delivery.channel.clone().into(),
                delivery.account_hint.clone().into(),
                delivery.payload.clone().into(),
            ],
        ))
        .await;
    match inserted {
        Ok(_) => Ok(true),
        Err(error) if error.to_string().contains("duplicate key") => Ok(false),
        Err(error) => Err(error.into()),
    }
}

#[cfg(test)]
mod tests {
    use super::pesewas;

    #[test]
    fn cedis_as_typed_become_pesewas() {
        assert_eq!(pesewas("50"), Ok(5_000));
        assert_eq!(pesewas("12.5"), Ok(1_250));
        assert_eq!(pesewas("₵20.05"), Ok(2_005));
        assert_eq!(pesewas(" GHS 1,000 "), Ok(100_000));
        assert!(pesewas("4.99").is_err(), "below the minimum");
        assert!(pesewas("10000.01").is_err(), "above the maximum");
        assert!(pesewas("1.234").is_err());
        assert!(pesewas("abc").is_err());
        assert!(pesewas("").is_err());
    }
}
