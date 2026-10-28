//! What the builder reports about itself.

use ryokai_shared::metrics::{Counter, Gauge, Kind, Sample, render};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Metrics {
    pub last_pass: Gauge,

    /// Deployments waiting for a builder.
    ///
    /// The number an operator watches: builders are limited by a shared quota, so a
    /// queue that stays long means capacity rather than a bug — and a queue that
    /// grows while `last_pass` is fresh means builds are failing to claim.
    pub queue_depth: Gauge,

    pub builds_succeeded: Counter,
    pub builds_failed: Counter,

    /// Deployments created from pushes, cumulative.
    pub queued_from_pushes: Counter,
}

impl Metrics {
    #[must_use]
    pub fn body(&self) -> String {
        render(&[
            Sample::new(
                "ryokai_forge_last_pass_timestamp_seconds",
                "When the builder last completed a pass.",
                Kind::Gauge,
                self.last_pass.value() as f64,
            ),
            Sample::new(
                "ryokai_forge_queue_depth",
                "Deployments waiting to be built.",
                Kind::Gauge,
                self.queue_depth.value() as f64,
            ),
            Sample::new(
                "ryokai_forge_builds_total",
                "Builds finished, by outcome.",
                Kind::Counter,
                self.builds_succeeded.value() as f64,
            )
            .labelled("outcome", "succeeded"),
            Sample::new(
                "ryokai_forge_builds_total",
                "Builds finished, by outcome.",
                Kind::Counter,
                self.builds_failed.value() as f64,
            )
            .labelled("outcome", "failed"),
            Sample::new(
                "ryokai_forge_push_deployments_total",
                "Deployments created from repository pushes.",
                Kind::Counter,
                self.queued_from_pushes.value() as f64,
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
