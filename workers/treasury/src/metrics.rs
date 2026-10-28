//! What the treasury reports about itself.

use ryokai_shared::metrics::{Counter, Gauge, Kind, Sample, render};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Metrics {
    pub last_pass: Gauge,

    /// Wallets whose balance does not equal the sum of their ledger.
    ///
    /// The number that must be zero. Anything else means the cached balance and the
    /// history it is supposed to summarise have parted company, and a figure shown to
    /// a customer can no longer be defended.
    pub drifted_wallets: Gauge,

    pub suspended_workspaces: Gauge,

    pub credits: Counter,
    pub debits: Counter,
    pub suspensions: Counter,
    pub resumptions: Counter,
    pub rejected_events: Counter,
    pub low_balance_notices: Counter,
}

impl Metrics {
    #[must_use]
    pub fn body(&self) -> String {
        render(&[
            Sample::new(
                "ryokai_treasury_last_pass_timestamp_seconds",
                "When the treasury last completed a pass.",
                Kind::Gauge,
                self.last_pass.value() as f64,
            ),
            Sample::new(
                "ryokai_treasury_drifted_wallets",
                "Wallets whose balance does not equal the sum of their ledger. Must be zero.",
                Kind::Gauge,
                self.drifted_wallets.value() as f64,
            ),
            Sample::new(
                "ryokai_treasury_suspended_workspaces",
                "Workspaces stopped for a zero balance or a spending limit.",
                Kind::Gauge,
                self.suspended_workspaces.value() as f64,
            ),
            Sample::new(
                "ryokai_treasury_movements_total",
                "Money movements the treasury has made, by kind.",
                Kind::Counter,
                self.credits.value() as f64,
            )
            .labelled("movement", "credit"),
            Sample::new(
                "ryokai_treasury_movements_total",
                "Money movements the treasury has made, by kind.",
                Kind::Counter,
                self.debits.value() as f64,
            )
            .labelled("movement", "debit"),
            Sample::new(
                "ryokai_treasury_enforcement_total",
                "Workspaces stopped and started for money reasons.",
                Kind::Counter,
                self.suspensions.value() as f64,
            )
            .labelled("action", "suspended"),
            Sample::new(
                "ryokai_treasury_enforcement_total",
                "Workspaces stopped and started for money reasons.",
                Kind::Counter,
                self.resumptions.value() as f64,
            )
            .labelled("action", "resumed"),
            Sample::new(
                "ryokai_treasury_low_balance_notices_total",
                "Customers warned that their wallet is running out.",
                Kind::Counter,
                self.low_balance_notices.value() as f64,
            ),
            Sample::new(
                "ryokai_treasury_rejected_events_total",
                "Payment deliveries that did not credit anything: unknown reference, wrong amount, or a failure reported by the provider.",
                Kind::Counter,
                self.rejected_events.value() as f64,
            ),
        ])
    }
}

pub fn serve(metrics: Arc<Metrics>, listen: String) {
    tokio::spawn(async move {
        let render = Arc::new(move || metrics.body());
        if let Err(error) = ryokai_shared::metrics::serve(&listen, render).await {
            tracing::error!(%error, "metrics endpoint stopped");
        }
    });
}
