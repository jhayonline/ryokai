//! An app's versions, and changing to one of them after confirming it.
//!
//! The confirmation is a `<details>` and an ordinary form, so neither waits for the app
//! to download. Going back to a version that works cannot wait for a slow connection.

use leptos::{html, prelude::*};
use serde::{Deserialize, Serialize};

use super::{actions::RollBackTo, art::Art, kit::EmptyState};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Version {
    pub id: String,
    pub number: i32,
    /// Whether the environment is set to it.
    pub current: bool,
    /// `serving`, `starting`, `not started`, or empty.
    pub state: String,
    /// "a1b2c3d", or empty.
    pub commit: String,
    pub message: String,
    /// "Built Nov 23".
    pub built: String,
    /// How the last attempt to release it went.
    pub result: Option<VersionResult>,
    /// Whether the variables have changed since, so there are two ways to change to it.
    pub variables_changed: bool,
    /// What the viewer may do with it.
    pub change: Option<Change>,
    /// Where to read why it may not be released, if it was stopped for breaking what is
    /// live. There is then no `change`.
    pub blocked: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VersionResult {
    /// "Went live", "Failed its check".
    pub words: String,
    /// As for [`super::app_state::LiveLine`].
    pub tone: String,
    pub href: String,
}

/// Changing to a version, and what to say before it is done.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// "Roll back".
    pub label: String,
    /// "Roll back to revision 1?"
    pub question: String,
    /// "Roll back to revision 1".
    pub confirm: String,
    /// What it does to data. The first thing said.
    pub data: String,
    /// What happens, in order.
    pub steps: String,
}

#[component]
pub(super) fn Versions(
    workspace: String,
    environment_id: String,
    versions: Vec<Version>,
    roll_back: ServerAction<RollBackTo>,
) -> impl IntoView {
    if versions.is_empty() {
        return view! {
            <div class="mt-4">
                <EmptyState
                    compact=true
                    art=Art::Projects
                    title="No revisions yet"
                    text="Each successful build becomes one, and you can roll back to its code without rebuilding."
                />
            </div>
        }
        .into_any();
    }
    let current = versions.iter().find(|version| version.current).cloned();
    view! {
        <ul class="versions">
            {versions.into_iter().map(|version| view! {
                <VersionRow
                    workspace=workspace.clone()
                    environment_id=environment_id.clone()
                    current=current.clone()
                    version
                    roll_back
                />
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[component]
fn VersionRow(
    workspace: String,
    environment_id: String,
    current: Option<Version>,
    version: Version,
    roll_back: ServerAction<RollBackTo>,
) -> impl IntoView {
    let number = version.number;
    let change = version.change.clone().map(|change| {
        view! {
            <ConfirmChange workspace environment_id current version=version.clone() change roll_back/>
        }
    });
    let blocked = version.blocked.clone();
    let state_tone = if version.state == "serving" {
        "text-cedi"
    } else {
        "text-ink-soft"
    };
    let Version {
        state,
        commit,
        message,
        built,
        result,
        ..
    } = version;

    view! {
        <li class="version">
            <div class="version__about">
                <p class="version__name">
                    {format!("Revision {number}")}
                    {(!state.is_empty()).then(|| view! {
                        <span class=format!("version__state {state_tone}")>{state}</span>
                    })}
                </p>
                <VersionChange commit message/>
                <p class="version__meta">
                    <span>{built}</span>
                    {result.map(|result| view! {
                        <a href=result.href class=format!("state__words state__words--{} state__link", result.tone)>
                            {result.words}
                            <span class="sr-only">{format!(", revision {number}")}</span>
                        </a>
                    })}
                </p>
            </div>
            {blocked.map(|href| view! {
                <a href=href class="btn btn--ghost version__open">
                    "See why it was stopped"
                    <span class="sr-only">{format!(": revision {number}")}</span>
                </a>
            })}
            {change}
        </li>
    }
}

#[component]
fn VersionChange(commit: String, message: String) -> impl IntoView {
    (!commit.is_empty() || !message.is_empty()).then(|| {
        view! {
            <p class="version__change">
                {(!commit.is_empty()).then(|| view! { <code>{commit}</code>" " })}
                {message}
            </p>
        }
    })
}

/// One side of the change, in words rather than only a number.
#[component]
fn Side(label: &'static str, version: Version) -> impl IntoView {
    let about = match version.result {
        Some(result) => format!("{}. Last attempt: {}.", version.built, result.words),
        None => version.built,
    };
    view! {
        <div class="confirm__side">
            <dt>{label}</dt>
            <dd>
                <strong>{format!("Revision {}", version.number)}</strong>
                <VersionChange commit=version.commit message=version.message/>
                <p class="version__meta">{about}</p>
            </dd>
        </div>
    }
}

#[component]
fn ConfirmChange(
    workspace: String,
    environment_id: String,
    current: Option<Version>,
    version: Version,
    change: Change,
    roll_back: ServerAction<RollBackTo>,
) -> impl IntoView {
    let panel = NodeRef::<html::Details>::new();
    let opener = NodeRef::<html::Summary>::new();
    let close = move |_| {
        #[cfg(feature = "hydrate")]
        {
            if let Some(panel) = panel.get_untracked() {
                let _ = panel.remove_attribute("open");
            }
            if let Some(opener) = opener.get_untracked() {
                let _ = opener.focus();
            }
        }
    };
    // What the person is shown, so that it is not done to something else.
    let shown = current
        .as_ref()
        .map(|current| current.id.clone())
        .unwrap_or_default();
    let again = version.current;
    let variables_changed = version.variables_changed;
    let (id, number) = (version.id.clone(), version.number);

    view! {
        // Named alike, so that opening one closes any other.
        <details class="confirm" name="change-version" node_ref=panel>
            <summary class="btn btn--ghost version__open" node_ref=opener>
                {change.label}
                <span class="sr-only">{format!(": revision {number}")}</span>
            </summary>
            <ActionForm action=roll_back attr:class="confirm__body">
                <input type="hidden" name="workspace" value=workspace/>
                <input type="hidden" name="environment_id" value=environment_id/>
                <input type="hidden" name="revision_id" value=id/>
                <input type="hidden" name="shown" value=shown/>
                <h3 class="confirm__title">{change.question}</h3>
                <p class="confirm__data">{change.data}</p>
                <dl class="confirm__sides">
                    {if again {
                        view! { <Side label="Start again" version/> }.into_any()
                    } else {
                        view! {
                            {match current {
                                Some(current) => view! { <Side label="Current version" version=current/> }.into_any(),
                                None => view! {
                                    <div class="confirm__side"><dt>"Current version"</dt><dd>"None"</dd></div>
                                }.into_any(),
                            }}
                            <Side label="Change to" version/>
                        }.into_any()
                    }}
                </dl>
                {if variables_changed {
                    view! {
                        <fieldset class="confirm__variables">
                            <legend>"Which variables should it use?"</legend>
                            <label class="choice">
                                <input type="radio" name="variables" value="current" checked=true/>
                                <span>
                                    <span class="block font-semibold text-ink">"Current variables"</span>
                                    <span class="block text-sm text-ink-soft">
                                        "The ones saved now. It may get a new revision number."
                                    </span>
                                </span>
                            </label>
                            <label class="choice">
                                <input type="radio" name="variables" value="original"/>
                                <span>
                                    <span class="block font-semibold text-ink">"Its old variables"</span>
                                    <span class="block text-sm text-ink-soft">
                                        "These can include passwords and keys you have replaced, even ones replaced because they leaked. Choose them only if changing your variables caused the problem."
                                    </span>
                                </span>
                            </label>
                        </fieldset>
                    }.into_any()
                } else {
                    view! {
                        <input type="hidden" name="variables" value="current"/>
                        <p class="confirm__text">"It uses your current variables."</p>
                    }.into_any()
                }}
                <p class="confirm__text">{change.steps}</p>
                <div class="confirm__actions">
                    <button type="submit" class="btn btn--solid" disabled=move || roll_back.pending().get()>
                        {move || if roll_back.pending().get() { "Starting…".to_owned() } else { change.confirm.clone() }}
                    </button>
                    <button type="button" class="btn btn--ghost" on:click=close>"Cancel"</button>
                </div>
            </ActionForm>
        </details>
    }
}

#[cfg(feature = "ssr")]
pub(super) mod words {
    use chrono::{DateTime, Utc};

    use super::{Change, Version, VersionResult};
    use crate::{
        backend::services::deployments::{RevisionRow, RevisionState},
        ui::console::{actions::server::when, app_state::words::happened},
    };

    fn failed(row: &RevisionRow) -> bool {
        row.last
            .as_ref()
            .is_some_and(|last| last.status == "failed")
    }

    /// What can be done with `row`, when the environment is set to `current`.
    fn change(row: &RevisionRow, current: Option<&RevisionRow>) -> Option<Change> {
        if row.blocked
            || row.state == RevisionState::Starting
            || (row.current && row.state != RevisionState::NotStarted)
        {
            return None;
        }
        let number = row.version;
        // By its code. A rollback with newer variables gives old code a new number, so
        // the number only tells apart two revisions of the same code.
        let newer = current
            .is_none_or(|current| (row.built_at, number) > (current.built_at, current.version));

        let (label, question, confirm) = if row.current {
            ("Try again", "Try revision", "Try revision")
        } else if newer && failed(row) {
            ("Check again", "Check revision", "Check revision")
        } else if newer {
            ("Switch to this", "Switch to revision", "Switch to revision")
        } else if row.state == RevisionState::NotStarted {
            ("Try again", "Try revision", "Try revision")
        } else {
            (
                "Roll back",
                "Roll back to revision",
                "Roll back to revision",
            )
        };
        let again = if matches!(label, "Try again" | "Check again") {
            " again"
        } else {
            ""
        };

        let data = if row.current {
            "This starts the code again. It won't restore data or undo database changes."
        } else if newer {
            "If this goes live, its code can change your real data. Rolling back won't undo that."
        } else {
            "This brings back code, not data. It won't undo database changes."
        };
        let first = if row.current {
            "Ryokai tries to start it. Anything already running keeps running meanwhile."
        } else if current.is_none() {
            "Nothing is set to be live, so Ryokai starts this without checking it first."
        } else {
            "Ryokai checks it first. If it passes, your site switches to it. If not, your site stays as it is."
        };
        Some(Change {
            label: label.to_owned(),
            question: format!("{question} {number}{again}?"),
            confirm: format!("{confirm} {number}{again}"),
            data: data.to_owned(),
            steps: format!("{first} Any other deploy that hasn't gone live yet is cancelled."),
        })
    }

    /// The newest ten, and the current one if it is not among them.
    pub fn versions(
        rows: &[RevisionRow],
        workspace: &str,
        can_deploy: bool,
        now: DateTime<Utc>,
    ) -> Vec<Version> {
        let current = rows.iter().find(|row| row.current);
        let deployment = |id| format!("/{workspace}/deployments/{id}");
        rows.iter()
            .enumerate()
            .filter(|(place, row)| *place < 10 || row.current)
            .map(|(_, row)| Version {
                id: row.id.to_string(),
                number: row.version,
                current: row.current,
                state: match row.state {
                    RevisionState::Serving => "serving",
                    RevisionState::Starting => "starting",
                    RevisionState::NotStarted => "not started",
                    RevisionState::Idle => "",
                }
                .to_owned(),
                commit: row
                    .commit
                    .as_deref()
                    .map(|commit| commit.chars().take(7).collect())
                    .unwrap_or_default(),
                message: row.message.clone(),
                built: format!("Built {}", when(row.built_at, now)),
                result: row.last.as_ref().map(|last| {
                    let (words, tone) = happened(&last.status, last.failure_kind.as_deref());
                    VersionResult {
                        words: words.to_owned(),
                        tone: tone.to_owned(),
                        href: deployment(last.deployment_id),
                    }
                }),
                variables_changed: row.variables_changed,
                change: can_deploy.then(|| change(row, current)).flatten(),
                blocked: row
                    .last
                    .as_ref()
                    .filter(|_| row.blocked)
                    .map(|last| deployment(last.deployment_id)),
            })
            .collect()
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::backend::services::deployments::LastRelease;
        use sea_orm::prelude::Uuid;

        /// A revision whose code was built on `day`.
        fn row(version: i32, day: i64) -> RevisionRow {
            let built_at = DateTime::from_timestamp(1_800_000_000 + day * 86_400, 0)
                .unwrap_or_default()
                .fixed_offset();
            RevisionRow {
                id: Uuid::from_u128(u128::from(version.unsigned_abs())),
                version,
                commit: None,
                image_digest: String::new(),
                created_at: built_at,
                current: false,
                state: RevisionState::Idle,
                variables_changed: false,
                built_at,
                message: String::new(),
                last: None,
                blocked: false,
            }
        }

        fn current(version: i32, day: i64) -> RevisionRow {
            RevisionRow {
                current: true,
                state: RevisionState::Serving,
                ..row(version, day)
            }
        }

        fn that_failed(row: RevisionRow) -> RevisionRow {
            RevisionRow {
                last: Some(LastRelease {
                    deployment_id: Uuid::from_u128(9),
                    status: "failed".to_owned(),
                    failure_kind: Some("checking".to_owned()),
                }),
                ..row
            }
        }

        fn offered(row: &RevisionRow, current: &RevisionRow) -> String {
            change(row, Some(current)).map_or_else(String::new, |change| change.label)
        }

        #[test]
        fn an_older_version_is_rolled_back_to_and_says_data_is_not_brought_back() {
            let change = change(&row(1, 1), Some(&current(2, 2))).unwrap();
            assert_eq!(change.question, "Roll back to revision 1?");
            assert_eq!(change.confirm, "Roll back to revision 1");
            assert_eq!(
                change.data,
                "This brings back code, not data. It won't undo database changes."
            );
            assert!(change.steps.contains("checks it first"));
            assert!(change.steps.contains("is cancelled"));
        }

        #[test]
        fn a_newer_version_that_failed_is_checked_again_and_never_rolled_back_to() {
            let change = change(&that_failed(row(3, 3)), Some(&current(2, 2))).unwrap();
            assert_eq!(change.label, "Check again");
            assert_eq!(change.confirm, "Check revision 3 again");
            assert!(change.data.contains("can change your real data"));
            // One that was rolled back from did not fail.
            assert_eq!(offered(&row(3, 3), &current(2, 2)), "Switch to this");
            // Its last attempt may have been a rollback, which is still not going back.
            let tried = RevisionRow {
                state: RevisionState::NotStarted,
                ..that_failed(row(3, 3))
            };
            assert_eq!(offered(&tried, &current(2, 2)), "Check again");
        }

        #[test]
        fn how_new_a_version_is_comes_from_its_code_and_not_its_number() {
            // Revision 1's code, released again with newer variables as revision 3.
            let live = current(3, 1);
            assert_eq!(offered(&that_failed(row(2, 2)), &live), "Check again");
            assert_eq!(offered(&row(1, 1), &live), "Roll back");
        }

        #[test]
        fn one_that_did_not_start_can_be_tried_again() {
            let older = RevisionRow {
                state: RevisionState::NotStarted,
                ..that_failed(row(1, 1))
            };
            assert_eq!(offered(&older, &current(2, 2)), "Try again");
            let stuck = RevisionRow {
                state: RevisionState::NotStarted,
                ..current(2, 2)
            };
            let change = change(&stuck, Some(&stuck)).unwrap();
            assert_eq!(change.confirm, "Try revision 2 again");
            assert!(!change.steps.contains("checks it first"));
        }

        #[test]
        fn with_nothing_live_it_says_that_nothing_is_checked() {
            let change = change(&that_failed(row(1, 1)), None).unwrap();
            assert!(change.steps.contains("without checking it first"));
        }

        #[test]
        fn nothing_is_offered_for_one_that_is_live_starting_or_blocked() {
            let live = current(2, 2);
            assert_eq!(offered(&live, &live), "");
            let starting = RevisionRow {
                state: RevisionState::Starting,
                ..row(1, 1)
            };
            assert_eq!(offered(&starting, &live), "");

            let blocked = RevisionRow {
                blocked: true,
                ..that_failed(row(3, 3))
            };
            let shown = versions(&[blocked, live], "ama", true, Utc::now());
            assert_eq!(shown[0].change, None);
            assert!(
                shown[0]
                    .blocked
                    .as_deref()
                    .unwrap()
                    .starts_with("/ama/deployments/")
            );
        }

        #[test]
        fn the_current_version_is_listed_however_many_are_newer() {
            let mut rows: Vec<_> = (2..=20).rev().map(|n| row(n, i64::from(n))).collect();
            rows.push(current(1, 1));
            let shown = versions(&rows, "ama", false, Utc::now());
            assert_eq!(shown.len(), 11);
            assert!(shown[10].current);
            assert!(shown.iter().all(|version| version.change.is_none()));
        }
    }
}
