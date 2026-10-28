//! Metrics exposition for the workers.
//!
//! Hand-written rather than pulled from a client library, because what the workers
//! need is a handful of gauges and counters rendered in a text format that has not
//! changed in a decade. A client library would bring a registry, a macro layer and a
//! HTTP stack to each of three binaries for that.
//!
//! The one metric that matters most is the timestamp of the last successful pass. Lag
//! is then `time() - that`, computed where the alert lives — which means a worker that
//! has silently stopped looks exactly like one that cannot reach the database, and
//! both are what the operator needs to hear about.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

/// A counter that only goes up, and a gauge that can go either way.
///
/// Both are `u64` underneath: none of these measure anything fractional except
/// durations, which are held as milliseconds and divided on the way out.
#[derive(Debug, Default)]
pub struct Counter(AtomicU64);

impl Counter {
    pub fn increment(&self) {
        self.0.fetch_add(1, Ordering::Relaxed);
    }

    pub fn add(&self, amount: u64) {
        self.0.fetch_add(amount, Ordering::Relaxed);
    }

    #[must_use]
    pub fn value(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

#[derive(Debug, Default)]
pub struct Gauge(AtomicU64);

impl Gauge {
    pub fn set(&self, value: u64) {
        self.0.store(value, Ordering::Relaxed);
    }

    /// Records "now", for the last-success timestamps every worker publishes.
    pub fn touch(&self) {
        self.set(
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|since| since.as_secs())
                .unwrap_or(0),
        );
    }

    #[must_use]
    pub fn value(&self) -> u64 {
        self.0.load(Ordering::Relaxed)
    }
}

/// What a metric is, for the exposition header.
#[derive(Debug, Clone, Copy)]
pub enum Kind {
    Counter,
    Gauge,
}

impl Kind {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Counter => "counter",
            Self::Gauge => "gauge",
        }
    }
}

/// One rendered metric.
#[derive(Debug)]
pub struct Sample {
    pub name: &'static str,
    pub help: &'static str,
    pub kind: Kind,
    pub value: f64,
    pub labels: BTreeMap<&'static str, String>,
}

impl Sample {
    #[must_use]
    pub fn new(name: &'static str, help: &'static str, kind: Kind, value: f64) -> Self {
        Self {
            name,
            help,
            kind,
            value,
            labels: BTreeMap::new(),
        }
    }

    #[must_use]
    pub fn labelled(mut self, key: &'static str, value: &str) -> Self {
        self.labels.insert(key, value.to_owned());
        self
    }
}

/// Renders samples in the Prometheus text format.
///
/// HELP and TYPE are emitted once per metric name even when a name carries several
/// label sets — repeating them is a parse error for some scrapers and noise for the
/// rest.
#[must_use]
pub fn render(samples: &[Sample]) -> String {
    let mut body = String::new();
    let mut described: Vec<&str> = Vec::new();

    for sample in samples {
        if !described.contains(&sample.name) {
            let _ = writeln!(body, "# HELP {} {}", sample.name, sample.help);
            let _ = writeln!(body, "# TYPE {} {}", sample.name, sample.kind.as_str());
            described.push(sample.name);
        }

        if sample.labels.is_empty() {
            let _ = writeln!(body, "{} {}", sample.name, sample.value);
        } else {
            let labels = sample
                .labels
                .iter()
                .map(|(key, value)| format!("{key}=\"{}\"", escape(value)))
                .collect::<Vec<_>>()
                .join(",");
            let _ = writeln!(body, "{}{{{}}} {}", sample.name, labels, sample.value);
        }
    }

    body
}

/// Escapes a label value, which may otherwise break the line it is on.
fn escape(value: &str) -> String {
    value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n")
}

/// Serves `/metrics` and `/healthz` on a plain TCP listener.
///
/// Deliberately tiny: it answers two paths, speaks HTTP/1.1 with no keep-alive, and
/// has no router. A scrape endpoint that needed a framework would be the largest
/// dependency in a worker that otherwise talks only to Postgres.
pub async fn serve(
    listen: &str,
    render_body: Arc<dyn Fn() -> String + Send + Sync>,
) -> std::io::Result<()> {
    use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

    let listener = tokio::net::TcpListener::bind(listen).await?;
    tracing::info!(%listen, "metrics listening");

    loop {
        let (mut socket, _) = match listener.accept().await {
            Ok(accepted) => accepted,
            Err(error) => {
                tracing::warn!(%error, "metrics accept failed");
                continue;
            }
        };

        let render_body = Arc::clone(&render_body);

        tokio::spawn(async move {
            let mut buffer = [0u8; 1024];
            let read = socket.read(&mut buffer).await.unwrap_or(0);
            let request = String::from_utf8_lossy(&buffer[..read]);

            // Only the path matters, and only two of them exist.
            let response = if request.starts_with("GET /metrics") {
                let body = render_body();
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain; version=0.0.4\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            } else if request.starts_with("GET /healthz") {
                let body = "ok\n";
                format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\n\
                     Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                )
            } else {
                "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                    .to_owned()
            };

            let _ = socket.write_all(response.as_bytes()).await;
            let _ = socket.shutdown().await;
        });
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    #[test]
    fn renders_a_counter_and_a_gauge() {
        let body = render(&[
            Sample::new("ryokai_builds_total", "Builds started.", Kind::Counter, 7.0),
            Sample::new(
                "ryokai_queue_depth",
                "Deployments waiting.",
                Kind::Gauge,
                2.0,
            ),
        ]);

        assert!(body.contains("# TYPE ryokai_builds_total counter"));
        assert!(body.contains("ryokai_builds_total 7"));
        assert!(body.contains("# TYPE ryokai_queue_depth gauge"));
        assert!(body.contains("ryokai_queue_depth 2"));
    }

    #[test]
    fn describes_a_metric_once_however_many_label_sets_it_has() {
        let body = render(&[
            Sample::new("ryokai_passes_total", "Passes.", Kind::Counter, 1.0)
                .labelled("outcome", "ok"),
            Sample::new("ryokai_passes_total", "Passes.", Kind::Counter, 2.0)
                .labelled("outcome", "failed"),
        ]);

        // Repeated HELP lines are a parse error for some scrapers and noise for the
        // rest.
        assert_eq!(body.matches("# HELP ryokai_passes_total").count(), 1);
        assert_eq!(body.matches("# TYPE ryokai_passes_total").count(), 1);
        assert!(body.contains(r#"ryokai_passes_total{outcome="ok"} 1"#));
        assert!(body.contains(r#"ryokai_passes_total{outcome="failed"} 2"#));
    }

    #[test]
    fn escapes_a_label_that_would_break_its_line() {
        let body = render(&[Sample::new("ryokai_thing", "A thing.", Kind::Gauge, 1.0)
            .labelled("reason", "he said \"no\"\nthen left")]);

        assert!(body.contains(r#"reason="he said \"no\"\nthen left""#));
        // One metric, one line.
        assert_eq!(
            body.lines()
                .filter(|line| line.starts_with("ryokai_thing"))
                .count(),
            1
        );
    }

    #[test]
    fn a_counter_only_goes_up() {
        let counter = Counter::default();
        counter.increment();
        counter.add(4);

        assert_eq!(counter.value(), 5);
    }

    #[test]
    fn touching_a_gauge_records_a_plausible_timestamp() {
        let gauge = Gauge::default();
        assert_eq!(gauge.value(), 0);

        gauge.touch();

        // Past 2020 and not in the far future: enough to catch a unit mix-up between
        // seconds and milliseconds, which is the mistake that makes lag alerts
        // nonsense.
        assert!(gauge.value() > 1_577_836_800);
        assert!(gauge.value() < 4_102_444_800);
    }
}
