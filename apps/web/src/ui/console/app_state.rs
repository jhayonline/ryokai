//! An app's state, as every page says it: what is live, what happened to its latest
//! deploy, and what needs doing.
//!
//! The words are all made here, on the server, so that no two pages can disagree. Times
//! are the clock's rather than "just now", because a page left open would go on saying
//! so. Ghana keeps UTC all year, so the server's clock is Accra's.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use super::actions::{load_app_states, load_one_app_state, load_outcome};

/// What is live. `tone` names its look: `good`, `bad`, `wait` or `quiet`. The words
/// always say it too.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveLine {
    /// "Running", "Not running".
    pub words: String,
    /// "Revision 2, checked at 14:32".
    pub detail: String,
    pub tone: String,
}

/// What happened to the newest deploy.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatestLine {
    pub id: String,
    /// "Failed its check", "Building", "Went live".
    pub words: String,
    /// "a1b2c3d Fix the checkout total", or empty.
    pub change: String,
    pub when: String,
    pub tone: String,
}

/// What happened to a deployment: "Failed its check", "Went live".
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HappenedLine {
    pub words: String,
    /// As for [`LiveLine`].
    pub tone: String,
}

/// Something to act on, and the one thing to do first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// Smaller comes first.
    pub rank: u8,
    pub title: String,
    /// As for [`LiveLine`].
    pub tone: String,
    pub text: String,
    /// Nothing, when the viewer's role could not use it.
    pub action: Option<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppState {
    pub name: String,
    pub project: String,
    pub live: LiveLine,
    pub latest: Option<LatestLine>,
    pub problem: Option<Problem>,
    /// What still costs money although the app is not running, if it is not.
    pub cost: Option<String>,
    /// Whether visiting it could work: something is live, and is not paused or known not
    /// to be running.
    pub visitable: bool,
    /// Where to read what went wrong, when there is something to read.
    pub failure_href: Option<String>,
}

/// Every app in a workspace.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppStates {
    /// "All working", "2 apps need attention".
    pub summary: String,
    /// "4 running, 1 asleep".
    pub counts: String,
    /// "14:33".
    pub updated: String,
    pub apps: Vec<AppState>,
}

/// What a failed deployment means, and what to do about it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    pub meaning: String,
    /// "Failed its check".
    pub what: String,
    pub cause: String,
    pub advice: String,
    /// Where to go to do it, as labels and links.
    pub links: Vec<(String, String)>,
    /// The environment and branch to deploy again, when that can help and the viewer may.
    pub deploy: Option<(String, String)>,
}

/// State that is loaded with the page, and again when the viewer asks or comes back to
/// the tab. Nothing else on the page is, so nothing being typed or watched is lost. It
/// is not polled, which would use data while nobody is looking.
pub(super) struct Refreshed<T: Clone + Send + Sync + 'static> {
    pub value: RwSignal<T>,
    /// The last attempt failed, so `value` is from before it.
    pub out_of_date: RwSignal<bool>,
    pub loading: RwSignal<bool>,
    pub again: Callback<()>,
}

// By hand, because deriving them would need `T` to be `Copy`. Its signals all are.
impl<T: Clone + Send + Sync + 'static> Clone for Refreshed<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: Clone + Send + Sync + 'static> Copy for Refreshed<T> {}

impl<T: Clone + Send + Sync + 'static> Refreshed<T> {
    pub fn new<Fut>(initial: T, load: impl Fn() -> Fut + Clone + Send + Sync + 'static) -> Self
    where
        Fut: Future<Output = Result<Option<T>, ServerFnError>> + 'static,
    {
        let value = RwSignal::new(initial);
        let out_of_date = RwSignal::new(false);
        let loading = RwSignal::new(false);
        let again = Callback::new(move |()| {
            if loading.get_untracked() {
                return;
            }
            loading.set(true);
            let load = load.clone();
            leptos::task::spawn_local(async move {
                let found = load().await;
                // The page may have been left meanwhile.
                if let Ok(Some(found)) = found {
                    value.try_set(found);
                    out_of_date.try_set(false);
                } else {
                    out_of_date.try_set(true);
                }
                loading.try_set(false);
            });
        });

        #[cfg(feature = "hydrate")]
        Effect::new(move |_| {
            let listener = window_event_listener(leptos::ev::visibilitychange, move |_| {
                if !document().hidden() {
                    again.run(());
                }
            });
            on_cleanup(move || listener.remove());
        });

        Self {
            value,
            out_of_date,
            loading,
            again,
        }
    }
}

/// When the state shown is from, and a way to ask again.
#[component]
pub(super) fn Freshness<T: Clone + Send + Sync + 'static>(
    state: Refreshed<T>,
    #[prop(into)] updated: Signal<String>,
) -> impl IntoView {
    view! {
        <p class="freshness">
            <span role="status">
                {move || if state.out_of_date.get() {
                    format!("Out of date: could not refresh. This is from {}.", updated.get())
                } else {
                    format!("Updated at {}", updated.get())
                }}
            </span>
            <button
                type="button"
                class="freshness__again"
                aria-disabled=move || state.loading.get().to_string()
                on:click=move |_| state.again.run(())
            >
                {move || if state.loading.get() { "Refreshing…" } else { "Refresh" }}
            </button>
        </p>
    }
}

/// What happened to a deployment. Never whether the app is up.
#[component]
pub(super) fn Happened(happened: HappenedLine) -> impl IntoView {
    view! {
        <span class=format!("state__words state__words--{}", happened.tone)>{happened.words}</span>
    }
}

/// What is live, then what happened to the latest deploy. Never one for the other.
#[component]
pub(super) fn StateLines(
    live: LiveLine,
    latest: Option<LatestLine>,
    /// Where a deployment is, to link the latest one. Left out inside another link.
    #[prop(optional, into)]
    workspace: Option<String>,
) -> impl IntoView {
    let (tone, latest_tone) = (
        format!("state__words state__words--{}", live.tone),
        latest
            .as_ref()
            .map(|latest| format!("state__words state__words--{}", latest.tone)),
    );
    view! {
        <span class="state">
            <span class="state__line">
                <span class="state__label">"Live version"</span>
                <span class="state__value">
                    <span class=tone>{live.words}</span>
                    {(!live.detail.is_empty()).then(|| view! { <span class="state__detail">{live.detail}</span> })}
                </span>
            </span>
            <span class="state__line">
                <span class="state__label">"Latest deploy"</span>
                <span class="state__value">
                    {match latest {
                        None => view! { <span class="state__words">"None yet"</span> }.into_any(),
                        Some(latest) => {
                            let words = match workspace {
                                Some(workspace) => view! {
                                    <a
                                        href=format!("/{workspace}/deployments/{}", latest.id)
                                        class=format!("{} state__link", latest_tone.unwrap_or_default())
                                    >
                                        {latest.words}
                                    </a>
                                }.into_any(),
                                None => view! { <span class=latest_tone>{latest.words}</span> }.into_any(),
                            };
                            view! {
                                {words}
                                <span class="state__detail">
                                    {latest.when}
                                    {(!latest.change.is_empty()).then(|| format!(", {}", latest.change))}
                                </span>
                            }.into_any()
                        }
                    }}
                </span>
            </span>
        </span>
    }
}

/// The state of a project, kept up to date on its own.
pub(super) fn one_app(
    workspace: String,
    initial: (AppState, String),
) -> Refreshed<(AppState, String)> {
    let project = initial.0.project.clone();
    Refreshed::new(initial, move || {
        load_one_app_state(workspace.clone(), project.clone())
    })
}

/// What a failed deployment means, kept up to date on its own.
pub(super) fn one_outcome(
    workspace: String,
    id: String,
    initial: (Outcome, String),
) -> Refreshed<(Outcome, String)> {
    Refreshed::new(initial, move || load_outcome(workspace.clone(), id.clone()))
}

/// The state of every app, kept up to date on its own.
pub(super) fn all_apps(workspace: String, initial: AppStates) -> Refreshed<AppStates> {
    Refreshed::new(initial, move || load_app_states(workspace.clone()))
}

#[cfg(feature = "ssr")]
pub(super) mod words {
    use chrono::{DateTime, Utc};

    use super::{AppState, AppStates, HappenedLine, LatestLine, LiveLine, Outcome, Problem};
    use crate::{
        backend::services::health::{Deployment, Health, Live},
        ui::console::actions::server::when,
    };

    /// What the viewer's role lets them use.
    #[derive(Clone, Copy)]
    pub struct Can {
        pub deploy: bool,
        pub see_billing: bool,
    }

    /// "14:32", or "Nov 22, 14:32" if that was not today.
    pub fn clock(at: DateTime<Utc>, now: DateTime<Utc>) -> String {
        let form = if at.date_naive() == now.date_naive() {
            "%H:%M"
        } else {
            "%b %-d, %H:%M"
        };
        at.format(form).to_string()
    }

    fn live(live: &Live, now: DateTime<Utc>) -> LiveLine {
        let line = |words: &str, detail: String, tone: &str| LiveLine {
            words: words.to_owned(),
            detail,
            tone: tone.to_owned(),
        };
        match live {
            Live::Nothing => line("Not live", String::new(), "quiet"),
            Live::Paused => line("Paused", "By billing. Its data is kept".to_owned(), "bad"),
            Live::Running { version, seen } => line(
                "Running",
                format!("Revision {version}, checked at {}", clock(*seen, now)),
                "good",
            ),
            Live::RunningOlder {
                version,
                wanted,
                seen,
            } => line(
                &format!("Running on revision {version}"),
                format!(
                    "Revision {wanted} is not ready. Checked at {}",
                    clock(*seen, now)
                ),
                "good",
            ),
            Live::Starting { version } => line("Starting", format!("Revision {version}"), "wait"),
            Live::NotRunning { version } => {
                line("Not running", format!("Revision {version}"), "bad")
            }
            Live::Asleep { version } => line(
                "Asleep",
                format!("Revision {version}. The next visit should wake it"),
                "quiet",
            ),
            Live::Unconfirmed { version, seen } => line(
                "Status not confirmed",
                match seen {
                    Some(seen) => {
                        format!("Revision {version}, last seen at {}", clock(*seen, now))
                    }
                    None => format!("Revision {version}, not seen yet"),
                },
                "warn",
            ),
        }
    }

    /// What happened to a deployment.
    pub fn happened(status: &str, failure_kind: Option<&str>) -> (&'static str, &'static str) {
        match (status, failure_kind) {
            ("queued", _) => ("Waiting to build", "wait"),
            ("detecting", _) => ("Reading your code", "wait"),
            ("building", _) => ("Building", "wait"),
            ("publishing", _) => ("Publishing", "wait"),
            ("releasing", _) => ("Releasing", "wait"),
            ("cancelled", _) => ("Cancelled", "quiet"),
            ("failed", Some("detecting")) => ("Could not read your code", "bad"),
            ("failed", Some("building")) => ("Build failed", "bad"),
            ("failed", Some("publishing")) => ("Could not be published", "bad"),
            ("failed", Some("copying" | "copy_refused")) => ("Could not be checked", "bad"),
            ("failed", Some("checking")) => ("Failed its check", "bad"),
            ("failed", Some("previous")) => ("Stopped before going live", "bad"),
            ("failed", Some("starting")) => ("Did not start", "bad"),
            ("failed", Some("suspended")) => ("Stopped by billing", "bad"),
            ("failed", Some("superseded")) => ("Replaced by a newer release", "quiet"),
            ("failed", _) => ("Failed", "bad"),
            _ => ("Went live", "quiet"),
        }
    }

    pub fn happened_line(status: &str, failure_kind: Option<&str>) -> HappenedLine {
        let (words, tone) = happened(status, failure_kind);
        HappenedLine {
            words: words.to_owned(),
            tone: tone.to_owned(),
        }
    }

    const SUPERSEDED: &str = "Superseded by a newer release.";

    /// Why a deployment failed, in the customer's terms. What is recorded also says where
    /// the environment is set, which may have changed since, so only the cause is kept.
    /// Done here, and not where it is recorded, so that older failures read the same.
    fn cause(reason: &str) -> String {
        let cause = reason
            .split_once("Cause: ")
            .map_or(reason, |(_, cause)| cause)
            .trim();
        if cause == "the environment was suspended before this could be checked" {
            "Your apps were paused before this could be checked.".to_owned()
        } else if cause.starts_with("not ready within ") {
            sentence(&format!("the app was {cause}"))
        } else {
            sentence(cause)
        }
    }

    /// Why a deployment failed, for a list. None if there is nothing to fix.
    pub fn short_cause(kind: Option<&str>, reason: &str) -> Option<String> {
        match kind {
            Some("superseded") => None,
            _ if reason.is_empty() || reason == SUPERSEDED => None,
            // What is recorded is about the live version, and not the one that failed.
            Some("previous") => Some(
                "The live version did not work on a copy of your data that this one had changed."
                    .to_owned(),
            ),
            _ => Some(cause(reason)),
        }
    }

    fn change(deployment: &Deployment) -> String {
        let commit: String = deployment.commit.chars().take(7).collect();
        [commit.as_str(), deployment.message.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// What visitors get, as a sentence, beside a deploy that failed.
    fn visitors_get(health: &Health, now: DateTime<Utc>) -> String {
        match &health.live {
            Live::Nothing => "Nothing is live.".to_owned(),
            Live::Paused => {
                "Billing has paused your app, so it is not running. Its data is kept.".to_owned()
            }
            Live::Running { version, .. } => {
                format!("Your app is still running, on revision {version}.")
            }
            Live::RunningOlder {
                version, wanted, ..
            } => format!(
                "Your app is still running, on revision {version}. Revision {wanted} is not ready."
            ),
            Live::Starting { version } => {
                format!("Revision {version} is starting, and nothing is ready yet.")
            }
            Live::NotRunning { version } => {
                format!("Revision {version} is not running, so visitors cannot use your app.")
            }
            Live::Asleep { version } => format!(
                "Revision {version} is still set to be live, and is asleep. The next visit should wake it."
            ),
            Live::Unconfirmed { version, seen } => {
                let since = seen.map_or_else(String::new, |seen| {
                    format!(" It was last seen at {}.", clock(seen, now))
                });
                format!(
                    "Revision {version} is set to be live, but Ryokai cannot confirm that it is running.{since}"
                )
            }
        }
    }

    fn problem(health: &Health, workspace: &str, can: Can, now: DateTime<Utc>) -> Option<Problem> {
        let project = format!("/{workspace}/projects/{}", health.project);
        let failed = health
            .failure
            .as_ref()
            .map(|failed| format!("/{workspace}/deployments/{}", failed.id));
        let see = |label: &str, href: String| Some((label.to_owned(), href));
        let trying = health.latest.as_ref().is_some_and(Deployment::in_flight);

        let (rank, title, action) = match &health.live {
            Live::NotRunning { .. } => (
                0,
                "Not running",
                match &failed {
                    Some(href) => see("See what went wrong", href.clone()),
                    None => see("Open its logs", format!("{project}/logs")),
                },
            ),
            Live::Paused => (
                1,
                "Paused",
                can.see_billing
                    .then(|| ("See billing".to_owned(), format!("/{workspace}/billing"))),
            ),
            Live::Unconfirmed { .. } => (2, "Status not confirmed", see("Open project", project)),
            _ => {
                let failure = health.failure.as_ref()?;
                let (words, _) = happened("failed", failure.failure_kind.as_deref());
                (3, words, see("See what went wrong", failed.clone()?))
            }
        };
        let mut text = visitors_get(health, now);
        if rank < 3 && failed.is_some() {
            text.push_str(" A deploy also failed.");
        } else if rank == 3 && !matches!(health.live, Live::Nothing) {
            text.push_str(" The change that failed is not live.");
        }
        if trying && failed.is_some() {
            text.push_str(" A newer deploy is in progress.");
        }
        Some(Problem {
            rank,
            title: title.to_owned(),
            tone: if rank == 2 { "warn" } else { "bad" }.to_owned(),
            text,
            action,
        })
    }

    pub fn app(health: &Health, workspace: &str, can: Can, now: DateTime<Utc>) -> AppState {
        AppState {
            name: health.name.clone(),
            project: health.project.clone(),
            live: live(&health.live, now),
            latest: health.latest.as_ref().map(|latest| {
                let (words, tone) = happened(&latest.status, latest.failure_kind.as_deref());
                LatestLine {
                    id: latest.id.to_string(),
                    words: words.to_owned(),
                    change: change(latest),
                    when: when(latest.queued_at.fixed_offset(), now),
                    tone: tone.to_owned(),
                }
            }),
            problem: problem(health, workspace, can, now),
            // Both halves together: one without the other misleads.
            cost: match health.live {
                Live::Asleep { .. } => Some("While it is asleep, its compute is not charged. Any databases still cost money."),
                Live::Paused => Some("While it is paused, its compute is not charged. Any databases still cost money."),
                _ => None,
            }
            .map(str::to_owned),
            visitable: !matches!(
                health.live,
                Live::Nothing | Live::Paused | Live::NotRunning { .. }
            ),
            failure_href: health
                .failure
                .as_ref()
                .map(|failed| format!("/{workspace}/deployments/{}", failed.id)),
        }
    }

    pub fn apps(all: &[Health], workspace: &str, can: Can, now: DateTime<Utc>) -> AppStates {
        let apps: Vec<AppState> = all
            .iter()
            .map(|health| app(health, workspace, can, now))
            .collect();
        let count = |wanted: fn(&Live) -> bool| all.iter().filter(|app| wanted(&app.live)).count();

        let running =
            count(|live| matches!(live, Live::Running { .. } | Live::RunningOlder { .. }));
        let nothing = count(|live| matches!(live, Live::Nothing));
        let counts = [
            (running, "running"),
            (count(|live| matches!(live, Live::Asleep { .. })), "asleep"),
            (
                count(|live| matches!(live, Live::Starting { .. })),
                "starting",
            ),
            (
                count(|live| matches!(live, Live::NotRunning { .. })),
                "not running",
            ),
            (count(|live| matches!(live, Live::Paused)), "paused"),
            (
                count(|live| matches!(live, Live::Unconfirmed { .. })),
                "not confirmed",
            ),
            (nothing, "not live"),
        ]
        .into_iter()
        .filter(|(number, _)| *number > 0)
        .map(|(number, what)| format!("{number} {what}"))
        .collect::<Vec<_>>()
        .join(", ");

        let summary = match apps.iter().filter(|app| app.problem.is_some()).count() {
            0 if nothing == apps.len() => "Nothing is live yet".to_owned(),
            0 if running > 0 => "All working".to_owned(),
            // Asleep or starting, which nobody has seen working.
            0 => "Nothing needs attention".to_owned(),
            1 => "1 app needs attention".to_owned(),
            many => format!("{many} apps need attention"),
        };
        AppStates {
            summary,
            counts,
            updated: clock(now, now),
            apps,
        }
    }

    /// Starts with a capital and ends with a full stop, as the rest of the page does.
    fn sentence(text: &str) -> String {
        let text = text.trim();
        let mut letters = text.chars();
        let Some(first) = letters.next() else {
            return String::new();
        };
        let end = if text.ends_with(['.', '…', '!', '?']) {
            ""
        } else {
            "."
        };
        format!("{}{}{end}", first.to_uppercase(), letters.as_str())
    }

    /// A failed deployment, for its own page.
    pub struct Failed<'a> {
        pub id: String,
        pub kind: Option<&'a str>,
        pub reason: &'a str,
        pub is_rollback: bool,
        pub can_release_anyway: bool,
    }

    pub fn outcome(
        failed: &Failed<'_>,
        health: &Health,
        workspace: &str,
        can: Can,
        now: DateTime<Utc>,
    ) -> Outcome {
        let project = format!("/{workspace}/projects/{}", health.project);
        let link = |label: &str, href: String| (label.to_owned(), href);
        let settings = || {
            link(
                "Check variables and settings",
                format!("{project}/settings"),
            )
        };
        let versions = || link("See other versions", project.clone());
        let visitors_get = visitors_get(health, now);

        let cause = cause(failed.reason);
        // This one is about the version that was live, and not the one that failed.
        let cause = if failed.kind == Some("previous") {
            format!(
                "The new version started. But when Ryokai tried the live version on a copy of your data that the new one had changed, the live version did not work. What Ryokai recorded about the live version: {cause}"
            )
        } else {
            cause
        };
        let (what, _) = happened("failed", failed.kind);
        let nothing_to_do = |meaning: String| Outcome {
            meaning,
            what: what.to_owned(),
            cause: cause.clone(),
            advice: String::new(),
            links: Vec::new(),
            deploy: None,
        };

        if failed.kind == Some("superseded") || failed.reason == SUPERSEDED {
            return nothing_to_do(format!(
                "A newer release replaced this one, so there is nothing to fix. {visitors_get}"
            ));
        }
        if health
            .failure
            .as_ref()
            .is_none_or(|open| open.id.to_string() != failed.id)
        {
            return nothing_to_do(format!(
                "This is no longer the deploy to fix. {visitors_get}"
            ));
        }

        let mut links = Vec::new();
        let mut again = true;
        let advice = match failed.kind {
            Some("previous") => {
                again = false;
                let anyway = if failed.can_release_anyway && can.deploy {
                    " You can also release this anyway, below, after reading what that can do."
                } else {
                    ""
                };
                format!(
                    "Split the change into steps that work with both the new version and the live one, then push the first.{anyway}"
                )
            }
            Some("copy_refused") => {
                again = false;
                "Trying again will not help while this is the case. The database has to get smaller, or Ryokai has to change what it can copy."
                    .to_owned()
            }
            Some("copying") => {
                "This may be temporary. Deploy again, and tell Ryokai if it keeps happening."
                    .to_owned()
            }
            Some("suspended") => {
                again = !matches!(health.live, crate::backend::services::health::Live::Paused);
                if can.see_billing {
                    links.push(link("See billing", format!("/{workspace}/billing")));
                }
                "If the balance ran out, top it up. Once the app is no longer paused, deploy again."
                    .to_owned()
            }
            Some("checking" | "starting") if failed.is_rollback => {
                again = false;
                links.push(versions());
                if can.deploy {
                    links.push(settings());
                }
                "Check the variables this version needs. Then try it again, or choose another version, from the project page."
                    .to_owned()
            }
            Some("checking" | "starting") => {
                if can.deploy {
                    links.push(settings());
                }
                "Read the log below, and check that your variables and release check page are right. Then deploy again."
                    .to_owned()
            }
            _ => "Read the log below. If your code needs a change, push it, which deploys it. Otherwise, deploy again."
                .to_owned(),
        };

        let not_live = match health.live {
            crate::backend::services::health::Live::Nothing => "",
            _ => " This change is not live.",
        };
        Outcome {
            meaning: format!("{visitors_get}{not_live}"),
            what: what.to_owned(),
            cause,
            advice,
            links,
            deploy: (again && can.deploy)
                .then(|| (health.environment_id.to_string(), health.branch.clone())),
        }
    }

    /// A preview's failed deployment. There is no live version to say anything about.
    pub fn preview_outcome(
        failed: &Failed<'_>,
        project: &str,
        workspace: &str,
        can: Can,
    ) -> Outcome {
        let mut outcome = Outcome {
            meaning:
                "This deploy was for a pull request's preview. It did not change your live version."
                    .to_owned(),
            what: happened("failed", failed.kind).0.to_owned(),
            cause: cause(failed.reason),
            advice: String::new(),
            links: Vec::new(),
            deploy: None,
        };
        outcome.advice = match failed.kind {
            Some("superseded") => return outcome,
            _ if failed.reason == SUPERSEDED => return outcome,
            Some("suspended") => {
                if can.see_billing {
                    outcome
                        .links
                        .push(("See billing".to_owned(), format!("/{workspace}/billing")));
                }
                "Once your apps are no longer paused, push to the pull request to build its preview again."
            }
            Some("copy_refused") => {
                "Trying again will not help while this is the case. The database has to get smaller, or Ryokai has to change what it can copy."
            }
            Some("copying") => {
                "This may be temporary. Push to the pull request to try again, and tell Ryokai if it keeps happening."
            }
            _ => {
                "Read the log below. If your code needs a change, push it to the pull request, which builds its preview again."
            }
        }
        .to_owned();
        outcome.links.push((
            "Open project".to_owned(),
            format!("/{workspace}/projects/{project}"),
        ));
        outcome
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use sea_orm::prelude::Uuid;

        #[test]
        fn a_cause_leaves_out_where_the_environment_was_set() {
            let recorded = "Revision 3 did not start, so the environment was not switched to it. It is still set to revision 2. Cause: ";
            let of = |cause: &str| short_cause(Some("checking"), &format!("{recorded}{cause}"));
            assert_eq!(
                of("not ready within 300 seconds").as_deref(),
                Some("The app was not ready within 300 seconds.")
            );
            assert_eq!(
                of("the environment was suspended before this could be checked").as_deref(),
                Some("Your apps were paused before this could be checked.")
            );
            // As it was recorded before there was a kind, and with nothing to take out.
            assert_eq!(
                short_cause(None, "The build failed.").as_deref(),
                Some("The build failed.")
            );
        }

        #[test]
        fn a_list_gives_no_reason_when_there_is_nothing_to_fix() {
            assert_eq!(short_cause(Some("superseded"), "anything"), None);
            assert_eq!(short_cause(None, SUPERSEDED), None);
            assert_eq!(short_cause(None, ""), None);
            let blocked = short_cause(Some("previous"), "Cause: it was not ready").unwrap();
            assert!(blocked.starts_with("The live version did not work"));
        }

        #[test]
        fn a_previews_failure_never_talks_about_what_is_live() {
            let outcome = |kind| {
                preview_outcome(
                    &Failed {
                        id: String::new(),
                        kind,
                        reason: "Cause: it answered 500",
                        is_rollback: false,
                        can_release_anyway: false,
                    },
                    "web",
                    "ama",
                    EVERYTHING,
                )
            };
            let failed = outcome(Some("building"));
            assert!(failed.meaning.contains("did not change your live version"));
            assert_eq!(failed.what, "Build failed");
            assert_eq!(failed.cause, "It answered 500.");
            assert!(failed.advice.contains("push it to the pull request"));
            // Deploying it again would deploy production.
            assert_eq!(failed.deploy, None);
            assert!(outcome(Some("superseded")).advice.is_empty());
            assert_eq!(outcome(Some("suspended")).links[0].0, "See billing");
        }

        #[test]
        fn an_app_that_is_not_running_says_what_still_costs_money() {
            let cost = |live: Live| app(&health(live, None), "ama", EVERYTHING, now()).cost;
            let asleep = cost(Live::Asleep { version: 2 }).unwrap();
            assert!(asleep.contains("compute is not charged"));
            assert!(asleep.contains("databases still cost money"));
            assert!(
                cost(Live::Paused)
                    .unwrap()
                    .contains("databases still cost money")
            );
            assert_eq!(cost(running()), None);
        }

        const EVERYTHING: Can = Can {
            deploy: true,
            see_billing: true,
        };

        fn now() -> DateTime<Utc> {
            DateTime::from_timestamp(1_800_000_000, 0).unwrap_or_default()
        }

        fn running() -> Live {
            Live::Running {
                version: 2,
                seen: now(),
            }
        }

        fn deployment(status: &str, kind: Option<&str>) -> Deployment {
            Deployment {
                id: Uuid::from_u128(9),
                status: status.to_owned(),
                failure_kind: kind.map(str::to_owned),
                failure_reason: None,
                commit: "abcdef0123".to_owned(),
                message: "Change it".to_owned(),
                queued_at: now(),
                revision_id: None,
            }
        }

        fn health(live: Live, failure: Option<&str>) -> Health {
            let failure = failure.map(|kind| deployment("failed", Some(kind)));
            Health {
                project: "web".to_owned(),
                name: "Web".to_owned(),
                environment_id: Uuid::from_u128(5),
                branch: "main".to_owned(),
                latest: failure.clone().or_else(|| Some(deployment("live", None))),
                live,
                failure,
            }
        }

        fn failed(kind: &str) -> Failed<'_> {
            Failed {
                id: Uuid::from_u128(9).to_string(),
                kind: Some(kind),
                reason: "Revision 3 did not start, so the environment was not switched to it. Cause: out of memory",
                is_rollback: false,
                can_release_anyway: false,
            }
        }

        fn every_live() -> [Live; 8] {
            [
                Live::Nothing,
                Live::Paused,
                running(),
                Live::RunningOlder {
                    version: 2,
                    wanted: 3,
                    seen: now(),
                },
                Live::Starting { version: 2 },
                Live::NotRunning { version: 2 },
                Live::Asleep { version: 2 },
                Live::Unconfirmed {
                    version: 2,
                    seen: None,
                },
            ]
        }

        #[test]
        fn a_failed_deploy_never_makes_a_working_app_look_broken() {
            let app = app(
                &health(running(), Some("checking")),
                "mine",
                EVERYTHING,
                now(),
            );
            assert_eq!(
                (app.live.words.as_str(), app.live.tone.as_str()),
                ("Running", "good")
            );
            let latest = app.latest.unwrap();
            assert_eq!(
                (latest.words.as_str(), latest.tone.as_str()),
                ("Failed its check", "bad")
            );
            assert!(app.visitable);
            assert!(
                app.problem
                    .unwrap()
                    .text
                    .starts_with("Your app is still running, on revision 2.")
            );
        }

        #[test]
        fn only_what_is_known_to_need_it_needs_attention_and_the_worst_is_first() {
            let ranks: Vec<_> = every_live()
                .into_iter()
                .map(|live| {
                    app(&health(live, None), "mine", EVERYTHING, now())
                        .problem
                        .map(|problem| problem.rank)
                })
                .collect();
            assert_eq!(
                ranks,
                [None, Some(1), None, None, None, Some(0), None, Some(2)]
            );
            // One app, once, with the worst of what is wrong.
            let both = app(
                &health(Live::NotRunning { version: 2 }, Some("starting")),
                "mine",
                EVERYTHING,
                now(),
            )
            .problem
            .unwrap();
            assert_eq!((both.rank, both.title.as_str()), (0, "Not running"));
            assert!(both.text.contains("A deploy also failed."));
        }

        #[test]
        fn all_working_is_said_only_when_something_is_known_to_be() {
            let summary = |all: &[Health]| apps(all, "mine", EVERYTHING, now()).summary;
            let asleep = || health(Live::Asleep { version: 1 }, None);
            let nothing = || health(Live::Nothing, None);

            assert_eq!(summary(&[health(running(), None), asleep()]), "All working");
            assert_eq!(summary(&[asleep(), nothing()]), "Nothing needs attention");
            assert_eq!(summary(&[nothing()]), "Nothing is live yet");
            assert_eq!(
                summary(&[health(running(), None), health(Live::Paused, None)]),
                "1 app needs attention"
            );
            let states = apps(
                &[health(running(), None), asleep(), nothing()],
                "mine",
                EVERYTHING,
                now(),
            );
            assert_eq!(states.counts, "1 running, 1 asleep, 1 not live");
        }

        #[test]
        fn every_failure_says_what_it_means_why_and_only_offers_what_can_help() {
            // Whether deploying again can help.
            for (kind, again) in [
                ("detecting", true),
                ("building", true),
                ("publishing", true),
                ("copying", true),
                ("copy_refused", false),
                ("checking", true),
                ("previous", false),
                ("starting", true),
                ("suspended", true),
            ] {
                let health = health(running(), Some(kind));
                let told = outcome(&failed(kind), &health, "mine", EVERYTHING, now());
                assert!(
                    told.meaning.contains("still running, on revision 2"),
                    "{kind}"
                );
                if kind == "previous" {
                    assert!(told.cause.contains("the live version did not work"));
                    assert!(
                        told.cause
                            .ends_with("about the live version: Out of memory.")
                    );
                } else {
                    assert_eq!(told.cause, "Out of memory.", "{kind}");
                }
                assert!(!told.advice.is_empty(), "{kind}");
                assert_eq!(told.deploy.is_some(), again, "{kind}");
                // Never a rollback: what is live was not affected.
                assert!(
                    !told
                        .links
                        .iter()
                        .any(|(label, _)| label.contains("versions")),
                    "{kind}"
                );
            }
        }

        #[test]
        fn a_rollback_that_failed_leads_to_the_other_versions() {
            let rollback = Failed {
                is_rollback: true,
                ..failed("starting")
            };
            let older = Live::RunningOlder {
                version: 2,
                wanted: 1,
                seen: now(),
            };
            let told = outcome(
                &rollback,
                &health(older, Some("starting")),
                "mine",
                EVERYTHING,
                now(),
            );
            assert!(told.meaning.contains("still running, on revision 2"));
            assert_eq!(told.links[0].1, "/mine/projects/web");
            assert_eq!(told.deploy, None);
        }

        #[test]
        fn one_that_was_replaced_or_fixed_asks_for_nothing() {
            for (kind, open) in [("superseded", Some("superseded")), ("checking", None)] {
                let told = outcome(
                    &failed(kind),
                    &health(running(), open),
                    "mine",
                    EVERYTHING,
                    now(),
                );
                assert!(told.advice.is_empty() && told.links.is_empty(), "{kind}");
                assert_eq!(told.deploy, None, "{kind}");
            }
        }

        #[test]
        fn a_paused_app_is_not_deployed_to_until_it_is_not() {
            let told = |live| {
                outcome(
                    &failed("suspended"),
                    &health(live, Some("suspended")),
                    "mine",
                    EVERYTHING,
                    now(),
                )
            };
            assert_eq!(told(Live::Paused).deploy, None);
            assert!(told(running()).deploy.is_some());
        }

        #[test]
        fn someone_who_cannot_act_still_sees_what_is_wrong() {
            let nothing = Can {
                deploy: false,
                see_billing: false,
            };
            let paused = app(&health(Live::Paused, None), "mine", nothing, now());
            assert_eq!(paused.problem.unwrap().action, None);
            for kind in ["checking", "suspended", "previous"] {
                let refused = Failed {
                    can_release_anyway: true,
                    ..failed(kind)
                };
                let told = outcome(
                    &refused,
                    &health(running(), Some(kind)),
                    "mine",
                    nothing,
                    now(),
                );
                assert!(!told.meaning.is_empty() && !told.advice.is_empty());
                assert!(told.links.is_empty(), "{kind}");
                assert_eq!(told.deploy, None);
                assert!(!told.advice.contains("release this anyway"));
            }
        }

        #[test]
        fn a_time_says_its_day_when_that_is_not_today() {
            assert_eq!(clock(now(), now()), now().format("%H:%M").to_string());
            let before = now() - chrono::Duration::days(2);
            assert_ne!(clock(before, now()), clock(now(), now()));
        }
    }
}
