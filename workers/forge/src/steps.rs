//! What the build pod's status says about each step, in words for the build log.
//!
//! A step's output is only half of why a build failed. A container that the runtime
//! could not start ("failed to exec as user 1001:1001"), an image that cannot be pulled,
//! or a step killed for using too much memory leaves no output at all: the reason is
//! only in the pod's status. Without reading it, a build that failed in two seconds
//! shows a log that simply stops.

use k8s_openapi::api::core::v1::{ContainerState, ContainerStatus, Pod};

/// Most lines of a termination message copied into the log.
const MESSAGE_LINES: usize = 20;

/// Waiting reasons that will not resolve on their own: the pod would sit there until
/// the Job's deadline.
const STUCK: [&str; 5] = [
    "ErrImagePull",
    "ImagePullBackOff",
    "InvalidImageName",
    "CreateContainerConfigError",
    "CreateContainerError",
];

/// Where one step is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Not started, and may still start.
    Pending,
    /// Running or finished, so it has a log to read.
    Started,
    /// Will never start: the pod has failed, or it is stuck with this reason.
    Never(Option<String>),
}

/// What a step does, for a person reading the log.
fn describe(container: &str) -> &str {
    match container {
        "fetch" => "fetch step (reading the repository)",
        "configure" => "configure step (writing build settings)",
        "prepare" => "prepare step (installing and building the site)",
        "build" => "build step (the buildpacks)",
        other => other,
    }
}

fn statuses(pod: &Pod) -> impl Iterator<Item = &ContainerStatus> {
    let status = pod.status.as_ref();
    status
        .and_then(|status| status.init_container_statuses.as_ref())
        .into_iter()
        .flatten()
        .chain(
            status
                .and_then(|status| status.container_statuses.as_ref())
                .into_iter()
                .flatten(),
        )
}

fn find<'a>(pod: &'a Pod, container: &str) -> Option<&'a ContainerStatus> {
    statuses(pod).find(|status| status.name == container)
}

fn pod_failed(pod: &Pod) -> bool {
    pod.status
        .as_ref()
        .and_then(|status| status.phase.as_deref())
        == Some("Failed")
}

/// Whether a step can be read yet, or ever will be.
pub fn step(pod: &Pod, container: &str) -> Step {
    let state = find(pod, container).and_then(|status| status.state.as_ref());
    match state {
        Some(ContainerState {
            running: Some(_), ..
        })
        | Some(ContainerState {
            terminated: Some(_),
            ..
        }) => Step::Started,
        Some(ContainerState {
            waiting: Some(waiting),
            ..
        }) if waiting
            .reason
            .as_deref()
            .is_some_and(|reason| STUCK.contains(&reason)) =>
        {
            Step::Never(Some(waiting_line(
                container,
                waiting.reason.as_deref(),
                waiting.message.as_deref(),
            )))
        }
        _ if pod_failed(pod) => Step::Never(None),
        _ => Step::Pending,
    }
}

/// The first step that cannot start and never will, in words. A pod in that state
/// stays pending until the Job's deadline, so the build is failed at once instead.
pub fn stuck(pod: &Pod) -> Option<String> {
    statuses(pod).find_map(|status| {
        let waiting = status.state.as_ref()?.waiting.as_ref()?;
        let reason = waiting.reason.as_deref()?;
        STUCK
            .contains(&reason)
            .then(|| waiting_line(&status.name, Some(reason), waiting.message.as_deref()))
    })
}

fn waiting_line(container: &str, reason: Option<&str>, message: Option<&str>) -> String {
    let why = match reason {
        Some("ErrImagePull" | "ImagePullBackOff") => "its image could not be pulled",
        Some("InvalidImageName") => "its image name is not valid",
        _ => "the container could not be created",
    };
    let mut line = format!("The {} cannot start: {why}.", describe(container));
    if let Some(message) = message.map(str::trim).filter(|message| !message.is_empty()) {
        line.push(' ');
        line.push_str(message);
    }
    line
}

/// Why each failed step stopped, as log lines: the step, its exit code, and the
/// runtime's own message when there is one.
pub fn failures(pod: &Pod) -> Vec<String> {
    let mut lines = Vec::new();
    for status in statuses(pod) {
        let Some(terminated) = status
            .state
            .as_ref()
            .and_then(|state| state.terminated.as_ref())
        else {
            continue;
        };
        if terminated.exit_code == 0 {
            continue;
        }
        let reason = match terminated.reason.as_deref() {
            Some("OOMKilled") => ", because it ran out of memory".to_owned(),
            Some("DeadlineExceeded") => ", because the build ran out of time".to_owned(),
            Some("Error") | None => String::new(),
            Some(other) => format!(" ({other})"),
        };
        lines.push(format!(
            "The {} failed with exit code {}{reason}.",
            describe(&status.name),
            terminated.exit_code
        ));
        if let Some(message) = terminated.message.as_deref() {
            lines.extend(
                message
                    .lines()
                    .map(str::trim_end)
                    .filter(|line| !line.is_empty())
                    .take(MESSAGE_LINES)
                    .map(str::to_owned),
            );
        }
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;
    use k8s_openapi::api::core::v1::{
        ContainerStateRunning, ContainerStateTerminated, ContainerStateWaiting, PodStatus,
    };

    fn container(name: &str, state: ContainerState) -> ContainerStatus {
        ContainerStatus {
            name: name.to_owned(),
            state: Some(state),
            ..ContainerStatus::default()
        }
    }

    fn terminated(code: i32, reason: &str, message: Option<&str>) -> ContainerState {
        ContainerState {
            terminated: Some(ContainerStateTerminated {
                exit_code: code,
                reason: Some(reason.to_owned()),
                message: message.map(str::to_owned),
                ..ContainerStateTerminated::default()
            }),
            ..ContainerState::default()
        }
    }

    fn waiting(reason: &str, message: &str) -> ContainerState {
        ContainerState {
            waiting: Some(ContainerStateWaiting {
                reason: Some(reason.to_owned()),
                message: Some(message.to_owned()),
            }),
            ..ContainerState::default()
        }
    }

    fn pod(phase: &str, init: Vec<ContainerStatus>, main: Vec<ContainerStatus>) -> Pod {
        Pod {
            status: Some(PodStatus {
                phase: Some(phase.to_owned()),
                init_container_statuses: Some(init),
                container_statuses: Some(main),
                ..PodStatus::default()
            }),
            ..Pod::default()
        }
    }

    #[test]
    fn a_step_the_runtime_could_not_start_says_why() {
        // The failure seen when the build ran as the wrong user: no output at all,
        // only the runtime's message.
        let pod = pod(
            "Failed",
            vec![
                container("fetch", terminated(0, "Completed", None)),
                container("configure", terminated(0, "Completed", None)),
            ],
            vec![container(
                "build",
                terminated(
                    128,
                    "StartError",
                    Some("failed to exec as user 1001:1001: operation not permitted"),
                ),
            )],
        );

        assert_eq!(
            failures(&pod),
            [
                "The build step (the buildpacks) failed with exit code 128 (StartError).",
                "failed to exec as user 1001:1001: operation not permitted",
            ]
        );
    }

    #[test]
    fn running_out_of_memory_is_said_in_words() {
        let pod = pod(
            "Failed",
            vec![container("prepare", terminated(137, "OOMKilled", None))],
            vec![],
        );
        assert_eq!(
            failures(&pod),
            [
                "The prepare step (installing and building the site) failed with exit code 137, because it ran out of memory."
            ]
        );
    }

    #[test]
    fn steps_that_succeeded_are_not_reported() {
        let pod = pod(
            "Succeeded",
            vec![container("fetch", terminated(0, "Completed", None))],
            vec![container("build", terminated(0, "Completed", None))],
        );
        assert!(failures(&pod).is_empty());
    }

    #[test]
    fn an_image_that_cannot_be_pulled_fails_at_once() {
        let pod = pod(
            "Pending",
            vec![
                container("fetch", terminated(0, "Completed", None)),
                container(
                    "prepare",
                    waiting("ImagePullBackOff", "Back-off pulling image \"oven/bun:9\""),
                ),
            ],
            vec![],
        );

        let line = stuck(&pod);
        assert_eq!(
            line.as_deref(),
            Some(
                "The prepare step (installing and building the site) cannot start: its image could not be pulled. Back-off pulling image \"oven/bun:9\""
            )
        );
        assert_eq!(step(&pod, "prepare"), Step::Never(line));
    }

    #[test]
    fn a_step_after_a_failure_is_never_waited_for() {
        let pod = pod(
            "Failed",
            vec![
                container("fetch", terminated(1, "Error", None)),
                container("configure", waiting("PodInitializing", "")),
            ],
            vec![container("build", waiting("PodInitializing", ""))],
        );
        assert_eq!(step(&pod, "configure"), Step::Never(None));
        assert_eq!(step(&pod, "fetch"), Step::Started);
    }

    #[test]
    fn a_step_still_initialising_is_waited_for() {
        let pod = pod(
            "Pending",
            vec![container(
                "fetch",
                ContainerState {
                    running: Some(ContainerStateRunning::default()),
                    ..ContainerState::default()
                },
            )],
            vec![container("build", waiting("PodInitializing", ""))],
        );
        assert_eq!(step(&pod, "build"), Step::Pending);
        assert!(stuck(&pod).is_none());
    }
}
