use leptos::prelude::*;
use leptos_router::components::Redirect;

use super::actions::{ProjectLine, home_path, load_projects};
use super::art::Art;
use super::kit::{EmptyState, PageHeader, SearchField, Skeleton};
use super::preview::Fallback;
use super::shell::{ConsoleSection, ConsoleShell, Status, workspace_slug};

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
pub fn ProjectsPage() -> impl IntoView {
    let slug = workspace_slug();
    let projects = Resource::new_blocking(move || slug.get(), load_projects);
    let query = RwSignal::new(String::new());

    view! {
        <ConsoleShell active=ConsoleSection::Projects>
            <div class="console__body pt-8">
                <Suspense fallback=|| view! { <CardsLoading/> }>
                    {move || Suspend::new(async move {
                        let projects = projects.await.ok().flatten().unwrap_or_default();
                        let slug = slug.get_untracked();
                        let new_project = format!("/{slug}/new");
                        if projects.is_empty() {
                            return view! {
                                <PageHeader
                                    title="Projects"
                                    description="Each project is one repository. Every push builds it, deploys it and gives it an address."
                                />
                                <EmptyState
                                    art=Art::Projects
                                    title="No projects yet"
                                    text="Connect a repository from GitHub and its first deploy starts straight away."
                                    action_href=new_project
                                    action_label="Add your first project"
                                />
                            }.into_any();
                        }
                        let count = match projects.len() {
                            1 => "One project".to_owned(),
                            n => format!("{n} projects"),
                        };
                        let all = StoredValue::new(projects);
                        let shown = move || {
                            let needle = query.get().trim().to_lowercase();
                            all.get_value()
                                .into_iter()
                                .filter(|project| {
                                    needle.is_empty()
                                        || project.name.to_lowercase().contains(&needle)
                                        || project.slug.contains(&needle)
                                        || project.repository.as_deref().is_some_and(|repo| repo.to_lowercase().contains(&needle))
                                })
                                .collect::<Vec<_>>()
                        };
                        view! {
                            <PageHeader
                                title="Projects"
                                description=format!("{count}, each built from its repository and served from Accra.")
                                art=Art::Projects
                            />
                            <SearchField placeholder="Search projects" label="Search projects" query/>
                            {move || {
                                let shown = shown();
                                if shown.is_empty() {
                                    view! {
                                        <p class="mt-8 text-ink-soft">
                                            "No project matches “"{query.get()}"”."
                                        </p>
                                    }.into_any()
                                } else {
                                    let slug = slug.clone();
                                    view! {
                                        <div class="project-grid mt-6">
                                            {shown.into_iter().map(|project| view! {
                                                <ProjectCard workspace=slug.clone() project/>
                                            }).collect_view()}
                                        </div>
                                    }.into_any()
                                }
                            }}
                        }.into_any()
                    })}
                </Suspense>
            </div>
        </ConsoleShell>
    }
}

/// Three cards' worth of grey while the list loads.
#[component]
fn CardsLoading() -> impl IntoView {
    view! {
        <Skeleton class="h-8 w-48"/>
        <Skeleton class="mt-3 h-4 w-96"/>
        <div class="project-grid mt-10">
            {(0..3).map(|_| view! { <Skeleton class="aspect-[16/13] w-full rounded-xl"/> }).collect_view()}
        </div>
    }
}

/// A project at a glance: its site, its state, its address, and what last happened.
#[component]
pub(super) fn ProjectCard(workspace: String, project: ProjectLine) -> impl IntoView {
    let href = format!("/{workspace}/projects/{}", project.slug);
    let picture = match project.picture {
        Some(src) => view! {
            <img src=src alt="" width="640" height="400" loading="lazy" decoding="async" class="h-full w-full object-cover object-top"/>
        }.into_any(),
        None => view! { <Fallback name=project.name.clone()/> }.into_any(),
    };
    let last = project.last.map(|last| {
        view! {
            <p class="project-card__last">
                {(!last.commit.is_empty()).then(|| view! { <code class="project-card__commit">{last.commit}</code> })}
                <span class="min-w-0 flex-1 truncate">
                    {if last.message.is_empty() { "Deploy".to_owned() } else { last.message }}
                </span>
                <span class="shrink-0 text-ink-faint">{last.when}</span>
            </p>
        }
    });

    view! {
        <a href=href class="project-card">
            <span class="project-card__picture" aria-hidden="true">{picture}</span>
            <span class="project-card__body">
                <span class="flex items-center gap-3">
                    <span class="min-w-0 flex-1 truncate text-[1.0625rem] font-semibold text-ink">{project.name}</span>
                    <Status status=project.status/>
                </span>
                <span class="project-card__address">
                    {project.address.unwrap_or_else(|| "Gets an address on its first deploy".to_owned())}
                </span>
                {last}
            </span>
        </a>
    }
}
