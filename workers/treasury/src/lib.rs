//! The treasury's work, as a library so it can be tested against real Postgres
//! (`workers/billing-db-tests`). What the treasury is for is described in the binary.

pub mod metrics;
pub mod money;
pub mod store;

use anyhow::Result;
use chrono::{DurationRound as _, Utc};
use store::{Store, Worked};

/// One round: credits, then settlement and enforcement for each wallet.
pub async fn pass(store: &mut Store, gauges: &metrics::Metrics) -> Result<()> {
    let mut worked = Worked::default();

    // Payments first. A customer who has just topped up to get their application back
    // should not wait a whole cycle for the settlement pass to notice.
    while let Some(event) = store.next_payment_event().await? {
        let outcome = store.apply_payment_event(&event).await?;

        match outcome {
            "credited" => {
                worked.credited += 1;
                gauges.credits.add(1);
            }
            "already_settled" => {}
            _ => gauges.rejected_events.add(1),
        }

        tracing::info!(
            reference = %event.provider_reference,
            outcome,
            "payment delivery settled"
        );
    }

    // Only whole elapsed minutes are settled. The meter does not write the minute in
    // progress, and billing for one it has not counted would put the ledger ahead of
    // the usage it is supposed to be summarising.
    let now = Utc::now();
    let through = now
        .duration_trunc(chrono::Duration::minutes(1))
        .unwrap_or(now)
        - chrono::Duration::minutes(1);

    let mut suspended_now = 0_u64;

    for wallet in store.wallets().await? {
        if let Some(pesewas) = store.settle_usage(&wallet, through).await? {
            worked.debited += 1;
            gauges.debits.add(1);
            tracing::debug!(workspace = %wallet.workspace_id, pesewas, "usage settled");
        }

        // Re-read after settling: the decision below is about the balance as it is
        // now, not as it was at the top of the pass.
        let current = store
            .wallets()
            .await?
            .into_iter()
            .find(|candidate| candidate.id == wallet.id);

        let Some(current) = current else { continue };

        let spent = store.spent_this_month(current.workspace_id).await?;
        let rule = store.budget_rule(current.workspace_id).await?;

        let over_limit = rule
            .as_ref()
            .is_some_and(|rule| spent >= rule.limit_pesewas && rule.action == "notify_and_stop");

        let exhausted = money::is_exhausted(current.balance_pesewas);

        // Warned before it stops, not after. The threshold is the customer's, and the
        // projection is what makes the warning actionable: "two days left" is a thing
        // somebody can act on, "low balance" is not.
        //
        // A workspace that has never spent anything is not running low — it has not
        // started yet, and a low-balance warning as a welcome message is not a warning.
        if !exhausted && spent > 0 {
            let burn = store.daily_burn(current.workspace_id).await?;
            let days = money::days_remaining(current.balance_pesewas, burn);

            let running_out = current.balance_pesewas <= current.low_balance_threshold_pesewas
                || days.is_some_and(|days| days <= 2.0);

            if running_out && current.low_balance_notified_at.is_none() {
                store
                    .notify(
                        current.workspace_id,
                        "wallet.low_balance",
                        serde_json::json!({
                            "balancePesewas": current.balance_pesewas,
                            "dailyBurnPesewas": burn,
                            "daysRemaining": days,
                            // Named here because the disclosure has to be in the
                            // warning too: an environment asleep is still paying for
                            // its disk, and a customer who reads "idle costs nothing"
                            // and then runs dry will not take that well.
                            "storageKeepsCharging": true,
                        }),
                    )
                    .await?;
                store.mark_low_balance_notified(current.id).await?;
                gauges.low_balance_notices.add(1);

                tracing::info!(
                    workspace = %current.workspace_id,
                    balance = current.balance_pesewas,
                    days = days.unwrap_or(f64::INFINITY),
                    "warned that the balance is running out"
                );
            }

            // Comfortably funded again: let the next drain warn afresh rather than
            // staying silent because of a notice sent weeks ago.
            if !running_out && current.low_balance_notified_at.is_some() {
                store.clear_low_balance_notice(current.id).await?;
            }
        }

        if exhausted || over_limit {
            let reason = if exhausted {
                "zero_balance"
            } else {
                "spending_limit"
            };

            let stopped = store.suspend(current.workspace_id, reason).await?;

            // Only when something was actually stopped. A workspace that has just been
            // created sits at a zero balance with nothing deployed, which is simply
            // where everyone starts — telling them their compute has stopped before
            // they have ever run any would be alarming and untrue, and it would be the
            // first thing the platform ever said to them.
            if stopped > 0 {
                worked.suspended += 1;
                gauges.suspensions.add(1);
                store.mark_suspended(current.id, true).await?;
                store
                    .notify(
                        current.workspace_id,
                        if exhausted {
                            "wallet.exhausted"
                        } else {
                            "budget.limit_reached"
                        },
                        serde_json::json!({
                            "balancePesewas": current.balance_pesewas,
                            "environmentsStopped": stopped,
                            // Said in the message itself, because this is the moment a
                            // customer is most afraid they have lost something.
                            "dataRetained": true,
                        }),
                    )
                    .await?;

                tracing::warn!(
                    workspace = %current.workspace_id,
                    reason,
                    balance = current.balance_pesewas,
                    "compute stopped; data retained"
                );

                if let Some(rule) = rule.as_ref().filter(|_| over_limit) {
                    if rule.triggered_at.is_none() {
                        store.mark_limit_triggered(rule.id).await?;
                        worked.limits_applied += 1;
                    }
                }
            }

            suspended_now += 1;
        } else if current.suspended_at.is_some() {
            // The balance came back. Everything it owned is still there, which is the
            // whole point of suspending rather than deleting.
            let started = store.resume(current.workspace_id).await?;
            store.mark_suspended(current.id, false).await?;

            if started > 0 {
                worked.resumed += 1;
                gauges.resumptions.add(1);
                store.clear_low_balance_notice(current.id).await?;
                tracing::info!(workspace = %current.workspace_id, "compute resumed");
            }
        }
    }

    gauges.suspended_workspaces.set(suspended_now);

    let drift = store.reconcile().await?;
    gauges.drifted_wallets.set(drift.len() as u64);

    for wallet in &drift {
        // Not corrected. A balance that has parted company with its history is a
        // question for a person, and silently rewriting one to match the other would
        // destroy the evidence of which was wrong.
        tracing::error!(
            wallet = %wallet.wallet_id,
            workspace = %wallet.workspace_id,
            balance = wallet.balance_pesewas,
            ledger = wallet.ledger_total_pesewas,
            difference = wallet.balance_pesewas - wallet.ledger_total_pesewas,
            "balance does not equal the sum of its ledger"
        );
    }

    gauges.last_pass.touch();

    if worked.credited > 0 || worked.debited > 0 || worked.suspended > 0 || worked.resumed > 0 {
        tracing::info!(
            credited = worked.credited,
            debited = worked.debited,
            suspended = worked.suspended,
            resumed = worked.resumed,
            "treasury pass"
        );
    }

    Ok(())
}
