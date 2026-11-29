//! What the steward reports about itself.

use ryokai_shared::metrics::{Counter, Gauge, Kind, Sample, render};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Metrics {
    pub last_pass: Gauge,

    /// Datastores waiting to be created or removed.
    ///
    /// The one worth alerting on. A steward that is running and connected but not
    /// getting through its queue looks healthy by every other measure, and what a
    /// customer sees is a database that never appears.
    pub pending: Gauge,

    /// Provisioning attempts that ended with a reason recorded against the datastore.
    ///
    /// Counted rather than inferred from the table, because a failure that is retried
    /// and then succeeds leaves no trace in the row — and a datastore that takes four
    /// attempts to create is worth knowing about even when it works in the end.
    pub failures: Counter,

    /// Restores in flight. Each one is a whole second copy of the shared cluster
    /// standing up, so this is a capacity number as much as a progress one.
    pub restoring: Gauge,
    pub restores: Counter,
    pub restore_failures: Counter,

    /// Backups newly recorded. Zero for a long stretch means the nightly schedule has
    /// stopped producing them, which is invisible until somebody needs one.
    pub backups: Counter,

    /// Releases whose check has temporary data, each up to the size limit on the
    /// shared cluster's disk, and those waiting for room.
    pub check_copies: Gauge,
    pub checks_waiting: Gauge,
    /// Steps that failed and will be tried again. If this keeps rising, releases are
    /// stuck or copies of customers' data are not being deleted.
    pub check_errors: Counter,
}

impl Metrics {
    #[must_use]
    pub fn body(&self) -> String {
        render(&[
            Sample::new(
                "ryokai_steward_last_pass_timestamp_seconds",
                "When the steward last completed a pass.",
                Kind::Gauge,
                self.last_pass.value() as f64,
            ),
            Sample::new(
                "ryokai_steward_pending_datastores",
                "Datastores waiting to be created or removed.",
                Kind::Gauge,
                self.pending.value() as f64,
            ),
            Sample::new(
                "ryokai_steward_failures_total",
                "Provisioning attempts that failed.",
                Kind::Counter,
                self.failures.value() as f64,
            ),
            Sample::new(
                "ryokai_steward_restoring",
                "Restores in progress, each holding a recovered copy of a cluster.",
                Kind::Gauge,
                self.restoring.value() as f64,
            ),
            Sample::new(
                "ryokai_steward_restores_total",
                "Restores that completed.",
                Kind::Counter,
                self.restores.value() as f64,
            ),
            Sample::new(
                "ryokai_steward_restore_failures_total",
                "Restores that did not complete.",
                Kind::Counter,
                self.restore_failures.value() as f64,
            ),
            Sample::new(
                "ryokai_steward_backups_recorded_total",
                "Completed backups newly recorded against a datastore.",
                Kind::Counter,
                self.backups.value() as f64,
            ),
            Sample::new(
                "ryokai_steward_release_check_copies",
                "Releases whose check has temporary data, not yet deleted.",
                Kind::Gauge,
                self.check_copies.value() as f64,
            ),
            Sample::new(
                "ryokai_steward_release_checks_waiting",
                "Releases waiting for temporary data.",
                Kind::Gauge,
                self.checks_waiting.value() as f64,
            ),
            Sample::new(
                "ryokai_steward_release_check_errors_total",
                "Attempts to make or delete a check's temporary data that failed and will be tried again.",
                Kind::Counter,
                self.check_errors.value() as f64,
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
