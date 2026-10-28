//! What the release step reports about itself.

use ryokai_shared::metrics::{Counter, Gauge, Kind, Sample, render};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Metrics {
    pub last_pass: Gauge,

    /// Promoted revisions still waiting to serve.
    ///
    /// Normally zero or one for a moment. Several at once, or one that stays, means
    /// deploys are not reaching readiness — which is worth an alert well before the
    /// rollbacks start arriving.
    pub awaiting_readiness: Gauge,

    pub promotions: Counter,
    pub confirmations: Counter,
    pub rollbacks: Counter,
    pub supersessions: Counter,
}

impl Metrics {
    #[must_use]
    pub fn body(&self) -> String {
        render(&[
            Sample::new(
                "ryokai_releaser_last_pass_timestamp_seconds",
                "When the release step last completed a pass.",
                Kind::Gauge,
                self.last_pass.value() as f64,
            ),
            Sample::new(
                "ryokai_releaser_awaiting_readiness",
                "Promoted revisions not yet serving.",
                Kind::Gauge,
                self.awaiting_readiness.value() as f64,
            ),
            Sample::new(
                "ryokai_releaser_outcomes_total",
                "What happened to promoted revisions.",
                Kind::Counter,
                self.promotions.value() as f64,
            )
            .labelled("outcome", "promoted"),
            Sample::new(
                "ryokai_releaser_outcomes_total",
                "What happened to promoted revisions.",
                Kind::Counter,
                self.confirmations.value() as f64,
            )
            .labelled("outcome", "serving"),
            Sample::new(
                "ryokai_releaser_outcomes_total",
                "What happened to promoted revisions.",
                Kind::Counter,
                self.rollbacks.value() as f64,
            )
            .labelled("outcome", "rolled_back"),
            Sample::new(
                "ryokai_releaser_outcomes_total",
                "What happened to promoted revisions.",
                Kind::Counter,
                self.supersessions.value() as f64,
            )
            .labelled("outcome", "superseded"),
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
