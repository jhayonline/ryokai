//! What the warden reports about itself.

use ryokai_shared::metrics::{Counter, Gauge, Kind, Sample, render};
use std::sync::Arc;

#[derive(Debug, Default)]
pub struct Metrics {
    pub last_pass: Gauge,
    pub sleeping_environments: Gauge,

    /// The number this feature is judged on, in milliseconds.
    ///
    /// Request wakes only: a deploy wake is one nobody was waiting on, and including
    /// it would quietly improve the figure without improving anything a customer
    /// experienced.
    pub wake_p50_ms: Gauge,
    pub wake_p95_ms: Gauge,

    pub sleeps: Counter,
    pub wakes: Counter,
    pub unmeasured_wakes: Counter,
}

impl Metrics {
    #[must_use]
    pub fn body(&self) -> String {
        render(&[
            Sample::new(
                "ryokai_warden_last_pass_timestamp_seconds",
                "When the warden last completed a pass.",
                Kind::Gauge,
                self.last_pass.value() as f64,
            ),
            Sample::new(
                "ryokai_warden_sleeping_environments",
                "Environments currently scaled to zero.",
                Kind::Gauge,
                self.sleeping_environments.value() as f64,
            ),
            Sample::new(
                "ryokai_warden_wake_latency_ms",
                "Measured cold start for request wakes, over the last seven days.",
                Kind::Gauge,
                self.wake_p50_ms.value() as f64,
            )
            .labelled("quantile", "0.5"),
            Sample::new(
                "ryokai_warden_wake_latency_ms",
                "Measured cold start for request wakes, over the last seven days.",
                Kind::Gauge,
                self.wake_p95_ms.value() as f64,
            )
            .labelled("quantile", "0.95"),
            Sample::new(
                "ryokai_warden_sleeps_total",
                "Environments that went to sleep.",
                Kind::Counter,
                self.sleeps.value() as f64,
            ),
            Sample::new(
                "ryokai_warden_wakes_total",
                "Sleeps that ended.",
                Kind::Counter,
                self.wakes.value() as f64,
            ),
            Sample::new(
                "ryokai_warden_unmeasured_wakes_total",
                "Wakes whose latency could not be measured because the pod never became ready. A failed wake is not a fast one, so it is counted here rather than recorded as zero.",
                Kind::Counter,
                self.unmeasured_wakes.value() as f64,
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

/// The value at a quantile, from a sorted slice.
///
/// Nearest-rank rather than interpolated: these are latencies somebody actually
/// waited through, and the honest answer to "what is the 95th percentile" is one of
/// the measurements rather than a number between two of them.
#[must_use]
pub fn quantile(sorted: &[i64], q: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }

    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "an index into a slice of latencies, bounded below by the length"
    )]
    let rank = ((sorted.len() as f64) * q).ceil() as usize;

    let index = rank.saturating_sub(1).min(sorted.len() - 1);
    u64::try_from(sorted[index]).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::quantile;

    #[test]
    fn a_quantile_is_one_of_the_measurements() {
        let sorted = [100, 200, 300, 400, 900];

        assert_eq!(quantile(&sorted, 0.5), 300);
        assert_eq!(quantile(&sorted, 0.95), 900);
        // Not 850, or any other number nobody actually waited.
        let ninetieth = quantile(&sorted, 0.9);
        assert!(
            sorted
                .iter()
                .any(|measured| u64::try_from(*measured) == Ok(ninetieth))
        );
    }

    #[test]
    fn nothing_measured_reports_zero_rather_than_guessing() {
        assert_eq!(quantile(&[], 0.5), 0);
    }

    #[test]
    fn one_measurement_is_every_quantile() {
        assert_eq!(quantile(&[1_500], 0.5), 1_500);
        assert_eq!(quantile(&[1_500], 0.95), 1_500);
    }
}
