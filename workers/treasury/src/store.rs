//! Every statement that moves money.
//!
//! Each one locks the wallet row it touches and does its whole job in one
//! transaction, so a crash leaves either a complete settlement or none of it. The
//! balance is updated in the same transaction as the ledger entry that justifies it,
//! which is what makes "balance equals the sum of the ledger" a property rather than
//! a hope.

use anyhow::{Context, Result};
use chrono::{DateTime, Utc};
use tokio_postgres::{Client, NoTls, Row, Transaction};
use uuid::Uuid;

use crate::money::{self, Settlement};

#[derive(Debug)]
pub struct Store {
    client: Client,
}

/// A wallet as it stands now, and whether its workspace is stopped.
#[derive(Debug, Clone)]
pub struct Wallet {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub balance_pesewas: i64,
    pub low_balance_threshold_pesewas: i64,
    /// Whether the wallet says so, or any of its environments does.
    ///
    /// Either, because the two were once written separately: an interrupted
    /// suspension could stop the environments and leave the wallet unmarked, and
    /// resuming on the mark alone would then never start them again.
    pub suspended: bool,
    pub low_balance_notified_at: Option<DateTime<Utc>>,
}

/// What stopping a workspace changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Suspension {
    /// How many of its environments are now stopped.
    pub environments: u64,
    /// Whether this is what triggered its spending limit.
    pub limit_applied: bool,
}

/// What one pass did, for the metrics endpoint and the log line.
#[derive(Debug, Default, Clone, Copy)]
pub struct Worked {
    pub credited: u64,
    pub debited: u64,
    pub suspended: u64,
    pub resumed: u64,
    pub limits_applied: u64,
}

impl Store {
    pub async fn connect(database_url: &str) -> Result<Self> {
        let (client, connection) = tokio_postgres::connect(database_url, NoTls)
            .await
            .context("connecting to Postgres")?;

        tokio::spawn(async move {
            if let Err(error) = connection.await {
                tracing::error!(%error, "database connection closed");
            }
        });

        Ok(Self { client })
    }

    /// Every wallet whose workspace still exists.
    ///
    /// Only ids. A balance read here would be stale by the time the wallet's turn
    /// came, so [`Self::wallet`] reads each one after it has been settled.
    pub async fn wallet_ids(&self) -> Result<Vec<Uuid>> {
        let rows = self
            .client
            .query(
                "SELECT w.id
                 FROM wallets w
                 JOIN workspaces s ON s.id = w.workspace_id
                 WHERE s.deleted_at IS NULL",
                &[],
            )
            .await
            .context("listing wallets")?;

        Ok(rows.iter().map(|row| row.get("id")).collect())
    }

    /// One wallet, or nothing if its workspace has been deleted.
    pub async fn wallet(&self, wallet_id: Uuid) -> Result<Option<Wallet>> {
        let row = self
            .client
            .query_opt(
                // The sub-pesewa carry is deliberately not read here. It is only
                // ever correct under the row lock a settlement takes, and carrying a
                // stale copy around would be an invitation to use one.
                "SELECT w.id, w.workspace_id, w.balance_pesewas,
                        w.low_balance_threshold_pesewas, w.low_balance_notified_at,
                        w.suspended_at IS NOT NULL OR EXISTS (
                            SELECT 1 FROM environments e
                            WHERE e.workspace_id = w.workspace_id
                              AND e.deleted_at IS NULL
                              AND e.status = 'suspended'
                        ) AS suspended
                 FROM wallets w
                 JOIN workspaces s ON s.id = w.workspace_id
                 WHERE w.id = $1 AND s.deleted_at IS NULL",
                &[&wallet_id],
            )
            .await
            .context("reading a wallet")?;

        Ok(row.map(|row| Wallet {
            id: row.get("id"),
            workspace_id: row.get("workspace_id"),
            balance_pesewas: row.get("balance_pesewas"),
            low_balance_threshold_pesewas: row.get("low_balance_threshold_pesewas"),
            suspended: row.get("suspended"),
            low_balance_notified_at: row.get("low_balance_notified_at"),
        }))
    }

    /// Turns accrued usage into one debit.
    ///
    /// Settles every unsettled tick up to `through`, however old. A tick can be
    /// written after later minutes were settled (the meter catching up, or a replica
    /// the controller reported late), so what has been charged is recorded on each
    /// tick rather than inferred from how far a cursor has moved.
    ///
    /// The ticks are marked, the ledger entry written and the balance moved in one
    /// transaction, and the same statement marks the ticks and reads their amounts, so
    /// a tick the meter commits meanwhile is either in both or left for next time.
    ///
    /// At most once for each `through`. That keeps every debit's window distinct,
    /// which the unique index on it requires: ticks arriving late for a minute just
    /// settled wait for the next one.
    pub async fn settle_usage(
        &mut self,
        wallet_id: Uuid,
        through: DateTime<Utc>,
    ) -> Result<Option<i64>> {
        let tx = self
            .client
            .transaction()
            .await
            .context("opening a settlement transaction")?;

        // The lock. Everything that moves this balance takes it, so a settlement and
        // a credit arriving together are serialised rather than racing.
        let wallet = lock_wallet(&tx, wallet_id).await?;

        let workspace_id: Uuid = wallet.get("workspace_id");
        let balance: i64 = wallet.get("balance_pesewas");
        let carry: i64 = wallet.get("unsettled_micropesewas");
        let settled_through: Option<DateTime<Utc>> = wallet.get("usage_settled_through");

        if settled_through.is_some_and(|at| at >= through) {
            return Ok(None);
        }

        let accrued = tx
            .query_one(
                "WITH settled AS (
                     UPDATE usage_ticks
                     SET settled_at = now()
                     WHERE workspace_id = $1
                       AND settled_at IS NULL
                       AND minute_start <= $2
                     RETURNING amount_micropesewas, minute_start
                 )
                 SELECT coalesce(sum(amount_micropesewas), 0)::bigint AS total,
                        min(minute_start) AS first_minute
                 FROM settled",
                &[&workspace_id, &through],
            )
            .await
            .context("settling accrued usage")?;

        let total: i64 = accrued.get("total");

        // Nothing accrued: leave the cursor alone so the window stays meaningful
        // rather than marching forward over empty time. Dropping the transaction
        // undoes nothing, because nothing was marked.
        let Some(first_minute) = accrued.get::<_, Option<DateTime<Utc>>>("first_minute") else {
            return Ok(None);
        };

        let Settlement { pesewas, carry } = money::settle(total, carry);

        // From where the last window ended, or further back to take in a late tick.
        let period_start = settled_through.map_or(first_minute, |at| {
            first_minute.min(at + chrono::Duration::minutes(1))
        });

        if pesewas > 0 {
            let after = balance - pesewas;

            tx.execute(
                "INSERT INTO ledger_entries (
                     workspace_id, wallet_id, kind, amount_pesewas, balance_after_pesewas,
                     period_start, period_end
                 )
                 VALUES ($1, $2, 'usage_debit', $3, $4, $5, $6)",
                &[
                    &workspace_id,
                    &wallet_id,
                    &(-pesewas),
                    &after,
                    &period_start,
                    &through,
                ],
            )
            .await
            .context("recording a usage debit")?;
        }

        tx.execute(
            "UPDATE wallets
             SET balance_pesewas = balance_pesewas - $2,
                 unsettled_micropesewas = $3,
                 usage_settled_through = $4,
                 updated_at = now()
             WHERE id = $1",
            &[&wallet_id, &pesewas, &carry, &through],
        )
        .await
        .context("applying a settlement to the balance")?;

        tx.commit().await.context("committing a settlement")?;

        Ok((pesewas > 0).then_some(pesewas))
    }

    /// A payment delivery the treasury has not acted on yet.
    pub async fn next_payment_event(&self) -> Result<Option<PaymentEvent>> {
        let rows = self
            .client
            .query(
                "SELECT id, provider, provider_reference, provider_status,
                        amount_pesewas, fee_pesewas, account_hint
                 FROM payment_events
                 WHERE processed_at IS NULL
                 ORDER BY received_at
                 FOR UPDATE SKIP LOCKED
                 LIMIT 1",
                &[],
            )
            .await
            .context("claiming a payment event")?;

        Ok(rows.first().map(|row| PaymentEvent {
            id: row.get("id"),
            provider: row.get("provider"),
            provider_reference: row.get("provider_reference"),
            provider_status: row.get("provider_status"),
            amount_pesewas: row.get("amount_pesewas"),
            fee_pesewas: row.get("fee_pesewas"),
            account_hint: row.get("account_hint"),
        }))
    }

    /// Settles one delivery: marks the payment, and credits the wallet if it worked.
    ///
    /// The whole thing is one transaction, and the unique index on `top_up_id` means
    /// that even two treasuries racing on the same delivery can only credit once.
    pub async fn apply_payment_event(&mut self, event: &PaymentEvent) -> Result<&'static str> {
        let tx = self
            .client
            .transaction()
            .await
            .context("opening a payment transaction")?;

        let found = tx
            .query_opt(
                "SELECT id, workspace_id, wallet_id, amount_pesewas, status::text AS status
                 FROM top_ups
                 WHERE provider = $1 AND provider_reference = $2",
                &[&event.provider, &event.provider_reference],
            )
            .await
            .context("finding the payment this delivery is about")?;

        let Some(top_up) = found else {
            // A confirmation for something we never started. Recorded rather than
            // dropped: it is either a provider sending another merchant's traffic, or
            // our own insert having failed after the redirect — and those need
            // different answers.
            Self::finish_event(&tx, event.id, "no_such_top_up").await?;
            tx.commit().await?;
            return Ok("no_such_top_up");
        };

        let top_up_id: Uuid = top_up.get("id");
        let workspace_id: Uuid = top_up.get("workspace_id");
        let wallet_id: Uuid = top_up.get("wallet_id");
        let expected: i64 = top_up.get("amount_pesewas");
        let status: String = top_up.get("status");

        if status == "succeeded" {
            Self::finish_event(&tx, event.id, "already_settled").await?;
            tx.commit().await?;
            return Ok("already_settled");
        }

        if !matches!(
            event.provider_status.as_str(),
            "success" | "succeeded" | "paid"
        ) {
            tx.execute(
                "UPDATE top_ups
                 SET status = 'failed', failure_reason = $2, updated_at = now()
                 WHERE id = $1",
                &[&top_up_id, &event.provider_status],
            )
            .await
            .context("recording a failed payment")?;

            Self::finish_event(&tx, event.id, "failed").await?;
            tx.commit().await?;
            return Ok("failed");
        }

        // The provider's amount is what we credit, and it has to be the amount we
        // asked for. A mismatch is not something to reconcile silently in the
        // customer's favour or ours.
        if event.amount_pesewas != expected {
            tx.execute(
                "UPDATE top_ups
                 SET status = 'failed',
                     failure_reason = $2,
                     updated_at = now()
                 WHERE id = $1",
                &[
                    &top_up_id,
                    &format!(
                        "provider confirmed {} pesewas for a {} pesewa top-up",
                        event.amount_pesewas, expected
                    ),
                ],
            )
            .await
            .context("recording an amount mismatch")?;

            Self::finish_event(&tx, event.id, "amount_mismatch").await?;
            tx.commit().await?;
            return Ok("amount_mismatch");
        }

        let wallet = tx
            .query_one(
                "SELECT balance_pesewas FROM wallets WHERE id = $1 FOR UPDATE",
                &[&wallet_id],
            )
            .await
            .context("locking the wallet to credit it")?;

        let after: i64 = wallet.get::<_, i64>("balance_pesewas") + expected;

        tx.execute(
            "INSERT INTO ledger_entries (
                 workspace_id, wallet_id, kind, amount_pesewas, balance_after_pesewas, top_up_id
             )
             VALUES ($1, $2, 'topup', $3, $4, $5)",
            &[&workspace_id, &wallet_id, &expected, &after, &top_up_id],
        )
        .await
        .context("recording a credit")?;

        tx.execute(
            "UPDATE wallets
             SET balance_pesewas = $2, updated_at = now()
             WHERE id = $1",
            &[&wallet_id, &after],
        )
        .await
        .context("applying a credit to the balance")?;

        tx.execute(
            "UPDATE top_ups
             SET status = 'succeeded',
                 settled_at = now(),
                 fee_pesewas = $2,
                 account_hint = coalesce($3, account_hint),
                 updated_at = now()
             WHERE id = $1",
            &[&top_up_id, &event.fee_pesewas, &event.account_hint],
        )
        .await
        .context("marking a payment settled")?;

        Self::finish_event(&tx, event.id, "credited").await?;
        tx.commit().await.context("committing a credit")?;

        Ok("credited")
    }

    async fn finish_event(
        tx: &tokio_postgres::Transaction<'_>,
        event_id: Uuid,
        outcome: &str,
    ) -> Result<()> {
        tx.execute(
            "UPDATE payment_events SET processed_at = now(), outcome = $2 WHERE id = $1",
            &[&event_id, &outcome],
        )
        .await
        .context("closing a payment event")?;
        Ok(())
    }

    /// What this workspace has spent in the current calendar month.
    pub async fn spent_this_month(&self, workspace_id: Uuid) -> Result<i64> {
        let row = self
            .client
            .query_one(
                "SELECT coalesce(-sum(amount_pesewas), 0)::bigint AS spent
                 FROM ledger_entries
                 WHERE workspace_id = $1
                   AND kind = 'usage_debit'
                   AND created_at >= date_trunc('month', now())",
                &[&workspace_id],
            )
            .await
            .context("reading this month's spend")?;

        Ok(row.get("spent"))
    }

    /// The limit a workspace set, if it set one.
    pub async fn budget_rule(&self, workspace_id: Uuid) -> Result<Option<BudgetRule>> {
        let row = self
            .client
            .query_opt(
                "SELECT id, limit_pesewas, action::text AS action
                 FROM budget_rules WHERE workspace_id = $1",
                &[&workspace_id],
            )
            .await
            .context("reading a spending limit")?;

        Ok(row.map(|row| BudgetRule {
            id: row.get("id"),
            limit_pesewas: row.get("limit_pesewas"),
            action: row.get("action"),
        }))
    }

    /// Stops compute for a workspace, keeping everything it owns.
    ///
    /// Scoped to the status column by grant, so this cannot become a deletion however
    /// wrong the logic above it is. Environments already archived are left alone.
    ///
    /// The environments, the wallet's mark, the audit entry, the customer's message
    /// and the triggered limit are one transaction. Resuming depends on this having
    /// been recorded, so stopping an application without recording it could leave it
    /// stopped after the customer has paid.
    ///
    /// Returns nothing when there was nothing to stop or record: every pass over a
    /// workspace already stopped, and one just created with nothing deployed. `rule`
    /// is the spending limit being enforced, if it is one.
    pub async fn suspend(
        &mut self,
        wallet: &Wallet,
        exhausted: bool,
        rule: Option<&BudgetRule>,
    ) -> Result<Option<Suspension>> {
        let tx = self
            .client
            .transaction()
            .await
            .context("opening a suspension transaction")?;
        lock_wallet(&tx, wallet.id).await?;

        let stopped = tx
            .execute(
                "UPDATE environments
                 SET status = 'suspended', updated_at = now()
                 WHERE workspace_id = $1
                   AND deleted_at IS NULL
                   AND status NOT IN ('suspended', 'archived')",
                &[&wallet.workspace_id],
            )
            .await
            .context("suspending a workspace")?;

        // Asked of the environments rather than of `stopped`, so a wallet left unmarked
        // by an interrupted suspension is marked on the next pass.
        let marked = tx
            .execute(
                "UPDATE wallets w
                 SET suspended_at = now(), updated_at = now()
                 WHERE w.id = $1
                   AND w.suspended_at IS NULL
                   AND EXISTS (
                       SELECT 1 FROM environments e
                       WHERE e.workspace_id = w.workspace_id
                         AND e.deleted_at IS NULL
                         AND e.status = 'suspended'
                   )",
                &[&wallet.id],
            )
            .await
            .context("recording a wallet's suspension")?;

        if stopped == 0 && marked == 0 {
            return Ok(None);
        }

        let environments: i64 = tx
            .query_one(
                "SELECT count(*)::bigint AS stopped FROM environments
                 WHERE workspace_id = $1 AND deleted_at IS NULL AND status = 'suspended'",
                &[&wallet.workspace_id],
            )
            .await
            .context("counting suspended environments")?
            .get("stopped");

        let reason = if exhausted {
            "zero_balance"
        } else {
            "spending_limit"
        };
        record(
            &tx,
            wallet.workspace_id,
            "workspace.suspended",
            serde_json::json!({ "reason": reason, "environments": environments }),
        )
        .await?;

        queue_notification(
            &tx,
            wallet.workspace_id,
            if exhausted {
                "wallet.exhausted"
            } else {
                "budget.limit_reached"
            },
            &serde_json::json!({
                "balancePesewas": wallet.balance_pesewas,
                "environmentsStopped": environments,
                // Said in the message itself, because this is the moment a customer is
                // most afraid they have lost something.
                "dataRetained": true,
            }),
        )
        .await?;

        let limit_applied = match rule {
            Some(rule) => {
                tx.execute(
                    "UPDATE budget_rules SET triggered_at = now(), updated_at = now()
                     WHERE id = $1 AND triggered_at IS NULL",
                    &[&rule.id],
                )
                .await
                .context("recording a limit being reached")?
                    > 0
            }
            None => false,
        };

        tx.commit().await.context("committing a suspension")?;

        Ok(Some(Suspension {
            environments: u64::try_from(environments).unwrap_or(0),
            limit_applied,
        }))
    }

    /// Starts a suspended workspace again, once it has money.
    ///
    /// Back to `created` rather than `running`: what is actually running is the
    /// controller's to observe, and claiming otherwise here would put a lie in the
    /// column the dashboard reads.
    ///
    /// One transaction, for the same reason suspending is.
    pub async fn resume(&mut self, wallet: &Wallet) -> Result<u64> {
        let tx = self
            .client
            .transaction()
            .await
            .context("opening a resumption transaction")?;
        lock_wallet(&tx, wallet.id).await?;

        let started = tx
            .execute(
                "UPDATE environments
                 SET status = 'created', updated_at = now()
                 WHERE workspace_id = $1 AND deleted_at IS NULL AND status = 'suspended'",
                &[&wallet.workspace_id],
            )
            .await
            .context("resuming a workspace")?;

        // Started again means funded again, so the next drain warns afresh.
        tx.execute(
            "UPDATE wallets
             SET suspended_at = NULL,
                 low_balance_notified_at =
                     CASE WHEN $2 THEN NULL ELSE low_balance_notified_at END,
                 updated_at = now()
             WHERE id = $1",
            &[&wallet.id, &(started > 0)],
        )
        .await
        .context("clearing a wallet's suspension")?;

        if started > 0 {
            record(
                &tx,
                wallet.workspace_id,
                "workspace.resumed",
                serde_json::json!({ "environments": started }),
            )
            .await?;
        }

        tx.commit().await.context("committing a resumption")?;
        Ok(started)
    }

    /// What a workspace is spending a day, from the last week it actually spent in.
    ///
    /// Averaged over the days that have debits rather than over the calendar, so a
    /// workspace that deployed yesterday is not reported as burning a seventh of what
    /// it is really burning.
    pub async fn daily_burn(&self, workspace_id: Uuid) -> Result<i64> {
        let row = self
            .client
            .query_one(
                "SELECT coalesce(
                          -sum(amount_pesewas) / greatest(count(DISTINCT date_trunc('day', created_at)), 1),
                          0
                        )::bigint AS burn
                 FROM ledger_entries
                 WHERE workspace_id = $1
                   AND kind = 'usage_debit'
                   AND created_at >= now() - interval '7 days'",
                &[&workspace_id],
            )
            .await
            .context("reading a workspace's daily burn")?;

        Ok(row.get("burn"))
    }

    /// Warns that the balance is running out, and records that it did.
    pub async fn warn_low_balance(
        &mut self,
        wallet: &Wallet,
        payload: &serde_json::Value,
    ) -> Result<()> {
        let tx = self
            .client
            .transaction()
            .await
            .context("opening a low-balance transaction")?;

        queue_notification(&tx, wallet.workspace_id, "wallet.low_balance", payload).await?;
        tx.execute(
            "UPDATE wallets SET low_balance_notified_at = now(), updated_at = now()
             WHERE id = $1",
            &[&wallet.id],
        )
        .await
        .context("recording a low-balance notice")?;

        tx.commit().await.context("committing a low-balance notice")
    }

    /// Clears the throttle once a wallet is comfortably funded again.
    pub async fn clear_low_balance_notice(&self, wallet_id: Uuid) -> Result<()> {
        self.client
            .execute(
                "UPDATE wallets SET low_balance_notified_at = NULL, updated_at = now()
                 WHERE id = $1 AND low_balance_notified_at IS NOT NULL",
                &[&wallet_id],
            )
            .await
            .context("clearing a low-balance notice")?;
        Ok(())
    }

    /// Recomputes every balance from its ledger and reports what disagrees.
    ///
    /// The one check that matters more than the code above it. A wallet whose balance
    /// has silently diverged from its history cannot be explained to a customer, so
    /// this does not correct the difference — it reports it, loudly, for a person.
    pub async fn reconcile(&self) -> Result<Vec<Drift>> {
        let rows = self
            .client
            .query(
                "SELECT w.id, w.workspace_id, w.balance_pesewas,
                        coalesce(sum(l.amount_pesewas), 0)::bigint AS ledger_total
                 FROM wallets w
                 LEFT JOIN ledger_entries l ON l.wallet_id = w.id
                 GROUP BY w.id, w.workspace_id, w.balance_pesewas
                 HAVING w.balance_pesewas <> coalesce(sum(l.amount_pesewas), 0)",
                &[],
            )
            .await
            .context("reconciling balances against the ledger")?;

        let drift = rows
            .iter()
            .map(|row| Drift {
                wallet_id: row.get("id"),
                workspace_id: row.get("workspace_id"),
                balance_pesewas: row.get("balance_pesewas"),
                ledger_total_pesewas: row.get("ledger_total"),
            })
            .collect();

        self.client
            .execute(
                "UPDATE wallets SET balance_reconciled_at = now() WHERE true",
                &[],
            )
            .await
            .context("recording a reconciliation")?;

        Ok(drift)
    }
}

/// Takes the row lock everything that changes a wallet holds while it does.
async fn lock_wallet(tx: &Transaction<'_>, wallet_id: Uuid) -> Result<Row> {
    tx.query_one(
        "SELECT workspace_id, balance_pesewas, unsettled_micropesewas, usage_settled_through
         FROM wallets WHERE id = $1 FOR UPDATE",
        &[&wallet_id],
    )
    .await
    .context("locking the wallet")
}

async fn record(
    tx: &Transaction<'_>,
    workspace_id: Uuid,
    action: &str,
    after: serde_json::Value,
) -> Result<()> {
    tx.execute(
        "INSERT INTO audit_log_entries (workspace_id, action, subject_type, after)
         VALUES ($1, $2, 'workspace', $3)",
        &[&workspace_id, &action, &after],
    )
    .await
    .with_context(|| format!("recording {action}"))?;
    Ok(())
}

/// Queues something for the customer to be told, once.
///
/// Both channels, because a developer whose application stopped at midnight is
/// reachable by text and not by an inbox they will open on Monday.
async fn queue_notification(
    tx: &Transaction<'_>,
    workspace_id: Uuid,
    kind: &str,
    payload: &serde_json::Value,
) -> Result<()> {
    for channel in ["email", "sms"] {
        tx.execute(
            "INSERT INTO notifications (workspace_id, kind, channel, payload)
             VALUES ($1, $2, $3::text::notification_channel, $4)",
            &[&workspace_id, &kind, &channel, payload],
        )
        .await
        .context("queueing a notification")?;
    }
    Ok(())
}

#[derive(Debug, Clone)]
pub struct PaymentEvent {
    pub id: Uuid,
    pub provider: String,
    pub provider_reference: String,
    pub provider_status: String,
    pub amount_pesewas: i64,
    pub fee_pesewas: i64,
    pub account_hint: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BudgetRule {
    pub id: Uuid,
    pub limit_pesewas: i64,
    pub action: String,
}

/// A wallet whose balance does not equal the sum of its ledger.
#[derive(Debug, Clone, Copy)]
pub struct Drift {
    pub wallet_id: Uuid,
    pub workspace_id: Uuid,
    pub balance_pesewas: i64,
    pub ledger_total_pesewas: i64,
}
