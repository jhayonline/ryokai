//! Putting a project online: choose where the code comes from, pick the repository,
//! set it up, deploy. Each step is its own address (`?source=` and `?repo=`), so the
//! browser's back button walks back through them.

use leptos::prelude::*;
use leptos_meta::Title;
use leptos_router::hooks::use_query_map;

use super::actions::{ConnectRepository, GithubState, RepositoryLine, load_new_project};
use super::art::{Art, Illustration};
use super::kit::{EmptyState, Skeleton};
use super::shell::{ConsoleSection, ConsoleShell, workspace_slug};
use super::workspace::{FieldProblem, FormOutcome, state_of};

#[component]
pub fn NewProjectPage() -> impl IntoView {
    let slug = workspace_slug();
    let query = use_query_map();
    let source = Signal::derive(move || query.read().get("source"));
    let repo = Signal::derive(move || query.read().get("repo"));

    view! {
        <Title text="New project · Ryokai"/>
        <ConsoleShell active=ConsoleSection::Projects>
            <div class="console__body pt-10">
                <div class="mx-auto max-w-3xl">
                    {move || match (source.get().as_deref(), repo.get()) {
                        (Some("github"), Some(repo)) => view! { <ConfigureStep workspace=slug.get() repo/> }.into_any(),
                        (Some("github"), None) => view! { <RepositoryStep workspace=slug.get()/> }.into_any(),
                        _ => view! { <StartStep/> }.into_any(),
                    }}
                </div>
            </div>
        </ConsoleShell>
    }
}

/// Where in the three steps this is. Only shown once a step has been taken.
#[component]
fn Steps(at: usize, #[prop(into)] title: String) -> impl IntoView {
    view! {
        <div class="flow-steps">
            <div class="flow-steps__bar" aria-hidden="true">
                {(1..=3).map(|step| view! {
                    <span class=if step <= at { "flow-steps__segment flow-steps__segment--done" } else { "flow-steps__segment" }></span>
                }).collect_view()}
            </div>
            <p class="flow-steps__label">{format!("Step {at} of 3")}</p>
            <h1 class="flow-title">{title}</h1>
        </div>
    }
}

#[component]
fn StartStep() -> impl IntoView {
    view! {
        <h1 class="flow-hero">"Let's put your project online"</h1>
        <p class="mt-3 max-w-[56ch] text-[1.0625rem] text-ink-soft">
            "Bring it in from Git and every push to its branch deploys itself, with its own address."
        </p>

        <section class="mt-12">
            <h2 class="flow-section">"Import a Git repository"</h2>
            <div class="provider-row">
                <a href="?source=github" class="provider">
                    <GithubMark/>
                    "GitHub"
                </a>
                <span class="provider provider--soon" aria-disabled="true">
                    <GitlabMark/>
                    "GitLab"
                    <span class="soon-tag">"Soon"</span>
                </span>
                <span class="provider provider--soon" aria-disabled="true">
                    <BitbucketMark/>
                    "Bitbucket"
                    <span class="soon-tag">"Soon"</span>
                </span>
            </div>
        </section>

        <section class="mt-12">
            <h2 class="flow-section">"Upload your project files"</h2>
            <div class="dropzone" aria-disabled="true">
                <div class="min-w-0 flex-1">
                    <p class="text-[1.0625rem] text-ink">"Drop a project folder or a zip file to deploy it."</p>
                    <p class="mt-1.5 text-[0.875rem] text-ink-faint">
                        "Coming soon. Until then, connect a repository and Ryokai deploys every push."
                    </p>
                </div>
                <Illustration art=Art::Empty class="w-20 shrink-0"/>
            </div>
        </section>
    }
}

#[component]
fn RepositoryStep(workspace: String) -> impl IntoView {
    let page = Resource::new_blocking(
        move || workspace.clone(),
        |workspace| load_new_project(workspace, None),
    );
    let query = RwSignal::new(String::new());

    view! {
        <a href="?" class="flow-back">"← Choose a source"</a>
        <Steps at=2 title="Pick a repository"/>
        <Suspense fallback=|| view! { <RepositoriesLoading/> }>
            {move || Suspend::new(async move {
                let Some(view) = page.await.ok().flatten() else {
                    return view! { <p class="text-ink-soft">"This page is not available."</p> }.into_any();
                };
                if !view.can_create {
                    return view! { <Notice text="Adding a project needs the engineer role or above. Ask a maintainer or owner of this workspace."/> }.into_any();
                }
                match view.github {
                    GithubState::NotConfigured => view! {
                        <Notice text="GitHub is not set up for this Ryokai yet, so repositories cannot be connected."/>
                    }.into_any(),
                    GithubState::Unavailable => view! {
                        <Notice text="GitHub could not be reached just now. Reload the page in a moment."/>
                    }.into_any(),
                    GithubState::Disconnected { install_url } => view! {
                        <div class="connect-github">
                            <span class="connect-github__mark"><GithubMark/></span>
                            <div class="min-w-0 flex-1">
                                <h3 class="text-[1.125rem] font-semibold">"Connect GitHub"</h3>
                                <p class="mt-1 max-w-[52ch] text-ink-soft">
                                    "Ryokai reads repositories through a GitHub App. You choose which ones it can see, and you can change that on GitHub at any time."
                                </p>
                            </div>
                            {install_url.map(|href| view! { <a href=href class="btn btn--solid">"Connect GitHub"</a> })}
                        </div>
                    }.into_any(),
                    GithubState::Ready { repositories, total, install_url } => {
                        if total == 0 {
                            return view! {
                                <EmptyState
                                    compact=true
                                    title="Ryokai cannot see any repositories yet"
                                    text="GitHub is connected. Choose which repositories Ryokai may read, then come back."
                                    action_href="https://github.com/settings/installations"
                                    action_label="Choose repositories on GitHub"
                                />
                            }.into_any();
                        }
                        let all = StoredValue::new(repositories);
                        view! {
                            <label class="search mt-2">
                                <svg viewBox="0 0 16 16" aria-hidden="true" class="search__icon" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round">
                                    <circle cx="7" cy="7" r="4.5"/>
                                    <path d="m10.5 10.5 3 3"/>
                                </svg>
                                <span class="sr-only">"Search repositories"</span>
                                <input
                                    type="search"
                                    class="search__input"
                                    placeholder=format!("Search {total} repositories")
                                    autocomplete="off"
                                    prop:value=move || query.get()
                                    on:input=move |event| query.set(event_target_value(&event))
                                />
                            </label>
                            <ul class="repo-list">
                                {move || {
                                    let needle = query.get().trim().to_lowercase();
                                    let shown: Vec<RepositoryLine> = all
                                        .get_value()
                                        .into_iter()
                                        .filter(|repository| needle.is_empty() || repository.full_name.to_lowercase().contains(&needle))
                                        .collect();
                                    if shown.is_empty() {
                                        return view! { <li class="px-5 py-6 text-ink-soft">"No repository matches that."</li> }.into_any();
                                    }
                                    shown.into_iter().map(|repository| view! { <RepositoryRow repository/> }).collect_view().into_any()
                                }}
                            </ul>
                            <p class="mt-5 text-[0.875rem] text-ink-faint">
                                "Missing one? "
                                <a href="https://github.com/settings/installations" class="text-ink-soft underline decoration-rule hover:text-ink">
                                    "Choose which repositories Ryokai can see"
                                </a>
                                {install_url.map(|href| view! {
                                    " or "
                                    <a href=href class="text-ink-soft underline decoration-rule hover:text-ink">"connect another GitHub account"</a>
                                })}
                                "."
                            </p>
                        }.into_any()
                    }
                }
            })}
        </Suspense>
    }
}

#[component]
fn RepositoryRow(repository: RepositoryLine) -> impl IntoView {
    let (owner, name) = repository
        .full_name
        .split_once('/')
        .map(|(owner, name)| (format!("{owner} / "), name.to_owned()))
        .unwrap_or_else(|| (String::new(), repository.full_name.clone()));
    let href = format!(
        "?source=github&repo={}:{}",
        repository.installation_id, repository.id
    );
    view! {
        <li class="repo-row">
            <span class="repo-row__mark" aria-hidden="true"><GithubMark/></span>
            <span class="min-w-0 flex-1">
                <span class="block truncate text-[1rem]">
                    <span class="text-ink-faint">{owner}</span>
                    <span class="font-semibold text-ink">{name}</span>
                </span>
                <span class="mt-0.5 flex items-center gap-2 text-[0.8125rem] text-ink-faint">
                    <code class="font-mono">{repository.default_branch}</code>
                    {repository.private.then(|| view! {
                        <span class="inline-flex items-center gap-1">
                            <svg viewBox="0 0 16 16" aria-hidden="true" class="size-3" fill="none" stroke="currentColor" stroke-width="1.5"><rect x="3.5" y="7" width="9" height="6.5" rx="1.2"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/></svg>
                            "private"
                        </span>
                    })}
                </span>
            </span>
            <a href=href class="btn btn--ghost h-9 px-4">"Import"</a>
        </li>
    }
}

#[component]
fn ConfigureStep(workspace: String, repo: String) -> impl IntoView {
    let page = Resource::new_blocking(
        {
            let workspace = workspace.clone();
            move || workspace.clone()
        },
        |workspace| load_new_project(workspace, None),
    );
    let connect = ServerAction::<ConnectRepository>::new();
    let state = Signal::derive(move || state_of(connect.value().get()));
    let (installation, repository_id) = repo
        .split_once(':')
        .map(|(a, b)| (a.to_owned(), b.to_owned()))
        .unwrap_or_default();

    view! {
        <a href="?source=github" class="flow-back">"← Pick another repository"</a>
        <Steps at=3 title="Set it up and deploy"/>
        <Suspense fallback=|| view! { <Skeleton class="h-72 w-full rounded-xl"/> }>
            {move || {
                let (workspace, installation, repository_id) = (workspace.clone(), installation.clone(), repository_id.clone());
                Suspend::new(async move {
                    let found = page.await.ok().flatten().and_then(|view| match view.github {
                        GithubState::Ready { repositories, .. } => repositories
                            .into_iter()
                            .find(|repository| repository.installation_id == installation && repository.id == repository_id),
                        _ => None,
                    });
                    let Some(repository) = found else {
                        return view! {
                            <Notice text="That repository is not one Ryokai can see. Pick it again from the list."/>
                        }.into_any();
                    };
                    view! {
                        <div class="configure">
                            <div class="configure__source">
                                <span class="repo-row__mark" aria-hidden="true"><GithubMark/></span>
                                <span class="min-w-0 flex-1">
                                    <span class="block truncate font-semibold text-ink">{repository.full_name.clone()}</span>
                                    <span class="text-[0.8125rem] text-ink-faint">"Imported from GitHub"</span>
                                </span>
                            </div>
                            <ActionForm action=connect attr:novalidate=true attr:class="configure__form">
                                <input type="hidden" name="workspace" value=workspace/>
                                <input type="hidden" name="installation_id" value=repository.installation_id.clone()/>
                                <input type="hidden" name="repository_id" value=repository.id.clone()/>

                                <div class="grid gap-5 sm:grid-cols-2">
                                    <label class="block">
                                        <span class="field-label">"Branch to deploy"</span>
                                        <input name="branch" value=repository.default_branch.clone() class="control mt-2 h-11 w-full font-mono" autocomplete="off" spellcheck="false"/>
                                        <span class="field-hint">"Every push to it deploys."</span>
                                        <FieldProblem state field="branch"/>
                                    </label>
                                    <label class="block">
                                        <span class="field-label">"Folder"</span>
                                        <input name="root_directory" placeholder="The repository root" class="control mt-2 h-11 w-full font-mono" autocomplete="off" spellcheck="false"/>
                                        <span class="field-hint">"Where the site lives, such as apps/web."</span>
                                        <FieldProblem state field="root_directory"/>
                                    </label>
                                </div>

                                <label class="mt-7 block">
                                    <span class="field-label">"Environment variables"</span>
                                    <span class="field-hint">"Optional. Paste your .env file, or write one per line as NAME=value. They're encrypted when saved."</span>
                                    <textarea
                                        name="variables"
                                        rows="6"
                                        class="control mt-2 w-full py-2.5 font-mono text-[0.875rem] leading-relaxed"
                                        placeholder="API_URL=https://api.example.com\nPUBLIC_KEY=pk_live_..."
                                        autocomplete="off"
                                        spellcheck="false"
                                    ></textarea>
                                    <FieldProblem state field="variables"/>
                                </label>

                                <div class="mt-8 flex items-center gap-4 border-t border-rule-soft pt-6">
                                    <button type="submit" class="btn btn--solid h-11 px-6" disabled=move || connect.pending().get()>
                                        {move || if connect.pending().get() { "Starting the build…" } else { "Deploy" }}
                                    </button>
                                    <span class="text-[0.875rem] text-ink-faint">"The build starts straight away, and you can watch it."</span>
                                </div>
                                <FormOutcome state/>
                            </ActionForm>
                        </div>
                    }.into_any()
                })
            }}
        </Suspense>
    }
}

#[component]
fn Notice(#[prop(into)] text: String) -> impl IntoView {
    view! { <p class="notice" role="status">{text}</p> }
}

#[component]
fn RepositoriesLoading() -> impl IntoView {
    view! {
        <Skeleton class="mt-2 h-11 w-full rounded-lg"/>
        <div class="mt-4 flex flex-col gap-2">
            {(0..4).map(|_| view! { <Skeleton class="h-16 w-full rounded-lg"/> }).collect_view()}
        </div>
    }
}

#[component]
pub(super) fn GithubMark() -> impl IntoView {
    view! {
        <svg viewBox="0 0 16 16" aria-hidden="true" class="size-[1.15rem]" fill="currentColor">
            <path d="M8 .2a8 8 0 0 0-2.5 15.6c.4 0 .5-.2.5-.4v-1.5c-2.2.5-2.7-1-2.7-1-.4-.9-.9-1.2-.9-1.2-.7-.5.1-.5.1-.5.8.1 1.2.8 1.2.8.7 1.3 1.9.9 2.3.7.1-.5.3-.9.5-1.1-1.8-.2-3.6-.9-3.6-4 0-.9.3-1.6.8-2.1-.1-.2-.4-1 .1-2.1 0 0 .7-.2 2.2.8a7.6 7.6 0 0 1 4 0c1.5-1 2.2-.8 2.2-.8.4 1.1.2 1.9.1 2.1.5.6.8 1.3.8 2.1 0 3.1-1.9 3.8-3.6 4 .3.3.6.8.6 1.5v2.2c0 .2.1.5.6.4A8 8 0 0 0 8 .2Z"/>
        </svg>
    }
}

#[component]
fn GitlabMark() -> impl IntoView {
    view! {
        <svg viewBox="0 0 16 16" aria-hidden="true" class="size-[1.15rem]" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round">
            <path d="M8 14.4 1.6 9.6l1.6-7 2 5.4h5.6l2-5.4 1.6 7z"/>
        </svg>
    }
}

#[component]
fn BitbucketMark() -> impl IntoView {
    view! {
        <svg viewBox="0 0 16 16" aria-hidden="true" class="size-[1.15rem]" fill="none" stroke="currentColor" stroke-width="1.3" stroke-linejoin="round">
            <path d="M1.6 2.4h12.8l-1.8 11.2H3.4z"/>
            <path d="M6.2 10h3.6l.6-4.4H5.6z"/>
        </svg>
    }
}
