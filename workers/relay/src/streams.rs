//! The two streams.
//!
//! Build output comes from Postgres, because the builder has already copied it there
//! with secrets removed — streaming from the build pod instead would hand the
//! unredacted version straight to a browser. Runtime output comes from the Kubernetes
//! API, because nothing has stored it yet and a tail should show what is happening
//! now rather than what a shipper has got around to writing.

use crate::store::Store;
use axum::response::sse::Event;
use futures::{Stream, StreamExt as _};
use std::convert::Infallible;
use std::time::Duration;
use uuid::Uuid;

/// How often the build log is re-read.
///
/// Polling rather than LISTEN/NOTIFY: the builder would have to notify, and a missed
/// notification is a stream that silently stops. Half a second is below what anyone
/// perceives as lag in a build log.
const BUILD_POLL: Duration = Duration::from_millis(500);

/// Lines per read. A build that produced thousands of lines before the viewer arrived
/// is sent in batches rather than one query that returns all of it.
const BUILD_BATCH: i64 = 500;

/// How long a stream stays open with nothing happening.
///
/// A browser tab left on a finished build should not hold a socket and a pooled
/// database connection indefinitely.
const IDLE_LIMIT: Duration = Duration::from_secs(600);

/// Build output, from the first line to the end of the build.
pub fn build_log(
    store: Store,
    deployment_id: Uuid,
) -> impl Stream<Item = Result<Event, Infallible>> {
    futures::stream::unfold(
        BuildState {
            store,
            deployment_id,
            cursor: -1,
            // Checked only once the lines run out, so a finished build still streams
            // everything it produced before the stream closes.
            finished: false,
            idle_for: Duration::ZERO,
            done: false,
        },
        |mut state| async move {
            if state.done {
                return None;
            }

            loop {
                let lines = state
                    .store
                    .build_log_after(state.deployment_id, state.cursor, BUILD_BATCH)
                    .await
                    .unwrap_or_default();

                if let Some(last) = lines.last() {
                    state.cursor = last.sequence;
                    state.idle_for = Duration::ZERO;

                    let payload = serde_json::json!({
                        "lines": lines
                            .iter()
                            .map(|line| serde_json::json!({
                                "sequence": line.sequence,
                                "stream": line.stream,
                                "message": line.message,
                            }))
                            .collect::<Vec<_>>()
                    });

                    let event = Event::default().event("lines").data(payload.to_string());
                    return Some((Ok(event), state));
                }

                // No new lines. If the build has ended, say so and close — a stream
                // that stays open forever on a finished build is a leak the client
                // cannot see.
                if state.finished {
                    state.done = true;
                    return Some((Ok(Event::default().event("end").data("{}")), state));
                }

                state.finished = state
                    .store
                    .deployment_is_finished(state.deployment_id)
                    .await
                    .unwrap_or(false);

                if state.idle_for >= IDLE_LIMIT {
                    state.done = true;
                    return Some((Ok(Event::default().event("end").data("{}")), state));
                }

                tokio::time::sleep(BUILD_POLL).await;
                state.idle_for += BUILD_POLL;
            }
        },
    )
}

struct BuildState {
    store: Store,
    deployment_id: Uuid,
    cursor: i32,
    finished: bool,
    idle_for: Duration,
    done: bool,
}

/// Runtime output, from every pod of the active revision at once.
///
/// Each line carries the pod it came from, because with more than one replica an
/// interleaved tail is otherwise impossible to read.
pub async fn runtime_log(
    store: Store,
    kube: kube::Client,
    environment_id: Uuid,
    tail_lines: i64,
) -> impl Stream<Item = Result<Event, Infallible>> {
    use futures::AsyncBufReadExt as _;
    use k8s_openapi::api::core::v1::Pod;
    use kube::api::{Api, LogParams};

    let pods = store.running_pods(environment_id).await.unwrap_or_default();

    let mut per_pod = Vec::new();

    for pod in pods {
        let api: Api<Pod> = Api::namespaced(kube.clone(), &pod.namespace);
        let params = LogParams {
            follow: true,
            tail_lines: Some(tail_lines),
            // The platform's own containers are not in a tenant pod, so there is only
            // one to ask for; naming it avoids a surprise if that ever changes.
            container: Some("web".to_owned()),
            ..LogParams::default()
        };

        match api.log_stream(&pod.name, &params).await {
            Ok(reader) => {
                // The pod's own suffix is enough to tell replicas apart, and the full
                // name is noise in a log line.
                let label = pod.name.rsplit('-').next().unwrap_or(&pod.name).to_owned();

                let lines = reader.lines().map(move |line| {
                    let message =
                        line.unwrap_or_else(|error| format!("[log stream ended: {error}]"));
                    Ok(Event::default()
                        .event("line")
                        .data(serde_json::json!({ "pod": label, "message": message }).to_string()))
                });

                per_pod.push(lines.boxed());
            }
            Err(error) => {
                // One unreachable pod must not take down the tail of the others.
                tracing::debug!(pod = %pod.name, "could not open log: {error}");
            }
        }
    }

    if per_pod.is_empty() {
        // Said rather than left as an empty stream, which a browser cannot tell apart
        // from a quiet application.
        return futures::stream::once(async {
            Ok(Event::default()
                .event("end")
                .data(serde_json::json!({ "reason": "nothing is running" }).to_string()))
        })
        .boxed();
    }

    futures::stream::select_all(per_pod).boxed()
}
