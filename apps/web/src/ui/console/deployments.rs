use leptos::prelude::*;
use leptos_router::hooks::{use_params_map, use_query_map};

use super::actions::{
    DeploymentListRow, DeploymentView, Stage, load_deployment, load_deployments, watch_build,
};
use super::art::Art;
use super::copy_button::CopyButton;
use super::kit::EmptyState;
use super::shell::{ConsolePage, ConsoleSection, ConsoleShell, Status, workspace_slug};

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
            <ConsolePage title="Deployments">
                <Transition>
                    {move || Suspend::new(async move {
                        let slug = slug.get_untracked();
                        let chosen = project.get_untracked().unwrap_or_default();
                        let Some(page) = page.await.ok().flatten() else {
                            return view! { <p class="text-base text-ink-soft">"Deployments are not available."</p> }.into_any();
                        };
                        let older = page.next.map(|next| {
                            let mut href = format!("/{slug}/deployments?before={next}");
                            if !chosen.is_empty() {
                                href.push_str(&format!("&project={chosen}"));
                            }
                            view! {
                                <a href=href class="mt-6 inline-block text-base underline decoration-rule hover:decoration-ink">
                                    "Older deployments"
                                </a>
                            }
                        });
                        view! {
                            <form method="get" class="mb-6 flex flex-wrap items-end gap-3">
                                <label class="block">
                                    <span class="block text-sm text-ink-soft">"Project"</span>
                                    <select name="project" class="mt-1 border border-ink bg-paper px-3 py-2 text-base">
                                        <option value="" selected=chosen.is_empty()>"All projects"</option>
                                        {page.projects.into_iter().map(|(value, name)| {
                                            let selected = value == chosen;
                                            view! { <option value=value selected=selected>{name}</option> }
                                        }).collect_view()}
                                    </select>
                                </label>
                                <button type="submit" class="border border-ink px-4 py-2 text-base">"Show"</button>
                            </form>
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
                                view! {
                                    <ul class="row-list">
                                        {page.rows.into_iter().map(|row| view! { <DeploymentRow workspace=slug.clone() row/> }).collect_view()}
                                    </ul>
                                }.into_any()
                            }}
                            {older}
                        }.into_any()
                    })}
                </Transition>
            </ConsolePage>
        </ConsoleShell>
    }
}

#[component]
fn DeploymentRow(workspace: String, row: DeploymentListRow) -> impl IntoView {
    let DeploymentListRow {
        id,
        project,
        environment,
        status,
        framework,
        source,
        message,
        trigger,
        when,
        failure,
    } = row;
    view! {
        <li class="bg-paper px-4 py-3.5">
            <a href=format!("/{workspace}/deployments/{id}") class="flex flex-wrap items-baseline gap-x-6 gap-y-1">
                <div class="min-w-[16rem] flex-1">
                    <span class="block text-[0.9375rem] font-semibold">
                        {project}<span class="text-ink-faint">" / "{environment}</span>
                    </span>
                    <span class="block truncate text-sm text-ink-faint">
                        <span class="font-mono">{source}</span>
                        {(!message.is_empty()).then(|| format!(" — {message}"))}
                    </span>
                </div>
                <Status status framework/>
                <span class="text-sm text-ink-faint">{trigger}</span>
                <span class="text-sm text-ink-faint">{when}</span>
            </a>
            {failure.map(|reason| view! {
                <p class="mt-1.5 max-w-[70ch] text-[0.8125rem] text-fail">{reason}</p>
            })}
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
            <Transition>
                {move || Suspend::new(async move {
                    let slug = slug.get_untracked();
                    match page.await.ok().flatten() {
                        None => view! {
                            <ConsolePage title="Deployment" back_href=format!("/{slug}/deployments") back_label="All deployments">
                                <p class="text-base text-ink-soft">"This deployment is not available."</p>
                            </ConsolePage>
                        }.into_any(),
                        Some(deployment) => view! { <DeploymentDetail workspace=slug deployment refreshed/> }.into_any(),
                    }
                })}
            </Transition>
        </ConsoleShell>
    }
}

#[component]
fn DeploymentDetail(
    workspace: String,
    deployment: DeploymentView,
    refreshed: RwSignal<u32>,
) -> impl IntoView {
    let title = format!("{} / {}", deployment.project_name, deployment.environment);
    let status = deployment.status.clone();
    let commit_short = deployment
        .commit
        .get(..12)
        .unwrap_or(&deployment.commit)
        .to_owned();

    view! {
        <ConsolePage
            title=title
            back_href=format!("/{workspace}/deployments")
            back_label="All deployments"
            actions=Box::new(move || view! { <Status status=status.clone()/> }.into_any())
        >
            <Stages stages=deployment.stages.clone()/>

            {deployment.failure.clone().map(|reason| view! {
                <p class="mt-6 max-w-[70ch] rounded-lg border border-fail/30 bg-fail/5 p-4 text-base text-fail" role="alert">
                    {reason}
                </p>
            })}

            <dl class="rule mt-6 grid max-w-2xl grid-cols-[auto_1fr] gap-x-6 gap-y-2 pt-5 text-base">
                <dt class="text-ink-soft">"Project"</dt>
                <dd>
                    <a href=format!("/{workspace}/projects/{}", deployment.project_slug) class="underline decoration-rule hover:decoration-ink">
                        {deployment.project_name.clone()}
                    </a>
                </dd>
                {deployment.repository.clone().map(|repository| view! {
                    <dt class="text-ink-soft">"Repository"</dt>
                    <dd class="font-mono text-[0.9375rem]">{repository}</dd>
                })}
                <dt class="text-ink-soft">"Branch"</dt>
                <dd class="font-mono text-[0.9375rem]">{deployment.branch.clone()}</dd>
                <dt class="text-ink-soft">"Commit"</dt>
                <dd>
                    {if deployment.commit.is_empty() {
                        view! { <span class="text-ink-faint">"resolved when the build starts"</span> }.into_any()
                    } else {
                        view! {
                            <code>{commit_short}</code>
                            {(!deployment.message.is_empty()).then(|| view! {
                                <span class="text-ink-soft">{format!(" — {}", deployment.message)}</span>
                            })}
                        }.into_any()
                    }}
                </dd>
                <dt class="text-ink-soft">"Started by"</dt>
                <dd>{deployment.trigger.clone()}</dd>
                {(deployment.framework != "unknown").then(|| view! {
                    <dt class="text-ink-soft">"Detected"</dt>
                    <dd>{deployment.framework.clone()}</dd>
                })}
                {deployment.revision.map(|version| view! {
                    <dt class="text-ink-soft">"Revision"</dt>
                    <dd>{version}</dd>
                })}
                {deployment.image_digest.clone().map(|digest| view! {
                    <dt class="text-ink-soft">"Image"</dt>
                    <dd class="flex min-w-0 items-center gap-2">
                        <code class="truncate text-sm">{digest.clone()}</code>
                        <CopyButton text=digest label="Copy the image digest"/>
                    </dd>
                })}
            </dl>

            <h2 class="mt-10 text-2xl">"Build log"</h2>
            <BuildLog
                workspace=workspace.clone()
                id=deployment.id.clone()
                initial=deployment.lines.clone()
                follow=deployment.in_flight
                refreshed
            />
        </ConsolePage>
    }
}

/// Queued → detecting → building → publishing → releasing → live, with where this
/// deployment has got to.
#[component]
fn Stages(stages: Vec<Stage>) -> impl IntoView {
    view! {
        <ol class="mt-2 flex flex-wrap items-start gap-x-2 gap-y-3" aria-label="Progress">
            {stages.into_iter().enumerate().map(|(index, stage)| {
                let (dot, text) = match stage.state.as_str() {
                    "done" => ("bg-cedi", "text-ink"),
                    "current" => ("animate-pulse bg-work", "text-work"),
                    "failed" => ("bg-fail", "text-fail"),
                    _ => ("bg-rule", "text-ink-faint"),
                };
                view! {
                    <li class="flex items-start gap-2">
                        {(index > 0).then(|| view! { <span aria-hidden="true" class="mt-[0.55rem] h-px w-6 bg-rule"></span> })}
                        <span class="flex flex-col">
                            <span class="flex items-center gap-2">
                                <span aria-hidden="true" class=format!("inline-block h-2 w-2 rounded-full {dot}")></span>
                                <span class=format!("text-[0.9375rem] {text}")>{stage.name.clone()}</span>
                                <span class="sr-only">{format!("({})", stage.state)}</span>
                            </span>
                            {stage.at.map(|at| view! { <span class="ml-4 text-[0.75rem] text-ink-faint">{at}</span> })}
                        </span>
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

    view! {
        <div class="mt-4">
            <div class="plate bg-paper">
                <div class="max-h-[32rem] overflow-y-auto p-4">
                    {move || {
                        let shown = lines.get();
                        if shown.is_empty() {
                            view! { <p class="text-sm text-ink-faint">"Nothing has been logged yet."</p> }.into_any()
                        } else {
                            view! {
                                <ol class="space-y-0.5 font-mono">
                                    {shown.into_iter().map(|(_, stream, message)| view! { <LogLine stream message/> }).collect_view()}
                                </ol>
                            }.into_any()
                        }
                    }}
                </div>
            </div>
            <div class="mt-2 flex items-baseline gap-4 text-sm text-ink-faint" role="status">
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
fn LogLine(stream: String, message: String) -> impl IntoView {
    let class = match stream.as_str() {
        "platform" => "whitespace-pre-wrap break-words text-sm leading-relaxed text-work",
        "stderr" => "whitespace-pre-wrap break-words text-sm leading-relaxed text-charge",
        _ => "whitespace-pre-wrap break-words text-sm leading-relaxed text-ink",
    };
    view! { <li class=class>{message}</li> }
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
