use leptos::prelude::*;
use leptos_router::{components::Redirect, hooks::use_query_map};

use super::actions::{
    ConnectRepository, GithubState, ProjectLine, RepositoryLine, home_path, load_new_project,
    load_projects,
};
use super::preview::Fallback;
use super::shell::{ConsolePage, ConsoleSection, ConsoleShell, workspace_slug};

/// `/dashboard` is not a page of its own: it sends the viewer to their first
/// workspace, or to the page for someone with none.
///
/// The page guard does this for a request that reaches the server. This covers the
/// same address reached by navigation inside the browser, such as after signing in,
/// which the guard never sees. Without it the overview rendered with no workspace.
#[component]
pub fn DashboardPage() -> impl IntoView {
    let home = Resource::new_blocking(|| (), |()| home_path());

    view! {
        <Suspense>
            {move || Suspend::new(async move {
                let path = home
                    .await
                    .unwrap_or_else(|_| "/sign-in?next=%2Fdashboard".to_owned());
                view! { <Redirect path=path/> }
            })}
        </Suspense>
    }
}

#[component]
pub fn WorkspaceOverviewPage() -> impl IntoView {
    let slug = workspace_slug();
    let projects = Resource::new_blocking(move || slug.get(), load_projects);

    view! {
        <ConsoleShell active=ConsoleSection::Projects>
            <Suspense>
                {move || Suspend::new(async move {
                    let projects = projects.await.ok().flatten().unwrap_or_default();
                    let slug = slug.get_untracked();
                    let count = match projects.len() {
                        1 => "1 project".to_owned(),
                        n => format!("{n} projects"),
                    };
                    let new_project = format!("/{slug}/new");
                    view! {
                        <div class="console__bar">
                            <h1 class="text-[1.0625rem] font-semibold">"Projects"</h1>
                            <span class="text-[0.875rem] text-ink-faint">{count}</span>
                            <a href=new_project.clone() class="btn btn--solid ml-auto h-9">
                                "Add new project"
                            </a>
                        </div>

                        <div class="console__body">
                            <div class="max-w-6xl">
                                {if projects.is_empty() {
                                    view! { <EmptyProjects href=new_project/> }.into_any()
                                } else {
                                    view! {
                                        <div class="row-list">
                                            {projects.into_iter().map(|project| view! {
                                                <ProjectRow workspace=slug.clone() project/>
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                }}
                            </div>
                        </div>
                    }
                })}
            </Suspense>
        </ConsoleShell>
    }
}

#[component]
fn EmptyProjects(href: String) -> impl IntoView {
    view! {
        <div class="plate bg-paper p-8">
            <h2 class="text-lg">"No projects yet"</h2>
            <p class="mt-2 max-w-[56ch] text-base leading-relaxed text-ink-soft">
                "A project is one repository. Connect it and every push builds, deploys, and gets its own address."
            </p>
            <a href=href class="btn btn--solid mt-6">"Add your first project"</a>
        </div>
    }
}

#[component]
fn SearchGlyph() -> impl IntoView {
    view! {
        <svg
            viewBox="0 0 16 16"
            aria-hidden="true"
            class="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-ink-faint"
            fill="none"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linecap="round"
        >
            <circle cx="7" cy="7" r="4.5"/>
            <path d="m10.5 10.5 3 3"/>
        </svg>
    }
}

#[component]
fn ProjectRow(workspace: String, project: ProjectLine) -> impl IntoView {
    let href = format!("/{workspace}/projects/{}", project.slug);
    let thumbnail = match project.picture {
        Some(src) => view! {
            <img src=src alt="" width="96" height="60" loading="lazy" decoding="async" class="h-full w-full object-cover object-top"/>
        }.into_any(),
        None => view! { <Fallback name=project.name.clone() small=true/> }.into_any(),
    };

    view! {
        <a href=href class="row">
            <span
                aria-hidden="true"
                class="block h-[3.75rem] w-24 shrink-0 overflow-hidden rounded-md border border-rule bg-paper-sunk"
            >
                {thumbnail}
            </span>
            <span class="min-w-0 flex-1">
                <span class="block truncate text-[0.9375rem] font-semibold text-ink">{project.name}</span>
                <span class="mt-0.5 block truncate font-mono text-[0.8125rem] text-ink-soft">
                    {project.slug}
                </span>
            </span>
            <svg
                viewBox="0 0 16 16"
                aria-hidden="true"
                class="size-4 shrink-0 text-ink-faint"
                fill="none"
                stroke="currentColor"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
            >
                <path d="m6 3.5 5 4.5-5 4.5"/>
            </svg>
        </a>
    }
}

#[component]
pub fn NewProjectPage() -> impl IntoView {
    let slug = workspace_slug();
    let query = use_query_map();
    let filter = Signal::derive(move || query.read().get("q"));
    let connect = ServerAction::<ConnectRepository>::new();
    let view = Resource::new_blocking(
        move || (slug.get(), filter.get()),
        |(slug, filter)| load_new_project(slug, filter),
    );
    let problem = move || {
        connect.value().get().and_then(|result| match result {
            Ok(state) => state
                .problem("")
                .or_else(|| state.problem("branch"))
                .or_else(|| state.problem("root_directory")),
            Err(_) => Some("Something went wrong on our side. Try again in a moment.".to_owned()),
        })
    };

    view! {
        <ConsoleShell active=ConsoleSection::Projects>
            <ConsolePage title="Connect a repository" prose=true>
                <p class="max-w-[62ch] text-base leading-relaxed text-ink-soft">
                    "Pick one and we will work out how it builds. You will see what we found before anything runs."
                </p>

                <CostEstimate/>

                <Suspense>
                    {move || Suspend::new(async move {
                        let slug = slug.get_untracked();
                        let Some(view) = view.await.ok().flatten() else {
                            return view! {
                                <p class="mt-8 text-base text-ink-soft">"This page is not available."</p>
                            }.into_any();
                        };
                        if !view.can_create {
                            return view! {
                                <p class="mt-8 max-w-[56ch] text-base text-ink-soft" role="status">
                                    "Adding a project needs the engineer role or above. Ask a maintainer or owner of this workspace."
                                </p>
                            }.into_any();
                        }
                        match view.github {
                            GithubState::NotConfigured => view! {
                                <p class="mt-8 max-w-[56ch] text-base text-ink-soft" role="status">
                                    "GitHub is not set up for this Ryokai yet, so repositories cannot be connected."
                                </p>
                            }.into_any(),
                            GithubState::Unavailable => view! {
                                <p class="mt-8 max-w-[56ch] text-base text-ink-soft" role="status">
                                    "GitHub could not be reached just now. Reload the page in a moment."
                                </p>
                            }.into_any(),
                            GithubState::Disconnected { install_url } => view! {
                                <div class="mt-8">
                                    <h2 class="text-lg">"Connect GitHub first"</h2>
                                    <p class="mt-2 max-w-[56ch] text-base leading-relaxed text-ink-soft">
                                        "Ryokai reads repositories through a GitHub App. You choose which repositories it can see, and you can change that on GitHub at any time."
                                    </p>
                                    {install_url.map(|href| view! {
                                        <a href=href class="btn btn--solid mt-6">"Connect GitHub"</a>
                                    })}
                                </div>
                            }.into_any(),
                            GithubState::Ready { repositories, total, install_url } => view! {
                                <RepositoryPicker
                                    workspace=slug.clone()
                                    repositories
                                    total
                                    filter=filter.get_untracked().unwrap_or_default()
                                    connect
                                />
                                <p class="mt-8 text-sm text-ink-faint">
                                    "Missing a repository? "
                                    <a href="https://github.com/settings/installations" class="text-ink underline decoration-rule">
                                        "Adjust what Ryokai can see on GitHub"
                                    </a>
                                    {install_url.map(|href| view! {
                                        ", "
                                        <a href=href class="text-ink underline decoration-rule">
                                            "connect another GitHub account"
                                        </a>
                                    })}
                                    ", or "
                                    <a href=format!("/{slug}") class="text-ink underline decoration-rule">"go back"</a>
                                    "."
                                </p>
                            }.into_any(),
                        }
                    })}
                </Suspense>
                {move || problem().map(|message| view! {
                    <p class="mt-4 text-base text-fail" role="alert">{message}</p>
                })}
            </ConsolePage>
        </ConsoleShell>
    }
}

#[component]
fn RepositoryPicker(
    workspace: String,
    repositories: Vec<RepositoryLine>,
    total: usize,
    filter: String,
    connect: ServerAction<ConnectRepository>,
) -> impl IntoView {
    let empty = if total == 0 {
        Some(
            "GitHub is connected, but Ryokai cannot see any repositories yet. Choose some on GitHub.",
        )
    } else if repositories.is_empty() {
        Some("No repository matches that.")
    } else {
        None
    };
    view! {
        <div class="mt-8">
            <form method="get" class="flex max-w-sm items-end gap-2">
                <div class="flex-1">
                    <label for="filter" class="block text-base">"Find a repository"</label>
                    <input
                        id="filter"
                        name="q"
                        value=filter
                        placeholder="owner/name"
                        class="mt-2 w-full border border-ink bg-paper px-3 py-2.5 text-base placeholder:text-ink-faint"
                    />
                </div>
                <button type="submit" class="border border-ink px-4 py-2.5 text-base">"Find"</button>
            </form>

            {empty.map(|message| view! { <p class="mt-6 text-base text-ink-soft">{message}</p> })}
            <ul class="mt-6 divide-y divide-rule border-t border-rule">
                {repositories.into_iter().map(|repository| view! {
                    <Repository workspace=workspace.clone() repository connect/>
                }).collect_view()}
            </ul>
        </div>
    }
}

/// What a new project costs. Fixed figures until pricing is wired to the meter.
#[component]
fn CostEstimate() -> impl IntoView {
    view! {
        <div class="mt-6">
            <div class="plate bg-paper p-5">
                <h3 class="text-[1.0625rem] font-semibold">"What this will cost"</h3>
                <dl class="mt-4 divide-y divide-rule-soft border-y border-rule-soft">
                    <CostLine
                        term="Compute, nano, running"
                        value="₵29.99 / month"
                        note="counted by the minute; a minute nobody used is not charged"
                    />
                    <CostLine
                        term="Storage, 1 GB"
                        value="₵1.49 / month"
                        note="charged while the application is asleep"
                        charging=true
                    />
                    <CostLine
                        term="This build"
                        value="about ₵0.0900"
                        note="around three minutes at ₵0.03 a minute"
                    />
                </dl>
                <div class="mt-4 rounded-lg border border-charge/30 bg-charge-wash p-3.5">
                    <p class="text-[0.9375rem] font-semibold text-charge">
                        "Asleep, this still costs ₵0.0499 a day"
                    </p>
                    <p class="mt-1 max-w-[52ch] text-[0.9375rem] leading-relaxed text-ink-soft">
                        "Compute stops when nobody is using it. The disk does not — it is still there, holding your data, and it is still charged. Your balance covers about 856 days of that even if the application never wakes up."
                    </p>
                </div>
                <p class="mt-3 text-[0.8125rem] text-ink-faint">
                    "Busy around the clock, the most this could reach is ₵31.49 a month. Set a spending limit if you want a ceiling that stops it."
                </p>
            </div>
        </div>
    }
}

#[component]
fn CostLine(
    term: &'static str,
    value: &'static str,
    note: &'static str,
    #[prop(optional)] charging: bool,
) -> impl IntoView {
    view! {
        <div class="flex flex-wrap items-baseline gap-x-4 gap-y-1 py-2.5">
            <dt class="min-w-0 flex-1">
                <span class="block text-[0.9375rem]">{term}</span>
                <span class="mt-0.5 block text-[0.8125rem] text-ink-faint">{note}</span>
            </dt>
            <dd class=if charging {
                "shrink-0 font-mono text-[0.9375rem] tabular-nums text-charge"
            } else {
                "shrink-0 font-mono text-[0.9375rem] tabular-nums text-ink"
            }>{value}</dd>
        </div>
    }
}

#[component]
fn Repository(
    workspace: String,
    repository: RepositoryLine,
    connect: ServerAction<ConnectRepository>,
) -> impl IntoView {
    let RepositoryLine {
        installation_id,
        id,
        full_name,
        default_branch,
        private,
    } = repository;
    let options_id = format!("options-{id}");
    view! {
        <li class="py-3">
            <ActionForm action=connect attr:class="flex flex-wrap items-baseline gap-x-6 gap-y-2">
                <input type="hidden" name="workspace" value=workspace/>
                <input type="hidden" name="installation_id" value=installation_id/>
                <input type="hidden" name="repository_id" value=id/>
                <div class="min-w-[16rem] flex-1">
                    <span class="block text-base">{full_name}</span>
                    <span class="block text-sm text-ink-faint">
                        {default_branch.clone()}{private.then_some(" · private")}
                    </span>
                    <details class="mt-2 text-sm" id=options_id>
                        <summary class="cursor-pointer text-ink-soft">"Another branch or folder"</summary>
                        <div class="mt-2 flex flex-wrap gap-3">
                            <label class="block">
                                <span class="block text-ink-soft">"Branch"</span>
                                <input name="branch" placeholder=default_branch class="control mt-1 h-8 w-40 text-sm"/>
                            </label>
                            <label class="block">
                                <span class="block text-ink-soft">"Folder"</span>
                                <input name="root_directory" placeholder="the repository root" class="control mt-1 h-8 w-48 text-sm"/>
                            </label>
                        </div>
                    </details>
                </div>
                <button
                    type="submit"
                    class="border border-ink px-4 py-2 text-base transition-colors hover:bg-ink hover:text-paper disabled:border-ink/25 disabled:text-ink-faint"
                    disabled=move || connect.pending().get()
                >
                    "Deploy this"
                </button>
            </ActionForm>
        </li>
    }
}
