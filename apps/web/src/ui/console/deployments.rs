use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::{use_params_map, use_query_map};

use super::actions::{
    DeployEnvironment, DeploymentListRow, DeploymentView, ReleaseAnyway, Stage, load_deployment,
    load_deployments, watch_build,
};
use super::app_state::{Freshness, Happened, Outcome, one_outcome};
use super::art::Art;
use super::copy_button::CopyButton;
use super::kit::{EmptyState, LoadProblem, PageHeader, Skeleton};
use super::shell::{ConsoleSection, ConsoleShell, workspace_slug};
use super::workspace::{FormOutcome, state_of};

#[component]
pub fn DeploymentsPage() -> impl IntoView {
    let slug = workspace_slug();
    let query = use_query_map();
    let project = Signal::derive(move || query.read().get("project"));
    let before = Signal::derive(move || query.read().get("before"));
    let page = Resource::new_blocking(
        move || (slug.get(), project.get(), before.get()),
        |(slug, project, before)| load_deployments(slug, project, before),
    );

    view! {
        <ConsoleShell active=ConsoleSection::Deployments>
            <div class="console__body pt-8">
                <PageHeader
                    title="Deployments"
                    description="Every deployment of every project, newest first. Open one to see its stages and its log."
                    art=Art::Deploy
                />
                <Transition fallback=|| view! { <Skeleton class="h-64 w-full rounded-xl"/> }>
                    {move || Suspend::new(async move {
                        let slug = slug.get_untracked();
                        let chosen = project.get_untracked().unwrap_or_default();
                        let found = match page.await {
                            Ok(found) => found,
                            Err(_) => return view! { <LoadProblem retry=move |()| page.refetch()/> }.into_any(),
                        };
                        let Some(page) = found else {
                            return view! { <p class="text-ink-soft">"Deployments are not available."</p> }.into_any();
                        };
                        let older = page.next.map(|next| {
                            let mut href = format!("/{slug}/deployments?before={next}");
                            if !chosen.is_empty() {
                                href.push_str(&format!("&project={chosen}"));
                            }
                            view! { <a href=href class="btn btn--ghost mt-6">"Older deployments"</a> }
                        });
                        let chip = |label: String, value: String| {
                            let current = value == chosen;
                            let href = if value.is_empty() {
                                format!("/{slug}/deployments")
                            } else {
                                format!("/{slug}/deployments?project={value}")
                            };
                            view! {
                                <a href=href class="chip" aria-current=current.then_some("page")>{label}</a>
                            }
                        };
                        view! {
                            {(page.projects.len() > 1).then(|| view! {
                                <nav class="chips" aria-label="Show deployments of">
                                    {chip("All projects".to_owned(), String::new())}
                                    {page.projects.iter().map(|(value, name)| chip(name.clone(), value.clone())).collect_view()}
                                </nav>
                            })}
                            {if page.rows.is_empty() {
                                view! {
                                    <EmptyState
                                        art=Art::Deploy
                                        title="No deployments yet"
                                        text="Deploying a project, or pushing to its branch, adds one here."
                                        action_href=format!("/{slug}/new")
                                        action_label="New project"
                                    />
                                }.into_any()
                            } else {
                                view! { <DayGroups workspace=slug.clone() rows=page.rows/> }.into_any()
                            }}
                            {older}
                        }.into_any()
                    })}
                </Transition>
            </div>
        </ConsoleShell>
    }
}

/// The list, broken into days: a heading per day and that day's deployments under it.
#[component]
pub(super) fn DayGroups(workspace: String, rows: Vec<DeploymentListRow>) -> impl IntoView {
    let mut groups: Vec<(String, Vec<DeploymentListRow>)> = Vec::new();
    for row in rows {
        match groups.last_mut() {
            Some((day, group)) if *day == row.day => group.push(row),
            _ => groups.push((row.day.clone(), vec![row])),
        }
    }
    groups
        .into_iter()
        .map(|(day, rows)| {
            let workspace = workspace.clone();
            view! {
                <section class="day-group">
                    <h2 class="day-group__title">{day}</h2>
                    <ul class="row-list">
                        {rows.into_iter().map(|row| view! { <DeploymentRow workspace=workspace.clone() row/> }).collect_view()}
                    </ul>
                </section>
            }
        })
        .collect_view()
}

#[component]
fn DeploymentRow(workspace: String, row: DeploymentListRow) -> impl IntoView {
    let DeploymentListRow {
        id,
        project,
        environment,
        happened,
        source,
        message,
        started_by,
        time,
        failure,
        ..
    } = row;
    view! {
        <li>
            <a href=format!("/{workspace}/deployments/{id}") class="deploy-row">
                <span class="deploy-row__status"><Happened happened/></span>
                <span class="min-w-0 flex-1">
                    <span class="clip block">
                        <span class="font-semibold text-ink">{project}</span>
                        <span class="text-ink-faint">{format!("  {environment}")}</span>
                    </span>
                    <span class="mt-1 flex min-w-0 items-baseline gap-2 text-[0.875rem] text-ink-soft">
                        <code class="commit-chip">{source}</code>
                        <span class="clip clip--two">{message}</span>
                    </span>
                    {failure.map(|reason| view! {
                        <span class="mt-1.5 block text-[0.8125rem] text-fail">{reason}</span>
                    })}
                </span>
                <span class="deploy-row__meta">
                    <span>{started_by}</span>
                    <span class="font-mono text-ink-faint">{time}</span>
                </span>
            </a>
        </li>
    }
}

#[component]
pub fn DeploymentDetailPage() -> impl IntoView {
    let params = use_params_map();
    let slug = workspace_slug();
    let id = Signal::derive(move || params.read().get("deployment_id").unwrap_or_default());
    // Bumped when a live build ends, so the status and stages catch up.
    let refreshed = RwSignal::new(0u32);
    let page = Resource::new_blocking(
        move || (slug.get(), id.get(), refreshed.get()),
        |(slug, id, _)| load_deployment(slug, id),
    );

    view! {
        <ConsoleShell active=ConsoleSection::Deployments>
            <div class="console__body pt-8">
                <Transition fallback=|| view! { <Skeleton class="h-72 w-full rounded-xl"/> }>
                    {move || Suspend::new(async move {
                        let slug = slug.get_untracked();
                        let found = match page.await {
                            Ok(found) => found,
                            Err(_) => return view! {
                                <Title text="Deployment · Ryokai"/>
                                <h1 class="sr-only">"Deployment"</h1>
                                <LoadProblem retry=move |()| page.refetch()/>
                            }.into_any(),
                        };
                        match found {
                            None => view! {
                                <Title text="Deployment · Ryokai"/>
                                <h1 class="sr-only">"Deployment"</h1>
                                <a href=format!("/{slug}/deployments") class="flow-back">"← All deployments"</a>
                                <EmptyState
                                    title="This deployment is not available."
                                    text="It may belong to another workspace, or the link is mistyped."
                                    action_href=format!("/{slug}/deployments")
                                    action_label="All deployments"
                                />
                            }.into_any(),
                            Some(deployment) => view! { <DeploymentDetail workspace=slug deployment refreshed/> }.into_any(),
                        }
                    })}
                </Transition>
            </div>
        </ConsoleShell>
    }
}

#[component]
fn DeploymentDetail(
    workspace: String,
    deployment: DeploymentView,
    refreshed: RwSignal<u32>,
) -> impl IntoView {
    let commit_short = deployment
        .commit
        .get(..12)
        .unwrap_or(&deployment.commit)
        .to_owned();
    let project_href = format!("/{workspace}/projects/{}", deployment.project_slug);
    let context = log_context(&deployment);

    let state = match deployment.status.as_str() {
        "failed" => "Failed deploy",
        _ => "Deploy",
    };

    view! {
        <Title text=format!("{state} · {} · Ryokai", deployment.project_name)/>
        <a href=format!("/{workspace}/deployments") class="flow-back">"← All deployments"</a>
        <header class="detail-head">
            <div class="min-w-0 flex-1">
                <h1 class="detail-head__title">
                    <a href=project_href.clone() class="detail-head__link">{deployment.project_name.clone()}</a>
                    <span class="text-ink-faint">{format!(" / {}", deployment.environment)}</span>
                </h1>
                <p class="mt-2 flex min-w-0 flex-wrap items-center gap-2 text-ink-soft sm:flex-nowrap">
                    {if deployment.commit.is_empty() {
                        view! { <span class="text-ink-faint">"The commit is resolved when the build starts"</span> }.into_any()
                    } else {
                        view! {
                            <code class="commit-chip">{commit_short}</code>
                            <span class="clip">{deployment.message.clone()}</span>
                        }.into_any()
                    }}
                </p>
            </div>
            <Happened happened=deployment.happened.clone()/>
        </header>

        {match deployment.outcome.clone() {
            Some(outcome) => view! {
                <OutcomePanel
                    workspace=workspace.clone()
                    id=deployment.id.clone()
                    outcome=(outcome, deployment.updated.clone())
                />
            }.into_any(),
            // The project is gone, so there is nothing to say beyond why.
            None => deployment.failure.clone().map(|reason| view! {
                <p class="alert alert--fail mt-6" role="alert">{reason}</p>
            }).into_any(),
        }}
        {deployment.can_release_anyway.then(|| view! {
            <section class="panel mt-4" aria-labelledby="release-anyway">
                <h2 id="release-anyway" class="text-[1.0625rem] font-semibold">"Release it anyway"</h2>
                <ReleaseAnywayForm workspace=workspace.clone() id=deployment.id.clone()/>
            </section>
        })}

        {(!deployment.stages.is_empty()).then(|| view! {
            <div class="panel mt-4"><Stages stages=deployment.stages.clone()/></div>
        })}

        <dl class="facts mt-4">
            <Fact term="Project">
                <a href=project_href class="underline decoration-rule hover:decoration-ink">{deployment.project_name.clone()}</a>
            </Fact>
            {deployment.repository.clone().map(|repository| view! {
                <Fact term="Repository"><code class="font-mono text-[0.9375rem]">{repository}</code></Fact>
            })}
            <Fact term="Branch"><code class="font-mono text-[0.9375rem]">{deployment.branch.clone()}</code></Fact>
            <Fact term="How it started">{deployment.started_by.clone()}</Fact>
            {(deployment.framework != "unknown").then(|| view! {
                <Fact term="Detected">{deployment.framework.clone()}</Fact>
            })}
            {deployment.revision.map(|version| view! {
                <Fact term="Revision">{version}</Fact>
            })}
            {deployment.image_digest.clone().map(|digest| view! {
                <Fact term="Image">
                    <span class="flex min-w-0 items-center gap-2">
                        <code class="truncate font-mono text-sm">{digest.clone()}</code>
                        <CopyButton text=digest label="Copy the image digest"/>
                    </span>
                </Fact>
            })}
        </dl>

        <BuildLog
            context
            workspace=workspace.clone()
            id=deployment.id.clone()
            initial=deployment.lines.clone()
            follow=deployment.in_flight
            refreshed
        />
    }
}

/// What a failed deployment means for the app, why it failed, and what to do next, in
/// that order.
#[component]
fn OutcomePanel(workspace: String, id: String, outcome: (Outcome, String)) -> impl IntoView {
    let shown = one_outcome(workspace.clone(), id, outcome);
    let deploy = ServerAction::<DeployEnvironment>::new();
    let deployed = Signal::derive(move || state_of(deploy.value().get()));
    let sent = move || deployed.get().notice.is_some();

    view! {
        <section class="panel outcome mt-6">
            {move || {
                let Outcome { meaning, what, cause, advice, links, deploy: again } =
                    shown.value.with(|(outcome, _)| outcome.clone());
                let workspace = workspace.clone();
                view! {
                    <p class="outcome__meaning">{meaning}</p>
                    {(!cause.is_empty()).then(|| view! {
                        <h2 class="outcome__title">"What went wrong"</h2>
                        <p class="outcome__text"><strong class="outcome__what">{what}". "</strong>{cause}</p>
                    })}
                    {(!advice.is_empty()).then(|| view! {
                        <h2 class="outcome__title">"What to do next"</h2>
                        <p class="outcome__text">{advice}</p>
                    })}
                    <div class="outcome__actions">
                        {again.map(|(environment, branch)| view! {
                            <ActionForm action=deploy attr:class="inline">
                                <input type="hidden" name="workspace" value=workspace/>
                                <input type="hidden" name="environment_id" value=environment/>
                                <button
                                    type="submit"
                                    class="btn btn--solid"
                                    aria-describedby="deploy-latest"
                                    disabled=move || deploy.pending().get() || sent()
                                >
                                    {move || if deploy.pending().get() { "Deploying…" } else { "Deploy latest commit" }}
                                </button>
                            </ActionForm>
                            <p id="deploy-latest" class="outcome__note">
                                "Deploys the newest code on "<code class="font-mono">{branch}</code>
                                ", which may not be the code that failed."
                            </p>
                        })}
                        {links.into_iter().map(|(label, href)| view! {
                            <a href=href class="btn btn--ghost">{label}</a>
                        }).collect_view()}
                    </div>
                }
            }}
            <FormOutcome state=deployed/>
            <Freshness state=shown updated=Signal::derive(move || shown.value.with(|(_, updated)| updated.clone()))/>
        </section>
    }
}

/// Releases a build that breaks what is live, after saying what that means.
#[component]
fn ReleaseAnywayForm(workspace: String, id: String) -> impl IntoView {
    let release = ServerAction::<ReleaseAnyway>::new();
    let state = Signal::derive(move || state_of(release.value().get()));
    let sent = move || state.get().notice.is_some();

    view! {
        <ActionForm action=release attr:class="mt-3">
            <input type="hidden" name="workspace" value=workspace/>
            <input type="hidden" name="id" value=id/>
            <p class="outcome__text">
                "Releasing this anyway changes your real data. Your current version may fail while the new one starts, and rolling back may not fix your site, because a rollback does not undo changes to your data. If the only problem is that your current version's release check page is already failing, it may be safe. Your name is recorded."
            </p>
            <button
                type="submit"
                class="btn btn--danger mt-4"
                disabled=move || release.pending().get() || sent()
            >
                {move || if release.pending().get() { "Releasing…" } else { "Release anyway" }}
            </button>
            <FormOutcome state/>
        </ActionForm>
    }
}

/// The heading a copied build log starts with: enough for whoever reads it (a teammate,
/// or a coding agent asked to fix the build) to know what was built and how it ended.
fn log_context(deployment: &DeploymentView) -> String {
    let mut lines = vec![format!(
        "Ryokai build log: {} ({})",
        deployment.project_name, deployment.environment
    )];
    if let Some(repository) = &deployment.repository {
        lines.push(format!("Repository: {repository}"));
    }
    let commit = deployment.commit.chars().take(12).collect::<String>();
    lines.push(if commit.is_empty() {
        format!("Branch: {}", deployment.branch)
    } else {
        format!("Branch: {} at {commit}", deployment.branch)
    });
    if !deployment.message.is_empty() {
        lines.push(format!("Commit message: {}", deployment.message));
    }
    if deployment.framework != "unknown" {
        lines.push(format!("Detected: {}", deployment.framework));
    }
    lines.push(match &deployment.failure {
        Some(failure) => format!("Status: {} ({failure})", deployment.happened.words),
        None => format!("Status: {}", deployment.happened.words),
    });
    lines.join("\n") + "\n"
}

#[component]
fn Fact(term: &'static str, children: Children) -> impl IntoView {
    view! {
        <div class="facts__item">
            <dt>{term}</dt>
            <dd>{children()}</dd>
        </div>
    }
}

/// Queued → detecting → building → publishing → releasing → live, as a line with a
/// node per stage, filled as far as this deployment has got.
#[component]
fn Stages(stages: Vec<Stage>) -> impl IntoView {
    view! {
        <ol class="stages" aria-label="Progress">
            {stages.into_iter().map(|stage| {
                let class = format!("stage stage--{}", stage.state);
                view! {
                    <li class=class>
                        <span class="stage__node" aria-hidden="true">
                            {(stage.state == "done").then(|| view! {
                                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round" stroke-linejoin="round"><path d="m4 8.5 2.5 2.5L12 5.5"/></svg>
                            })}
                            {(stage.state == "failed").then(|| view! {
                                <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2.2" stroke-linecap="round"><path d="M5 5l6 6M11 5l-6 6"/></svg>
                            })}
                        </span>
                        <span class="stage__name">{stage.name.clone()}</span>
                        <span class="sr-only">{format!("({})", stage.state)}</span>
                        {stage.at.map(|at| view! { <span class="stage__at">{at}</span> })}
                    </li>
                }
            }).collect_view()}
        </ol>
    }
}

/// Where the log is coming from. `Live` is only reached in the browser.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
enum Following {
    Stored,
    Connecting,
    Live,
    Ended(String),
}

/// The stored build log, then the rest of it live through `relay` while the build
/// runs. Lines are kept in sequence order and a line already shown is never repeated.
#[component]
fn BuildLog(
    /// What the log is of, put above it when copied.
    context: String,
    workspace: String,
    id: String,
    initial: Vec<(i32, String, String)>,
    follow: bool,
    refreshed: RwSignal<u32>,
) -> impl IntoView {
    let lines = RwSignal::new(initial);
    let state = RwSignal::new(Following::Stored);
    if follow {
        Effect::new(move |started: Option<bool>| {
            if started.is_none() {
                state.set(Following::Connecting);
                let (workspace, id) = (workspace.clone(), id.clone());
                leptos::task::spawn_local(async move {
                    match watch_build(workspace, id).await {
                        Ok(Some(url)) => live::open(&url, lines, state, refreshed),
                        _ => state.set(Following::Ended(
                            "The live log is not available right now; reload for the latest lines."
                                .to_owned(),
                        )),
                    }
                });
            }
            true
        });
    }

    // The whole log as text, with what it is of on top: pasted into a coding agent it
    // needs no other explanation.
    let copied = Signal::derive(move || {
        lines.with(|shown| {
            let mut text = context.clone();
            text.push('\n');
            for (_, stream, message) in shown {
                if stream == "stderr" {
                    text.push_str("[stderr] ");
                }
                text.push_str(message);
                text.push('\n');
            }
            text
        })
    });

    view! {
        <div class="section-head mt-10">
            <h2>"Build log"</h2>
            {move || lines.with(|shown| !shown.is_empty()).then(|| view! {
                <CopyButton text=copied label="Copy the build log, with what it is of" caption="Copy log"/>
            })}
        </div>
        <div>
            <div class="terminal">
                <div class="max-h-[34rem] overflow-y-auto py-3">
                    {move || {
                        let shown = lines.get();
                        if shown.is_empty() {
                            view! { <p class="px-4 py-2 text-sm text-ink-faint">{if follow { "Nothing has been logged yet." } else { "Nothing was logged." }}</p> }.into_any()
                        } else {
                            view! {
                                <ol class="terminal__lines">
                                    {shown.into_iter().enumerate().map(|(index, (_, stream, message))| view! { <LogLine number=index + 1 stream message/> }).collect_view()}
                                </ol>
                            }.into_any()
                        }
                    }}
                </div>
            </div>
            <div class="mt-2.5 flex items-baseline gap-4 text-sm text-ink-faint" role="status">
                <span>{move || match lines.with(Vec::len) { 1 => "1 line".to_owned(), n => format!("{n} lines") }}</span>
                {move || match state.get() {
                    Following::Live => Some(view! { <span class="text-cedi">"live"</span> }.into_any()),
                    Following::Connecting => Some(view! { <span>"connecting…"</span> }.into_any()),
                    Following::Ended(reason) => Some(view! { <span>{reason}</span> }.into_any()),
                    Following::Stored => None,
                }}
            </div>
        </div>
    }
}

#[component]
fn LogLine(number: usize, stream: String, message: String) -> impl IntoView {
    let class = match stream.as_str() {
        "platform" => "terminal__line text-work",
        "stderr" => "terminal__line text-charge",
        _ => "terminal__line text-ink",
    };
    view! {
        <li class=class>
            <span class="terminal__number" aria-hidden="true">{number}</span>
            <span class="terminal__text">{message}</span>
        </li>
    }
}

/// The browser side of a build log stream: an `EventSource` on `relay`, which sends
/// `lines` events of `{lines: [{sequence, stream, message}]}` and an `end` event.
mod live {
    use leptos::prelude::*;

    use super::Following;

    #[cfg(feature = "hydrate")]
    pub(super) fn open(
        url: &str,
        lines: RwSignal<Vec<(i32, String, String)>>,
        state: RwSignal<Following>,
        refreshed: RwSignal<u32>,
    ) {
        use wasm_bindgen::{JsCast as _, closure::Closure};

        let Ok(source) = web_sys::EventSource::new(url) else {
            state.set(Following::Ended(
                "The live log is not available right now.".to_owned(),
            ));
            return;
        };
        state.set(Following::Live);

        let on_lines = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
            move |event: web_sys::MessageEvent| {
                let Some(data) = event.data().as_string() else {
                    return;
                };
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&data) else {
                    return;
                };
                let Some(arrived) = value["lines"].as_array() else {
                    return;
                };
                lines.update(|shown| {
                    let last = shown.last().map_or(-1, |(sequence, ..)| *sequence);
                    for line in arrived {
                        let sequence = line["sequence"]
                            .as_i64()
                            .and_then(|n| i32::try_from(n).ok())
                            .unwrap_or(-1);
                        if sequence > last {
                            shown.push((
                                sequence,
                                line["stream"].as_str().unwrap_or("stdout").to_owned(),
                                line["message"].as_str().unwrap_or_default().to_owned(),
                            ));
                        }
                    }
                });
            },
        );
        let _ = source.add_event_listener_with_callback("lines", on_lines.as_ref().unchecked_ref());
        on_lines.forget();

        let ended = source.clone();
        let on_end =
            Closure::<dyn FnMut(web_sys::MessageEvent)>::new(move |_: web_sys::MessageEvent| {
                ended.close();
                state.set(Following::Stored);
                refreshed.update(|n| *n += 1);
            });
        let _ = source.add_event_listener_with_callback("end", on_end.as_ref().unchecked_ref());
        on_end.forget();

        let failed = source.clone();
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            if state.get_untracked() == Following::Live {
                state.set(Following::Ended(
                    "The live log was interrupted; reload for the latest lines.".to_owned(),
                ));
            }
            failed.close();
        });
        source.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        on_error.forget();
    }

    #[cfg(not(feature = "hydrate"))]
    pub(super) fn open(
        _url: &str,
        _lines: RwSignal<Vec<(i32, String, String)>>,
        _state: RwSignal<Following>,
        _refreshed: RwSignal<u32>,
    ) {
    }
}
