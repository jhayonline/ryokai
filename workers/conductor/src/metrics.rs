//! What the controller reports about itself.
//!
//! The important one is `last_pass`. Lag is `time() - last_pass`, computed where the
//! alert lives, which means a controller that has silently stopped looks the same as
//! one that cannot reach the database — and both are what an operator needs to hear
//! about before a customer does.

use ryokai_shared::metrics::{Counter, Gauge, Kind, Sample, render};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Metrics {
    /// When the last pass finished without an error.
    pub last_pass: Gauge,
    pub passes_completed: Counter,
    pub passes_failed: Counter,

    /// Environments the last pass reconciled, and how many of those failed.
    pub environments: Gauge,
    pub environment_failures: Gauge,

    /// Namespaces removed, cumulative. A sudden jump here is worth noticing.
    pub namespaces_removed: Counter,
}

impl Metrics {
    #[must_use]
    pub fn body(&self) -> String {
        render(&[
            Sample::new(
                "ryokai_conductor_last_pass_timestamp_seconds",
                "When the last reconcile pass completed without error.",
                Kind::Gauge,
                self.last_pass.value() as f64,
            ),
            Sample::new(
                "ryokai_conductor_passes_total",
                "Reconcile passes, by outcome.",
                Kind::Counter,
                self.passes_completed.value() as f64,
            )
            .labelled("outcome", "completed"),
            Sample::new(
                "ryokai_conductor_passes_total",
                "Reconcile passes, by outcome.",
                Kind::Counter,
                self.passes_failed.value() as f64,
            )
            .labelled("outcome", "failed"),
            Sample::new(
                "ryokai_conductor_environments",
                "Environments reconciled in the last pass.",
                Kind::Gauge,
                self.environments.value() as f64,
            ),
            Sample::new(
                "ryokai_conductor_environment_failures",
                "Environments that failed to reconcile in the last pass.",
                Kind::Gauge,
                self.environment_failures.value() as f64,
            ),
            Sample::new(
                "ryokai_conductor_namespaces_removed_total",
                "Tenant namespaces removed because their environment was gone.",
                Kind::Counter,
                self.namespaces_removed.value() as f64,
            ),
        ])
    }
}

/// Starts the scrape endpoint, which must never be able to stop the controller.
pub fn serve(metrics: Arc<Metrics>, listen: String) {
    tokio::spawn(async move {
        let render = Arc::new(move || metrics.body());
        if let Err(error) = ryokai_shared::metrics::serve(&listen, render).await {
            // Logged and dropped: a controller that exits because nothing can scrape
            // it has turned a monitoring problem into an outage.
            tracing::error!(%error, "metrics endpoint stopped");
        }
    });
}
