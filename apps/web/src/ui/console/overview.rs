//! The workspace's home: what is live, what happened, and what to do next.

use leptos::prelude::*;

use super::actions::{ChecklistStep, DeploymentListRow, OverviewView, load_overview};
use super::art::Art;
use super::kit::{EmptyState, Skeleton, StatTile};
use super::projects::ProjectCard;
use super::shell::{ConsoleSection, ConsoleShell, Status, workspace_slug};
use crate::hero::Globe;

#[component]
pub fn OverviewPage() -> impl IntoView {
    let slug = workspace_slug();
    let overview = Resource::new_blocking(move || slug.get(), load_overview);

    view! {
        <ConsoleShell active=ConsoleSection::Overview>
            <div class="console__body pt-8">
                <Suspense fallback=|| view! { <OverviewLoading/> }>
                    {move || Suspend::new(async move {
                        let slug = slug.get_untracked();
                        match overview.await.ok().flatten() {
                            None => view! {
                                <p class="text-ink-soft">"This workspace is not available."</p>
                            }.into_any(),
                            Some(overview) => view! { <Overview workspace=slug overview/> }.into_any(),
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
        projects,
        live,
        deploys_this_week,
        failed_this_week,
        checklist,
        recent,
        cards,
    } = overview;
    let summary = match (projects, live) {
        (0, _) => {
            "Nothing is online yet. Connect a repository and its first deploy starts straight away."
                .to_owned()
        }
        (_, 0) => {
            "Nothing is live yet. Your projects appear here as soon as their first deploy finishes."
                .to_owned()
        }
        (_, 1) => "One site is live, served from Accra.".to_owned(),
        (_, n) => format!("{n} sites are live, served from Accra."),
    };
    let to = |path: &str| format!("/{workspace}{path}");
    let columns = if checklist.is_empty() {
        "mt-10"
    } else {
        "mt-10 grid gap-8 xl:grid-cols-[minmax(0,1fr)_20rem]"
    };
    let live_tone = if live > 0 { "cedi" } else { "" };
    let failed_tone = if failed_this_week > 0 { "fail" } else { "" };

    view! {
        <section class="overview-hero">
            <div class="relative z-[1] min-w-0 flex-1">
                <h2 class="overview-hero__greeting">{greeting}</h2>
                <p class="overview-hero__summary">{summary}</p>
            </div>
            <div class="overview-hero__globe" aria-hidden="true"><Globe compact=true/></div>
        </section>

        <div class="mt-5 grid grid-cols-2 gap-4 lg:grid-cols-4">
            <StatTile label="Projects" value=projects.to_string() href=to("/projects")/>
            <StatTile label="Live sites" value=live.to_string() href=to("/projects") tone=live_tone/>
            <StatTile label="Deploys this week" value=deploys_this_week.to_string() href=to("/deployments")/>
            <StatTile
                label="Failed this week"
                value=failed_this_week.to_string()
                href=to("/deployments")
                tone=failed_tone
                note=if failed_this_week == 0 { "Nothing has broken".to_owned() } else { "Open the deployments to see why".to_owned() }
            />
        </div>

        <div class=columns>
            <section class="min-w-0">
                <div class="section-head">
                    <h3>"Recent deployments"</h3>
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

        <section class="mt-10">
            <div class="section-head">
                <h3>"Projects"</h3>
                <a href=to("/projects") class="section-head__link">"All projects"</a>
            </div>
            {if cards.is_empty() {
                view! {
                    <EmptyState
                        art=Art::Projects
                        title="No projects yet"
                        text="A project is one repository. Connect it and every push builds, deploys, and gets its own address."
                        action_href=to("/new")
                        action_label="Add your first project"
                    />
                }.into_any()
            } else {
                view! {
                    <div class="project-grid">
                        {cards.into_iter().map(|project| view! { <ProjectCard workspace=workspace.clone() project/> }).collect_view()}
                    </div>
                }.into_any()
            }}
        </section>
    }
}

#[component]
fn RecentRow(workspace: String, row: DeploymentListRow) -> impl IntoView {
    view! {
        <li>
            <a href=format!("/{workspace}/deployments/{}", row.id) class="row">
                <span class="w-24 shrink-0"><Status status=row.status/></span>
                <span class="min-w-0 flex-1">
                    <span class="block truncate font-semibold text-ink">{row.project}</span>
                    <span class="block truncate text-[0.875rem] text-ink-soft">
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
    let done = steps.iter().filter(|step| step.done).count();
    let total = steps.len();
    view! {
        <section class="checklist">
            <h3 class="text-[1.0625rem] font-semibold">"Getting started"</h3>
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
        <Skeleton class="h-44 w-full rounded-2xl"/>
        <div class="mt-5 grid grid-cols-2 gap-4 lg:grid-cols-4">
            {(0..4).map(|_| view! { <Skeleton class="h-28 w-full rounded-xl"/> }).collect_view()}
        </div>
    }
}
