//! The workspace's home: what is live, what happened, and what to do next.

use leptos::prelude::*;
use leptos_meta::Title;

use super::actions::{ChecklistStep, DeploymentListRow, OverviewView, load_overview};
use super::app_state::{AppState, AppStates, Freshness, Happened, StateLines, all_apps};
use super::art::Art;
use super::kit::{EmptyState, LoadProblem, Skeleton};
use super::shell::{ConsoleSection, ConsoleShell, workspace_slug};
use crate::hero::Globe;

/// How many apps are listed here. All of them are on the Projects page, and every one
/// that needs attention is always listed.
const SHOWN: usize = 8;

#[component]
pub fn OverviewPage() -> impl IntoView {
    let slug = workspace_slug();
    let overview = Resource::new_blocking(move || slug.get(), load_overview);

    view! {
        <Title text="Overview · Ryokai"/>
        <ConsoleShell active=ConsoleSection::Overview>
            <div class="console__body pt-8">
                <Suspense fallback=|| view! { <OverviewLoading/> }>
                    {move || Suspend::new(async move {
                        let slug = slug.get_untracked();
                        match overview.await {
                            Err(_) => view! {
                                <h1 class="sr-only">"Overview"</h1>
                                <LoadProblem retry=move |()| overview.refetch()/>
                            }.into_any(),
                            Ok(None) => view! {
                                <h1 class="sr-only">"Overview"</h1>
                                <p class="text-ink-soft">"This workspace is not available."</p>
                            }.into_any(),
                            Ok(Some(overview)) => view! { <Overview workspace=slug overview/> }.into_any(),
                        }
                    })}
                </Suspense>
            </div>
        </ConsoleShell>
    }
}

#[component]
fn Overview(workspace: String, overview: OverviewView) -> impl IntoView {
    let OverviewView {
        greeting,
        states,
        checklist,
        recent,
    } = overview;
    let to = |path: &str| format!("/{workspace}{path}");
    let columns = if checklist.is_empty() {
        "mt-12"
    } else {
        "mt-12 grid gap-8 xl:grid-cols-[minmax(0,1fr)_20rem]"
    };

    view! {
        <section class="overview-hero mb-8">
            <div class="relative z-[1] min-w-0 flex-1">
                <p class="overview-hero__greeting">{greeting}</p>
                <p class="overview-hero__summary">"Hosted in Accra."</p>
            </div>
            <div class="overview-hero__globe" aria-hidden="true"><Globe compact=true/></div>
        </section>

        {if states.apps.is_empty() {
            view! {
                <div class="board__head">
                    <h1 class="board__summary">"Nothing is online yet"</h1>
                </div>
                <EmptyState
                    art=Art::Projects
                    title="No projects yet"
                    text="A project is one repository. Connect it and its first deploy starts straight away."
                    action_href=to("/new")
                    action_label="Add your first project"
                />
            }.into_any()
        } else {
            view! { <Board workspace=workspace.clone() states/> }.into_any()
        }}

        <div class=columns>
            <section class="min-w-0">
                <div class="section-head">
                    <h2>"Recent deployments"</h2>
                    <a href=to("/deployments") class="section-head__link">"All deployments"</a>
                </div>
                {if recent.is_empty() {
                    view! {
                        <EmptyState
                            compact=true
                            art=Art::Deploy
                            title="No deployments yet"
                            text="Every deploy, from a push or from the Deploy button, is listed here as it happens."
                        />
                    }.into_any()
                } else {
                    view! {
                        <ul class="row-list">
                            {recent.into_iter().map(|row| view! { <RecentRow workspace=workspace.clone() row/> }).collect_view()}
                        </ul>
                    }.into_any()
                }}
            </section>
            {(!checklist.is_empty()).then(|| view! { <Checklist steps=checklist/> })}
        </div>
    }
}

/// Whether the apps are working, what needs doing, then each of them.
#[component]
fn Board(workspace: String, states: AppStates) -> impl IntoView {
    let board = all_apps(workspace.clone(), states);
    let (attention_workspace, list_workspace) = (workspace.clone(), workspace);

    view! {
        <div class="board__head">
            <div class="min-w-0">
                <h1 class="board__summary">{move || board.value.with(|states| states.summary.clone())}</h1>
                <p class="board__counts">{move || board.value.with(|states| states.counts.clone())}</p>
            </div>
            <Freshness state=board updated=Signal::derive(move || board.value.with(|states| states.updated.clone()))/>
        </div>

        {move || {
            let mut apps: Vec<_> = board
                .value
                .with(|states| states.apps.clone())
                .into_iter()
                .filter_map(|app| app.problem.map(|problem| (app.name, app.project, problem)))
                .collect();
            // Those just as serious stay in order of name.
            apps.sort_by_key(|(_, _, problem)| problem.rank);
            let workspace = attention_workspace.clone();
            (!apps.is_empty()).then(|| view! {
                <section class="mt-6" aria-labelledby="needs-attention">
                    <h2 id="needs-attention" class="sr-only">"Needs attention"</h2>
                    <ul class="attention">
                        {apps.into_iter().map(|(name, project, problem)| {
                            let about = format!(": {name}");
                            view! {
                                <li class="attention__item">
                                    <div class="min-w-0">
                                        <h3 class="attention__title">
                                            <a href=format!("/{workspace}/projects/{project}")>{name}</a>
                                            <span class=format!("attention__what attention__what--{}", problem.tone)>{problem.title}</span>
                                        </h3>
                                        <p class="attention__text">{problem.text}</p>
                                    </div>
                                    {problem.action.map(|(label, href)| view! {
                                        <a href=href class="btn btn--ghost attention__action">
                                            {label}<span class="sr-only">{about}</span>
                                        </a>
                                    })}
                                </li>
                            }
                        }).collect_view()}
                    </ul>
                </section>
            })
        }}

        <section class="mt-10">
            <div class="section-head">
                <h2>"Apps"</h2>
                {
                    let workspace = list_workspace.clone();
                    move || {
                        let count = board.value.with(|states| states.apps.len());
                        let label = if count > SHOWN {
                            format!("All {count} projects")
                        } else {
                            "Projects".to_owned()
                        };
                        view! { <a href=format!("/{workspace}/projects") class="section-head__link">{label}</a> }
                    }
                }
            </div>
            <div class="app-rows__head" aria-hidden="true">
                <span>"App"</span><span>"Live version"</span><span>"Latest deploy"</span>
            </div>
            <ul class="row-list app-rows">
                {move || {
                    let workspace = list_workspace.clone();
                    board
                        .value
                        .with(|states| states.apps.clone())
                        .into_iter()
                        .take(SHOWN)
                        .map(|app| view! { <AppRow workspace=workspace.clone() app/> })
                        .collect_view()
                }}
            </ul>
        </section>
    }
}

#[component]
fn AppRow(workspace: String, app: AppState) -> impl IntoView {
    view! {
        <li>
            <a href=format!("/{workspace}/projects/{}", app.project) class="app-row">
                <span class="app-row__name">{app.name}</span>
                <StateLines live=app.live latest=app.latest/>
            </a>
        </li>
    }
}

#[component]
fn RecentRow(workspace: String, row: DeploymentListRow) -> impl IntoView {
    view! {
        <li>
            <a href=format!("/{workspace}/deployments/{}", row.id) class="row recent-row">
                <span class="recent-row__status"><Happened happened=row.happened/></span>
                <span class="min-w-0 flex-1">
                    <span class="clip block font-semibold text-ink">{row.project}</span>
                    <span class="clip clip--two text-[0.875rem] text-ink-soft">
                        <code class="font-mono text-[0.8125rem] text-ink-faint">{row.source}</code>
                        {(!row.message.is_empty()).then(|| format!("  {}", row.message))}
                    </span>
                </span>
                <span class="shrink-0 text-[0.875rem] text-ink-faint">{row.when}</span>
            </a>
        </li>
    }
}

/// The steps from a new workspace to a working one, ticked from what has happened.
#[component]
fn Checklist(steps: Vec<ChecklistStep>) -> impl IntoView {
    let needed = || steps.iter().filter(|step| !step.optional);
    let done = needed().filter(|step| step.done).count();
    let total = needed().count();
    view! {
        <section class="checklist">
            <h2 class="text-[1.0625rem] font-semibold">"Getting started"</h2>
            <p class="mt-1 text-[0.875rem] text-ink-faint">{format!("{done} of {total} done")}</p>
            <div class="checklist__bar" aria-hidden="true">
                <span style=format!("width: {}%", done * 100 / total.max(1))></span>
            </div>
            <ol class="mt-4 flex flex-col gap-1">
                {steps.into_iter().map(|step| {
                    let class = if step.done { "checklist__step checklist__step--done" } else { "checklist__step" };
                    view! {
                        <li>
                            <a href=step.href class=class>
                                <span class="checklist__tick" aria-hidden="true">
                                    {step.done.then(|| view! {
                                        <svg viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="m4 8.5 2.5 2.5L12 5.5"/></svg>
                                    })}
                                </span>
                                <span>{step.label}</span>
                                {step.optional.then(|| view! {
                                    <span class="ml-auto text-[0.8125rem] text-ink-faint">"Optional"</span>
                                })}
                                <span class="sr-only">{if step.done { "(done)" } else { "(to do)" }}</span>
                            </a>
                        </li>
                    }
                }).collect_view()}
            </ol>
        </section>
    }
}

#[component]
fn OverviewLoading() -> impl IntoView {
    view! {
        <Skeleton class="mb-8 h-36 w-full rounded-2xl"/>
        <Skeleton class="h-9 w-72 max-w-full"/>
        <Skeleton class="mt-3 h-5 w-48"/>
        <div class="mt-10 flex flex-col gap-2">
            {(0..3).map(|_| view! { <Skeleton class="h-20 w-full rounded-xl"/> }).collect_view()}
        </div>
    }
}
