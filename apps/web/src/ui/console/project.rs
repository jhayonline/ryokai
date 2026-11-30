use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_params_map;

use super::actions::{
    BuildLine, DeployEnvironment, Picture, PreviewLine, ProjectPage, RetakePicture, RevisionLine,
    RollBackTo, load_deployments, load_project, watch_logs,
};
use super::app_state::{Freshness, StateLines, one_app};
use super::art::Art;
use super::copy_button::CopyButton;
use super::databases::DatabasesTab;
use super::deployments::DayGroups;
use super::domains::DomainsTab;
use super::kit::{EmptyState, LoadProblem, Skeleton};
use super::preview::Fallback;
use super::project_settings::SettingsTab;
use super::shell::{ConsoleSection, ConsoleShell, Status};
use crate::ui::auth::actions::FormState;

/// What a form's last submission said, as one line of text.
fn outcome(result: Option<Result<FormState, ServerFnError>>) -> Option<(bool, String)> {
    match result? {
        Ok(state) => state
            .problem("")
            .map(|problem| (false, problem))
            .or_else(|| state.notice.map(|notice| (true, notice))),
        Err(_) => Some((
            false,
            "Something went wrong on our side. Try again in a moment.".to_owned(),
        )),
    }
}

/// The project page's tabs. Each is its own address, so a link to one works.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProjectTab {
    Overview,
    Deployments,
    Logs,
    Domains,
    Databases,
    Settings,
}

impl ProjectTab {
    const ALL: [Self; 6] = [
        Self::Overview,
        Self::Deployments,
        Self::Logs,
        Self::Domains,
        Self::Databases,
        Self::Settings,
    ];

    const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Deployments => "Deployments",
            Self::Logs => "Logs",
            Self::Domains => "Domains",
            Self::Databases => "Databases",
            Self::Settings => "Settings",
        }
    }

    const fn path(self) -> &'static str {
        match self {
            Self::Overview => "",
            Self::Deployments => "/deployments",
            Self::Logs => "/logs",
            Self::Domains => "/domains",
            Self::Databases => "/databases",
            Self::Settings => "/settings",
        }
    }
}

#[component]
pub fn ProjectDetailPage(tab: ProjectTab) -> impl IntoView {
    let params = use_params_map();
    let workspace = Signal::derive(move || params.read().get("workspace").unwrap_or_default());
    let project = Signal::derive(move || params.read().get("project").unwrap_or_default());
    let deploy = ServerAction::<DeployEnvironment>::new();
    let roll_back = ServerAction::<RollBackTo>::new();
    let retake = ServerAction::<RetakePicture>::new();
    let page = Resource::new_blocking(
        move || {
            (
                workspace.get(),
                project.get(),
                deploy.version().get(),
                roll_back.version().get(),
                retake.version().get(),
            )
        },
        |(workspace, project, ..)| load_project(workspace, project),
    );
    let said = Signal::derive(move || {
        outcome(deploy.value().get())
            .or_else(|| outcome(roll_back.value().get()))
            .or_else(|| outcome(retake.value().get()))
    });

    view! {
        <ConsoleShell active=ConsoleSection::Projects>
            <div class="console__body pt-8">
                <a href=move || format!("/{}/projects", workspace.get()) class="flow-back">"← Projects"</a>
                // A transition, not a plain suspense: after Deploy, Roll back or Take a new
                // picture the page refreshes its data, and a suspense would tear the page
                // down while it does, losing the message that says what just happened.
                <Transition fallback=|| view! { <Skeleton class="h-72 w-full rounded-2xl"/> }>
                    {move || Suspend::new(async move {
                        let workspace_slug = workspace.get_untracked();
                        let found = match page.await {
                            Ok(found) => found,
                            Err(_) => return view! {
                                <Title text="Project · Ryokai"/>
                                <h1 class="sr-only">"Project"</h1>
                                <LoadProblem retry=move |()| page.refetch()/>
                            }.into_any(),
                        };
                        match found {
                            None => view! {
                                <Title text="Project · Ryokai"/>
                                <h1 class="sr-only">"Project"</h1>
                                <EmptyState
                                    title="This project is not available."
                                    text="It may belong to another workspace, or the link is mistyped."
                                    action_href=format!("/{workspace_slug}/projects")
                                    action_label="All projects"
                                />
                            }.into_any(),
                            Some(found) => view! {
                                <ProjectView workspace=workspace_slug project=found tab deploy roll_back retake said/>
                            }.into_any(),
                        }
                    })}
                </Transition>
                {(tab == ProjectTab::Settings).then(|| view! {
                    <div class="mt-8"><SettingsTab workspace project/></div>
                })}
                {(tab == ProjectTab::Domains).then(|| view! {
                    <div class="mt-8"><DomainsTab workspace project/></div>
                })}
                {(tab == ProjectTab::Databases).then(|| view! {
                    <div class="mt-8"><DatabasesTab workspace project/></div>
                })}
            </div>
        </ConsoleShell>
    }
}

#[component]
fn ProjectTabs(workspace: String, slug: String, current: ProjectTab) -> impl IntoView {
    view! {
        <nav class="tabs" aria-label="Project">
            {ProjectTab::ALL.into_iter().map(|tab| view! {
                <a
                    href=format!("/{workspace}/projects/{slug}{}", tab.path())
                    class="tabs__item"
                    aria-current=(tab == current).then_some("page")
                >
                    {tab.label()}
                </a>
            }).collect_view()}
        </nav>
    }
}

#[component]
fn ProjectView(
    workspace: String,
    project: ProjectPage,
    tab: ProjectTab,
    deploy: ServerAction<DeployEnvironment>,
    roll_back: ServerAction<RollBackTo>,
    retake: ServerAction<RetakePicture>,
    said: Signal<Option<(bool, String)>>,
) -> impl IntoView {
    let environment_id = project.environment_id.clone();
    let revisions = project.revisions.clone();
    let builds = project.builds.clone();
    let previews = project.previews.clone();
    let can_deploy = project.can_deploy;
    let slug = project.slug.clone();

    let title = if tab == ProjectTab::Overview {
        format!("{} · Ryokai", project.name)
    } else {
        format!("{} · {} · Ryokai", tab.label(), project.name)
    };

    view! {
        <Title text=title/>
        <ProjectHeader workspace=workspace.clone() project deploy retake/>

        {move || said.get().map(|(fine, text)| view! {
            <p
                class=if fine { "mt-4 text-base text-ink-soft" } else { "alert alert--fail mt-4" }
                role=if fine { "status" } else { "alert" }
            >
                {text}
            </p>
        })}

        <ProjectTabs workspace=workspace.clone() slug=slug.clone() current=tab/>

        {match tab {
            ProjectTab::Overview => view! {
                <Previews previews/>
                <div class="grid gap-8 xl:grid-cols-2">
                    <section class="min-w-0">
                        <div class="section-head">
                            <h2>"Recent builds"</h2>
                            <a href=format!("/{workspace}/projects/{slug}/deployments") class="section-head__link">"All of them"</a>
                        </div>
                        <RecentBuilds workspace=workspace.clone() builds/>
                    </section>
                    <section class="min-w-0">
                        <div class="section-head">
                            <h2>"Revisions"</h2>
                        </div>
                        <Revisions
                            workspace=workspace.clone()
                            environment_id=environment_id.clone()
                            revisions
                            can_deploy
                            roll_back
                        />
                    </section>
                </div>
            }.into_any(),
            ProjectTab::Deployments => view! { <ProjectDeployments workspace slug/> }.into_any(),
            ProjectTab::Logs => view! {
                <section class="panel">
                    <h3 class="text-[1.0625rem] font-semibold">"Runtime logs"</h3>
                    <p class="mt-1 max-w-[62ch] text-ink-soft">
                        "A live tail of every instance serving the current revision."
                    </p>
                    <LiveLogs workspace environment_id/>
                </section>
            }.into_any(),
            // Rendered by the page itself, below, so its forms keep their state while
            // the header above refreshes.
            ProjectTab::Settings | ProjectTab::Databases | ProjectTab::Domains => ().into_any(),
        }}
    }
}

/// One preview per open pull request, each at its own address.
#[component]
fn Previews(previews: Vec<PreviewLine>) -> impl IntoView {
    if previews.is_empty() {
        return view! {
            <p class="mb-8 text-sm text-ink-faint">
                "Open a pull request and it gets its own preview, at its own address, rebuilt on every push to it and removed when it is merged or closed."
            </p>
        }
        .into_any();
    }
    view! {
        <section class="mb-10 min-w-0">
            <div class="section-head"><h3>"Previews"</h3></div>
            <ul class="row-list">
                {previews.into_iter().map(|preview| view! {
                    <li class="row flex-wrap">
                        <span class="w-14 shrink-0 font-mono font-semibold text-ink">
                            {match preview.pull_request_url {
                                Some(href) => view! { <a href=href target="_blank" rel="noopener" class="hover:underline">{preview.pull_request.clone()}</a> }.into_any(),
                                None => view! { <span>{preview.pull_request.clone()}</span> }.into_any(),
                            }}
                        </span>
                        <span class="w-32 shrink-0"><Status status=preview.status/></span>
                        <span class="min-w-0 flex-1">
                            <code class="block truncate font-mono text-sm text-ink">{preview.branch}</code>
                            {preview.last.map(|(what, when)| view! {
                                <span class="block truncate text-sm text-ink-faint">{format!("{what} · {when}")}</span>
                            })}
                        </span>
                        {preview.url.map(|url| view! {
                            <a href=url target="_blank" rel="noopener" class="text-sm underline decoration-rule hover:decoration-ink">"Visit preview"</a>
                        })}
                    </li>
                }).collect_view()}
            </ul>
        </section>
    }
    .into_any()
}

/// Every deployment of this one project, grouped by day.
#[component]
fn ProjectDeployments(workspace: String, slug: String) -> impl IntoView {
    let rows = Resource::new_blocking(
        {
            let (workspace, slug) = (workspace.clone(), slug.clone());
            move || (workspace.clone(), slug.clone())
        },
        |(workspace, slug)| load_deployments(workspace, Some(slug), None),
    );
    view! {
        <Suspense fallback=|| view! { <Skeleton class="h-48 w-full rounded-xl"/> }>
            {move || {
                let workspace = workspace.clone();
                Suspend::new(async move {
                    match rows.await.ok().flatten() {
                        Some(page) if !page.rows.is_empty() => view! {
                            <DayGroups workspace rows=page.rows/>
                        }.into_any(),
                        _ => view! {
                            <EmptyState
                                compact=true
                                art=Art::Deploy
                                title="No deployments yet"
                                text="Deploy above, or push to the branch, and each build appears here."
                            />
                        }.into_any(),
                    }
                })
            }}
        </Suspense>
    }
}

/// The card at the top: what is live and what happened to its latest deploy, what to
/// do, then a picture of the site and where it comes from.
#[component]
fn ProjectHeader(
    workspace: String,
    project: ProjectPage,
    deploy: ServerAction<DeployEnvironment>,
    retake: ServerAction<RetakePicture>,
) -> impl IntoView {
    let ProjectPage {
        name,
        slug,
        repository,
        branch,
        region,
        environment_id,
        state,
        url,
        published,
        picture,
        can_deploy,
        ..
    } = project;
    let picture_note = match &picture {
        Picture::Pending => Some("Taking a picture of the site…".to_owned()),
        Picture::Captured {
            newer_on_its_way: true,
            ..
        } => Some("Taking a fresh picture…".to_owned()),
        Picture::Failed { reason } => Some(format!("No picture yet. {reason}.")),
        _ => None,
    };
    let has_url = url.is_some();
    let retake_env = environment_id.clone();
    let retake_ws = workspace.clone();
    let settings_href = format!("/{workspace}/projects/{slug}/settings");

    let picture_url = url.clone().filter(|_| state.0.visitable);
    let app = one_app(workspace.clone(), state);
    let (lines_workspace, address, visit) = (workspace.clone(), url.clone(), url);

    view! {
        <div class="plate bg-paper">
            <div class="p-5 md:p-6">
                <h1 class="truncate text-2xl font-semibold">{name.clone()}</h1>
                {match address {
                    Some(address) => view! {
                        <div class="mt-2 flex min-w-0 items-center gap-2">
                            {
                                let address = address.clone();
                                move || {
                                    let shown = address.trim_start_matches("https://").to_owned();
                                    if app.value.with(|(app, _)| app.visitable) {
                                        view! {
                                            <a
                                                href=address.clone()
                                                target="_blank"
                                                rel="noopener"
                                                class="truncate font-mono text-[0.9375rem] text-ink-soft underline decoration-rule hover:text-ink hover:decoration-ink"
                                            >
                                                {shown}
                                            </a>
                                        }.into_any()
                                    } else {
                                        view! { <span class="truncate font-mono text-[0.9375rem] text-ink-faint">{shown}</span> }.into_any()
                                    }
                                }
                            }
                            <CopyButton text=address.clone() label="Copy the address"/>
                        </div>
                    }.into_any(),
                    None => view! {
                        <p class="mt-2 text-[0.9375rem] text-ink-faint">
                            "No address yet. It appears once the first deploy goes live."
                        </p>
                    }.into_any(),
                }}

                <div class="state-panel">
                    {move || {
                        let app = app.value.with(|(app, _)| app.clone());
                        view! {
                            <StateLines live=app.live latest=app.latest workspace=lines_workspace.clone()/>
                            {app.problem.map(|problem| view! { <p class="state-panel__text">{problem.text}</p> })}
                        }
                    }}
                    <Freshness state=app updated=Signal::derive(move || app.value.with(|(_, updated)| updated.clone()))/>
                </div>

                <div class="mt-5 flex flex-wrap items-center gap-3">
                    {move || {
                        let app = app.value.with(|(app, _)| app.clone());
                        let visit = visit.clone().filter(|_| app.visitable);
                        // What to do is the main action only when there is nothing to visit.
                        let action_class = if visit.is_some() { "btn btn--ghost" } else { "btn btn--solid" };
                        // This page is where that one leads.
                        let action = app
                            .problem
                            .and_then(|problem| problem.action)
                            .filter(|(label, _)| label != "Open project");
                        view! {
                            {visit.map(|address| view! {
                                <a href=address target="_blank" rel="noopener" class="btn btn--solid">"Visit site"</a>
                            })}
                            {action.map(|(label, href)| view! { <a href=href class=action_class>{label}</a> })}
                        }
                    }}
                    {can_deploy.then(|| view! {
                        <ActionForm action=deploy attr:class="inline">
                            <input type="hidden" name="workspace" value=workspace.clone()/>
                            <input type="hidden" name="environment_id" value=environment_id.clone()/>
                            <button type="submit" class="btn btn--ghost" disabled=move || deploy.pending().get()>
                                {move || if deploy.pending().get() { "Deploying…" } else { "Deploy" }}
                            </button>
                        </ActionForm>
                    })}
                    <a href=settings_href class="btn btn--ghost">"Settings"</a>
                </div>
            </div>

            <div class="flex flex-col gap-5 border-t border-rule p-5 sm:flex-row md:p-6">
                <div class="w-full shrink-0 sm:w-56">
                    <SitePicture name=name.clone() url=picture_url picture/>
                    {picture_note.map(|note| view! {
                        <p class="mt-2 text-[0.8125rem] text-ink-faint" role="status">{note}</p>
                    })}
                    {(can_deploy && has_url).then(|| view! {
                        <ActionForm action=retake attr:class="mt-1">
                            <input type="hidden" name="workspace" value=retake_ws/>
                            <input type="hidden" name="environment_id" value=retake_env/>
                            <button type="submit" class="py-1 text-[0.8125rem] text-ink-faint underline decoration-rule hover:text-ink">
                                "Take a new picture"
                            </button>
                        </ActionForm>
                    })}
                </div>
                <dl class="min-w-0 flex-1 space-y-1.5 text-[0.9375rem] text-ink-soft">
                    <div>
                        <dt class="sr-only">"Source"</dt>
                        <dd>
                            {match repository {
                                Some(repository) => view! {
                                    "Deploys from "<b class="font-semibold text-ink">"GitHub"</b>
                                    " · "
                                    <a
                                        href=format!("https://github.com/{repository}")
                                        target="_blank"
                                        rel="noopener"
                                        class="break-words font-mono text-[0.875rem] underline decoration-rule hover:decoration-ink"
                                    >
                                        {repository.clone()}
                                    </a>
                                    " · "
                                    <span class="font-mono text-[0.875rem]">{branch}</span>
                                }.into_any(),
                                None => view! { "No repository connected" }.into_any(),
                            }}
                        </dd>
                    </div>
                    <div>
                        <dt class="sr-only">"Published"</dt>
                        <dd>
                            {match published {
                                Some(when) => view! {
                                    "Last went live "<b class="font-semibold text-ink">{when}</b>
                                }.into_any(),
                                None => view! { "Not published yet" }.into_any(),
                            }}
                            {format!(" · {region}")}
                        </dd>
                    </div>
                </dl>
            </div>
        </div>
    }
}

/// The picture of the site, or a calm stand-in of the same size: the project's
/// initial on a colour taken from its name, so each project is still recognisable.
#[component]
fn SitePicture(name: String, url: Option<String>, picture: Picture) -> impl IntoView {
    let frame = "relative block aspect-[16/10] w-full overflow-hidden rounded-lg border border-rule bg-paper-sunk";
    let body = match picture {
        Picture::Captured { src, .. } => view! {
            <img
                src=src
                alt=format!("The first screen of {name}")
                width="640"
                height="400"
                decoding="async"
                class="h-full w-full object-cover object-top"
            />
        }
        .into_any(),
        _ => view! { <Fallback name/> }.into_any(),
    };
    match url {
        Some(address) => view! {
            <a href=address target="_blank" rel="noopener" class=frame aria-label="Open the site">
                {body}
            </a>
        }
        .into_any(),
        None => view! { <div class=frame>{body}</div> }.into_any(),
    }
}

#[component]
fn Revisions(
    workspace: String,
    environment_id: String,
    revisions: Vec<RevisionLine>,
    can_deploy: bool,
    roll_back: ServerAction<RollBackTo>,
) -> impl IntoView {
    if revisions.is_empty() {
        return view! {
            <div class="mt-4">
                <EmptyState
                    compact=true
                    art=Art::Projects
                    title="No revisions yet"
                    text="Each successful build becomes one, and you can roll back to any of them without rebuilding."
                />
            </div>
        }
        .into_any();
    }
    let choose_variables = can_deploy
        && revisions
            .iter()
            .any(|revision| revision.variables_changed && !revision.action.is_empty());
    view! {
        {choose_variables.then(|| view! {
            <p class="mt-4 max-w-prose text-sm text-ink-soft">
                "Your variables have changed since some of these were released. Old variables can include passwords and keys you have replaced, even ones replaced because they leaked. Use them only if a change to your variables is what went wrong."
            </p>
        })}
        <ul class="mt-4 divide-y divide-rule border-t border-rule">
            {revisions.into_iter().map(|revision| {
                let workspace = workspace.clone();
                let environment_id = environment_id.clone();
                view! {
                    <li class="flex flex-wrap items-baseline gap-x-6 gap-y-1 py-3">
                        <span class="min-w-[7rem] text-base tabular-nums">
                            {format!("revision {}", revision.version)}
                            {(!revision.state.is_empty()).then(|| {
                                let tone = if revision.state == "serving" { "text-cedi" } else { "text-ink-soft" };
                                view! { <span class=format!("ml-2 text-sm {tone}")>{revision.state.clone()}</span> }
                            })}
                        </span>
                        <span class="min-w-[14rem] flex-1 font-mono text-sm text-ink-faint">{revision.source}</span>
                        {(can_deploy && !revision.action.is_empty()).then(|| {
                            let action = revision.action;
                            let choices = if revision.variables_changed {
                                vec![
                                    ("current", format!("{action} with current variables")),
                                    ("original", format!("{action} with its old variables")),
                                ]
                            } else {
                                vec![("current", action)]
                            };
                            choices.into_iter().map(|(variables, label)| view! {
                                <RollBackButton
                                    workspace=workspace.clone()
                                    environment_id=environment_id.clone()
                                    revision_id=revision.id.clone()
                                    variables
                                    label
                                    roll_back
                                />
                            }).collect_view()
                        })}
                    </li>
                }
            }).collect_view()}
        </ul>
    }
    .into_any()
}

/// Rolls back to a revision with one choice of variables, `current` or `original`.
#[component]
fn RollBackButton(
    workspace: String,
    environment_id: String,
    revision_id: String,
    variables: &'static str,
    label: String,
    roll_back: ServerAction<RollBackTo>,
) -> impl IntoView {
    view! {
        <ActionForm action=roll_back attr:class="inline">
            <input type="hidden" name="workspace" value=workspace/>
            <input type="hidden" name="environment_id" value=environment_id/>
            <input type="hidden" name="revision_id" value=revision_id/>
            <input type="hidden" name="variables" value=variables/>
            <button type="submit" class="text-base text-ink-soft underline decoration-rule hover:text-ink">
                {label}
            </button>
        </ActionForm>
    }
}

#[component]
fn RecentBuilds(workspace: String, builds: Vec<BuildLine>) -> impl IntoView {
    if builds.is_empty() {
        return view! {
            <div class="mt-4">
                <EmptyState
                    compact=true
                    art=Art::Deploy
                    title="Nothing has been built yet"
                    text="Deploy above, or push to the branch, and the build appears here."
                />
            </div>
        }
        .into_any();
    }
    view! {
        <ul class="mt-4 divide-y divide-rule border-t border-rule">
            {builds.into_iter().map(|build| view! {
                <li class="py-3">
                    <a
                        href=format!("/{workspace}/deployments/{}", build.id)
                        class="flex flex-wrap items-baseline gap-x-5 gap-y-1 hover:text-cedi"
                    >
                        <Status status=build.status framework=build.framework/>
                        <span class="font-mono text-sm text-ink-faint">{build.source}</span>
                        <span class="min-w-0 flex-1 truncate text-sm text-ink-soft">{build.message}</span>
                        <span class="text-sm text-ink-faint">{build.when}</span>
                    </a>
                </li>
            }).collect_view()}
        </ul>
    }
    .into_any()
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Watching {
    Idle,
    Connecting,
    Live,
    Ended(String),
}

/// The environment's runtime logs, streamed from `relay` while the page is open.
#[component]
fn LiveLogs(workspace: String, environment_id: String) -> impl IntoView {
    let lines = RwSignal::new(Vec::<String>::new());
    let state = RwSignal::new(Watching::Idle);
    let start = move |_| {
        state.set(Watching::Connecting);
        lines.set(Vec::new());
        let (workspace, environment_id) = (workspace.clone(), environment_id.clone());
        leptos::task::spawn_local(async move {
            match watch_logs(workspace, environment_id).await {
                Ok(Some(url)) => stream::open(&url, lines, state),
                _ => state.set(Watching::Ended(
                    "Logs are not available right now.".to_owned(),
                )),
            }
        });
    };

    view! {
        <div class="mt-4">
            <div class="flex flex-wrap items-center gap-4">
                <button
                    type="button"
                    on:click=start
                    disabled=move || matches!(state.get(), Watching::Connecting | Watching::Live)
                    class="border border-ink px-4 py-2 text-base transition-colors hover:bg-ink hover:text-paper disabled:opacity-50"
                >
                    {move || match state.get() {
                        Watching::Idle => "Start watching",
                        Watching::Connecting => "Connecting…",
                        Watching::Live => "Watching",
                        Watching::Ended(_) => "Watch again",
                    }}
                </button>
                {move || match state.get() {
                    Watching::Ended(reason) => Some(view! { <span class="text-sm text-ink-faint" role="status">{reason}</span> }),
                    _ => None,
                }}
            </div>
            {move || (!lines.get().is_empty() || state.get() == Watching::Live).then(|| view! {
                <pre class="mt-4 max-h-96 overflow-auto rounded-lg bg-ink p-4 font-mono text-[0.8125rem] leading-relaxed text-paper" aria-live="polite">
                    {move || {
                        let shown = lines.get();
                        if shown.is_empty() { "Waiting for output…".to_owned() } else { shown.join("\n") }
                    }}
                </pre>
            })}
        </div>
    }
}

/// The browser side of a log stream: an `EventSource` on `relay`.
mod stream {
    use leptos::prelude::*;

    use super::Watching;

    /// Most recent lines kept on screen.
    #[cfg_attr(not(feature = "hydrate"), allow(dead_code))]
    const KEEP: usize = 500;

    #[cfg(feature = "hydrate")]
    pub(super) fn open(url: &str, lines: RwSignal<Vec<String>>, state: RwSignal<Watching>) {
        use wasm_bindgen::{JsCast as _, closure::Closure};

        let Ok(source) = web_sys::EventSource::new(url) else {
            state.set(Watching::Ended(
                "Logs are not available right now.".to_owned(),
            ));
            return;
        };
        state.set(Watching::Live);

        let on_line = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
            move |event: web_sys::MessageEvent| {
                let Some(data) = event.data().as_string() else {
                    return;
                };
                let Ok(value) = serde_json::from_str::<serde_json::Value>(&data) else {
                    return;
                };
                let text = format!(
                    "{}  {}",
                    value["pod"].as_str().unwrap_or_default(),
                    value["message"].as_str().unwrap_or_default()
                );
                lines.update(|shown| {
                    shown.push(text);
                    if shown.len() > KEEP {
                        shown.remove(0);
                    }
                });
            },
        );
        let _ = source.add_event_listener_with_callback("line", on_line.as_ref().unchecked_ref());
        on_line.forget();

        let ended = source.clone();
        let on_end = Closure::<dyn FnMut(web_sys::MessageEvent)>::new(
            move |event: web_sys::MessageEvent| {
                let reason = event
                    .data()
                    .as_string()
                    .and_then(|data| serde_json::from_str::<serde_json::Value>(&data).ok())
                    .and_then(|value| value["reason"].as_str().map(str::to_owned))
                    .unwrap_or_else(|| "The stream ended.".to_owned());
                state.set(Watching::Ended(capitalised(&reason)));
                ended.close();
            },
        );
        let _ = source.add_event_listener_with_callback("end", on_end.as_ref().unchecked_ref());
        on_end.forget();

        let failed = source.clone();
        let on_error = Closure::<dyn FnMut(web_sys::Event)>::new(move |_: web_sys::Event| {
            if state.get_untracked() == Watching::Live {
                state.set(Watching::Ended(
                    "The log stream was interrupted.".to_owned(),
                ));
            }
            failed.close();
        });
        source.set_onerror(Some(on_error.as_ref().unchecked_ref()));
        on_error.forget();
    }

    #[cfg(feature = "hydrate")]
    fn capitalised(text: &str) -> String {
        let mut chars = text.chars();
        let sentence = chars.next().map_or_else(String::new, |first| {
            first.to_uppercase().collect::<String>() + chars.as_str()
        });
        if sentence.ends_with('.') {
            sentence
        } else {
            sentence + "."
        }
    }

    #[cfg(not(feature = "hydrate"))]
    pub(super) fn open(_url: &str, _lines: RwSignal<Vec<String>>, _state: RwSignal<Watching>) {}
}
