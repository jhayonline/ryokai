//! What the meter reports about itself.

use ryokai_shared::metrics::{Counter, Gauge, Kind, Sample, render};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Metrics {
    pub last_pass: Gauge,

    /// How far behind the newest accrued minute is, in seconds.
    ///
    /// The number that matters. A meter which is running, connected and accruing
    /// nothing looks healthy by every other measure, and lost minutes are not
    /// recoverable once they fall outside the lookback — so the lag is what an alert
    /// watches rather than whether the process is up.
    pub lag_seconds: Gauge,

    pub compute_ticks: Counter,
    pub reserved_ticks: Counter,
    pub datastore_ticks: Counter,
    pub build_ticks: Counter,
}

impl Metrics {
    #[must_use]
    pub fn body(&self) -> String {
        render(&[
            Sample::new(
                "ryokai_meter_last_pass_timestamp_seconds",
                "When the meter last completed a pass.",
                Kind::Gauge,
                self.last_pass.value() as f64,
            ),
            Sample::new(
                "ryokai_meter_accrual_lag_seconds",
                "Age of the newest accrued minute. Lost minutes are not recoverable once they fall outside the lookback.",
                Kind::Gauge,
                self.lag_seconds.value() as f64,
            ),
            Sample::new(
                "ryokai_meter_ticks_total",
                "Usage ticks written, by resource.",
                Kind::Counter,
                self.compute_ticks.value() as f64,
            )
            .labelled("resource", "process_compute"),
            Sample::new(
                "ryokai_meter_ticks_total",
                "Usage ticks written, by resource.",
                Kind::Counter,
                self.reserved_ticks.value() as f64,
            )
            .labelled("resource", "reserved_capacity"),
            Sample::new(
                "ryokai_meter_ticks_total",
                "Usage ticks written, by resource.",
                Kind::Counter,
                self.datastore_ticks.value() as f64,
            )
            .labelled("resource", "managed_datastore"),
            Sample::new(
                "ryokai_meter_ticks_total",
                "Usage ticks written, by resource.",
                Kind::Counter,
                self.build_ticks.value() as f64,
            )
            .labelled("resource", "build_minutes"),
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
