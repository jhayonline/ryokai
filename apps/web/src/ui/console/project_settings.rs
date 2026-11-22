//! A project's settings: the branch and folder it builds, and its environment
//! variables, which are listed by name and revealed one at a time.

use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use super::actions::{
    DeployEnvironment, ProjectSettingsView, RemoveVariable, SaveBuildSettings, SetVariable,
    VariablesView, load_project_settings, reveal_variable,
};
use super::copy_button::CopyButton;
use super::kit::EmptyState;
use super::shell::{ConsolePage, ConsoleSection, ConsoleShell};
use super::workspace::{FieldProblem, FormOutcome, state_of};
use crate::ui::auth::actions::FormState;

#[component]
pub fn ProjectSettingsPage() -> impl IntoView {
    let params = use_params_map();
    let workspace = Signal::derive(move || params.read().get("workspace").unwrap_or_default());
    let project = Signal::derive(move || params.read().get("project").unwrap_or_default());
    let build = ServerAction::<SaveBuildSettings>::new();
    let set = ServerAction::<SetVariable>::new();
    let replace = ServerAction::<SetVariable>::new();
    let remove = ServerAction::<RemoveVariable>::new();
    // Which variable change ran last, so only its message is on screen. Kept out
    // here because the section below is rebuilt each time the page reloads.
    let last = RwSignal::new(None::<Change>);
    Effect::new(move |_| {
        if set.version().get() > 0 {
            last.set(Some(Change::Add));
        }
    });
    Effect::new(move |_| {
        if replace.version().get() > 0 {
            last.set(Some(Change::Replace));
        }
    });
    Effect::new(move |_| {
        if remove.version().get() > 0 {
            last.set(Some(Change::Remove));
        }
    });
    let deploy = ServerAction::<DeployEnvironment>::new();
    let page = Resource::new_blocking(
        move || {
            (
                workspace.get(),
                project.get(),
                build.version().get(),
                set.version().get(),
                replace.version().get(),
                remove.version().get(),
            )
        },
        |(workspace, project, ..)| load_project_settings(workspace, project),
    );

    view! {
        <ConsoleShell active=ConsoleSection::Projects>
            // A transition, so a saved change refreshes the page without tearing it
            // down and losing the message that says what was saved.
            <Transition>
                {move || Suspend::new(async move {
                    let workspace = workspace.get_untracked();
                    let project = project.get_untracked();
                    match page.await.ok().flatten() {
                        None => view! {
                            <ConsolePage title="Settings" back_href=format!("/{workspace}/projects") back_label="Projects">
                                <p class="text-base text-ink-soft">"This project is not available."</p>
                            </ConsolePage>
                        }.into_any(),
                        Some(settings) => view! {
                            <ConsolePage
                                title=format!("{} settings", settings.name)
                                back_href=format!("/{workspace}/projects/{project}")
                                back_label="Project"
                                prose=true
                            >
                                <BuildSection workspace=workspace.clone() settings=settings.clone() save=build/>
                                {settings.variables.clone().map(|variables| view! {
                                    <VariablesSection
                                        workspace=workspace.clone()
                                        environment_id=settings.environment_id.clone()
                                        variables
                                        set
                                        replace
                                        remove
                                        last
                                        deploy
                                        can_deploy=settings.can_change_build
                                    />
                                })}
                            </ConsolePage>
                        }.into_any(),
                    }
                })}
            </Transition>
        </ConsoleShell>
    }
}

#[component]
fn BuildSection(
    workspace: String,
    settings: ProjectSettingsView,
    save: ServerAction<SaveBuildSettings>,
) -> impl IntoView {
    let build = save;
    let state = Signal::derive(move || state_of(build.value().get()));
    let repository = settings.repository.clone().map(|repository| {
        let href = format!("https://github.com/{repository}");
        view! {
            <dt class="text-ink-soft">"Repository"</dt>
            <dd>
                <a href=href target="_blank" rel="noopener" class="font-mono text-[0.9375rem] underline decoration-rule hover:decoration-ink">
                    {repository}
                </a>
            </dd>
        }
    });

    view! {
        <section class="mt-8">
            <h2 class="text-lg">"Build and deploy"</h2>
            <dl class="mt-4 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 text-base">{repository}</dl>
            {if settings.can_change_build {
                view! {
                    <ActionForm action=build attr:novalidate=true attr:class="mt-2 max-w-xl">
                        <input type="hidden" name="workspace" value=workspace/>
                        <input type="hidden" name="environment_id" value=settings.environment_id.clone()/>
                        <label for="branch" class="mt-5 block text-base">"Branch"</label>
                        <input id="branch" name="branch" value=settings.branch.clone() class="control mt-2 w-full font-mono" autocomplete="off" spellcheck="false"/>
                        <p class="mt-1 text-sm text-ink-faint">"Pushes to this branch deploy automatically."</p>
                        <FieldProblem state field="branch"/>
                        <label for="root_directory" class="mt-5 block text-base">"Folder"</label>
                        <input
                            id="root_directory"
                            name="root_directory"
                            value=settings.root_directory.clone()
                            placeholder="The repository root"
                            class="control mt-2 w-full font-mono"
                            autocomplete="off"
                            spellcheck="false"
                        />
                        <p class="mt-1 text-sm text-ink-faint">"Where the site lives in the repository, such as apps/web. Leave empty for the root."</p>
                        <FieldProblem state field="root_directory"/>
                        <div class="mt-5 flex items-center gap-4">
                            <button type="submit" class="btn btn--solid" disabled=move || build.pending().get()>
                                {move || if build.pending().get() { "Saving…" } else { "Save" }}
                            </button>
                        </div>
                        <FormOutcome state/>
                    </ActionForm>
                }.into_any()
            } else {
                view! {
                    <dl class="mt-2 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 text-base">
                        <dt class="text-ink-soft">"Branch"</dt>
                        <dd class="font-mono text-[0.9375rem]">{settings.branch.clone()}</dd>
                        <dt class="text-ink-soft">"Folder"</dt>
                        <dd class="font-mono text-[0.9375rem]">
                            {if settings.root_directory.is_empty() { "the repository root".to_owned() } else { settings.root_directory.clone() }}
                        </dd>
                    </dl>
                }.into_any()
            }}
        </section>
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Change {
    Add,
    Replace,
    Remove,
}

/// One line for a change made from a row: the notice, or the first problem.
fn as_one_line(state: FormState) -> FormState {
    match state.problems.into_iter().next() {
        Some((_, problem)) => FormState::form_problem(problem),
        None => FormState {
            problems: Vec::new(),
            notice: state.notice,
        },
    }
}

#[component]
#[allow(clippy::too_many_arguments)]
fn VariablesSection(
    workspace: String,
    environment_id: String,
    variables: VariablesView,
    set: ServerAction<SetVariable>,
    replace: ServerAction<SetVariable>,
    remove: ServerAction<RemoveVariable>,
    last: RwSignal<Option<Change>>,
    deploy: ServerAction<DeployEnvironment>,
    can_deploy: bool,
) -> impl IntoView {
    // The add form's own outcome, shown under it only while it is the latest.
    let add_state = Signal::derive(move || match last.get() {
        Some(Change::Add) => state_of(set.value().get()),
        _ => FormState::default(),
    });
    // A row's outcome, shown above the list where the change was made.
    let row_state = Signal::derive(move || match last.get() {
        Some(Change::Replace) => as_one_line(state_of(replace.value().get())),
        Some(Change::Remove) => as_one_line(state_of(remove.value().get())),
        _ => FormState::default(),
    });
    let deploy_state = Signal::derive(move || state_of(deploy.value().get()));
    let changed = Signal::derive(move || {
        (add_state.get().notice.is_some() || row_state.get().notice.is_some()).then_some(())
    });
    // After a variable is added, the form is emptied for the next one.
    let add_form = NodeRef::<leptos::html::Form>::new();
    Effect::new(move |_| {
        if add_state.get().notice.is_some()
            && let Some(form) = add_form.get()
        {
            form.reset();
        }
    });
    let VariablesView {
        names,
        updated,
        can_reveal,
        can_write,
    } = variables;
    let (deploy_workspace, deploy_environment) = (workspace.clone(), environment_id.clone());

    view! {
        <section class="rule mt-10 pt-6">
            <div class="flex flex-wrap items-baseline justify-between gap-2">
                <h2 class="text-lg">"Environment variables"</h2>
                {updated.map(|when| view! { <span class="text-sm text-ink-faint">{format!("Changed {when}")}</span> })}
            </div>
            <p class="mt-2 max-w-[62ch] text-base leading-relaxed text-ink-soft">
                "Encrypted when saved, and read by your site as ordinary environment variables. A change takes effect on the next deploy."
            </p>

            <FormOutcome state=row_state/>
            {move || changed.get().filter(|()| can_deploy).map(|()| {
                let (workspace, environment_id) = (deploy_workspace.clone(), deploy_environment.clone());
                view! {
                    <ActionForm action=deploy attr:class="mt-3">
                        <input type="hidden" name="workspace" value=workspace/>
                        <input type="hidden" name="environment_id" value=environment_id/>
                        <button type="submit" class="border border-ink px-4 py-2 text-base transition-colors hover:bg-ink hover:text-paper" disabled=move || deploy.pending().get()>
                            {move || if deploy.pending().get() { "Deploying…" } else { "Deploy now" }}
                        </button>
                    </ActionForm>
                    <FormOutcome state=deploy_state/>
                }
            })}

            {if names.is_empty() {
                view! {
                    <div class="mt-6">
                        <EmptyState
                            compact=true
                            title="No variables yet"
                            text="Add API keys and settings your site reads at runtime. They're encrypted when saved."
                        />
                    </div>
                }.into_any()
            } else {
                view! {
                    <ul class="row-list mt-6">
                        {names.into_iter().map(|name| view! {
                            <VariableRow
                                workspace=workspace.clone()
                                environment_id=environment_id.clone()
                                name
                                can_reveal
                                can_write
                                set=replace
                                remove
                                last
                            />
                        }).collect_view()}
                    </ul>
                }.into_any()
            }}

            {can_write.then(|| view! {
                <ActionForm action=set node_ref=add_form attr:novalidate=true attr:class="mt-8 max-w-xl">
                    <h3 class="text-base font-semibold">"Add a variable"</h3>
                    <input type="hidden" name="workspace" value=workspace.clone()/>
                    <input type="hidden" name="environment_id" value=environment_id.clone()/>
                    <label for="variable-name" class="mt-4 block text-base">"Name"</label>
                    <input id="variable-name" name="name" placeholder="API_URL" class="control mt-2 w-full font-mono" autocomplete="off" spellcheck="false"/>
                    <FieldProblem state=add_state field="name"/>
                    <label for="variable-value" class="mt-4 block text-base">"Value"</label>
                    <textarea id="variable-value" name="value" rows="3" class="control mt-2 w-full font-mono" autocomplete="off" spellcheck="false"></textarea>
                    <FieldProblem state=add_state field="value"/>
                    <div class="mt-4">
                        <button type="submit" class="btn btn--solid" disabled=move || set.pending().get()>
                            {move || if set.pending().get() { "Saving…" } else { "Save variable" }}
                        </button>
                    </div>
                    <FormOutcome state=add_state/>
                </ActionForm>
            })}
        </section>
    }
}

/// Which panel is open under a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Panel {
    Replace,
    Remove,
}

/// One variable: its name, its value masked until revealed, and the changes the
/// viewer may make. Replace and Remove open a panel under the row rather than inside
/// it, so the row's own controls never move.
#[component]
#[allow(clippy::too_many_arguments)]
fn VariableRow(
    workspace: String,
    environment_id: String,
    name: String,
    can_reveal: bool,
    can_write: bool,
    set: ServerAction<SetVariable>,
    remove: ServerAction<RemoveVariable>,
    last: RwSignal<Option<Change>>,
) -> impl IntoView {
    let panel = RwSignal::new(None::<Panel>);
    let toggle = move |which: Panel| {
        panel.update(|open| {
            *open = if *open == Some(which) {
                None
            } else {
                Some(which)
            }
        });
    };
    // After a successful replace the panel closes, so a saved value does not look
    // like one still waiting to be saved.
    Effect::new(move |_| {
        let saved = last.get() == Some(Change::Replace)
            && matches!(set.value().get(), Some(Ok(ref state)) if state.notice.is_some());
        if saved {
            panel.set(None);
        }
    });

    let shown = RwSignal::new(None::<String>);
    let failed = RwSignal::new(false);
    let reveal = {
        let (workspace, environment_id, name) =
            (workspace.clone(), environment_id.clone(), name.clone());
        move |_| {
            if shown.get_untracked().is_some() {
                shown.set(None);
                return;
            }
            let (workspace, environment_id, name) =
                (workspace.clone(), environment_id.clone(), name.clone());
            leptos::task::spawn_local(async move {
                match reveal_variable(workspace, environment_id, name).await {
                    Ok(Some(value)) => {
                        failed.set(false);
                        shown.set(Some(value));
                    }
                    _ => failed.set(true),
                }
            });
        }
    };

    let link = "text-sm underline decoration-rule hover:decoration-ink";
    let tab = move |which: Panel| {
        move || {
            if panel.get() == Some(which) {
                format!("{link} decoration-ink")
            } else {
                link.to_owned()
            }
        }
    };
    let label = name.clone();
    let panel_view = move || {
        let (workspace, environment_id, name) =
            (workspace.clone(), environment_id.clone(), name.clone());
        match panel.get() {
            Some(Panel::Replace) => Some(view! {
                <ActionForm action=set attr:class="mt-3 border-t border-rule pt-3">
                    <input type="hidden" name="workspace" value=workspace/>
                    <input type="hidden" name="environment_id" value=environment_id/>
                    <input type="hidden" name="name" value=name.clone()/>
                    <label for=format!("replace-{name}") class="block text-sm text-ink-soft">
                        {format!("New value for {name}")}
                    </label>
                    <textarea
                        id=format!("replace-{name}")
                        name="value"
                        rows="2"
                        class="control mt-2 w-full font-mono"
                        autocomplete="off"
                        spellcheck="false"
                    ></textarea>
                    <div class="mt-3 flex items-center gap-3">
                        <button type="submit" class="border border-ink px-4 py-1.5 text-sm transition-colors hover:bg-ink hover:text-paper" disabled=move || set.pending().get()>
                            {move || if set.pending().get() { "Saving…" } else { "Save" }}
                        </button>
                        <button type="button" class="text-sm text-ink-soft hover:text-ink" on:click=move |_| panel.set(None)>
                            "Cancel"
                        </button>
                    </div>
                </ActionForm>
            }.into_any()),
            Some(Panel::Remove) => Some(view! {
                <ActionForm action=remove attr:class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-fail/30 bg-fail/5 px-4 py-3">
                    <input type="hidden" name="workspace" value=workspace/>
                    <input type="hidden" name="environment_id" value=environment_id/>
                    <input type="hidden" name="name" value=name.clone()/>
                    <p class="flex-1 text-sm text-ink">
                        {format!("Remove {name}? Your site keeps it until the next deploy.")}
                    </p>
                    <button type="submit" class="border border-fail bg-fail px-4 py-1.5 text-sm text-paper transition-opacity hover:opacity-90" disabled=move || remove.pending().get()>
                        {move || if remove.pending().get() { "Removing…".to_owned() } else { format!("Remove {name}") }}
                    </button>
                    <button type="button" class="text-sm text-ink-soft hover:text-ink" on:click=move |_| panel.set(None)>
                        "Cancel"
                    </button>
                </ActionForm>
            }.into_any()),
            None => None,
        }
    };

    view! {
        <li class="bg-paper px-4 py-3">
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
                <code class="min-w-[12rem] font-mono text-[0.9375rem] font-semibold">{label}</code>
                <span class="min-w-0 flex-1 truncate font-mono text-sm text-ink-soft">
                    {move || shown.get().map_or_else(|| "••••••••".to_owned(), |value| if value.is_empty() { "(empty)".to_owned() } else { value })}
                </span>
                <div class="flex items-center gap-4">
                    {move || shown.get().map(|value| view! { <CopyButton text=value label="Copy the value"/> })}
                    {can_reveal.then(|| view! {
                        <button type="button" class=link on:click=reveal.clone()>
                            {move || if shown.get().is_some() { "Hide" } else { "Reveal" }}
                        </button>
                    })}
                    {can_write.then(|| view! {
                        <button type="button" class=tab(Panel::Replace) aria-expanded=move || (panel.get() == Some(Panel::Replace)).to_string() on:click=move |_| toggle(Panel::Replace)>
                            "Replace"
                        </button>
                        <button type="button" class="text-sm text-fail underline decoration-rule hover:decoration-fail" aria-expanded=move || (panel.get() == Some(Panel::Remove)).to_string() on:click=move |_| toggle(Panel::Remove)>
                            "Remove"
                        </button>
                    })}
                </div>
            </div>
            {panel_view}
            {move || failed.get().then(|| view! {
                <p class="mt-1 text-sm text-fail" role="alert">"That value could not be shown. Reload and try again."</p>
            })}
        </li>
    }
}
