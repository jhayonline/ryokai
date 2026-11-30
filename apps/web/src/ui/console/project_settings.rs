//! A project's settings: the branch and folder it builds, and its environment
//! variables, which are listed by name and revealed one at a time.

use leptos::prelude::*;

use super::actions::{
    ChangeCheckValue, DeployEnvironment, ProjectSettingsView, RemoveVariable, SaveBuildSettings,
    SetVariable, VariablesView, load_project_settings, reveal_variable,
};
use super::copy_button::CopyButton;
use super::kit::EmptyState;
use super::new_project::GithubMark;
use super::workspace::{FieldProblem, FormOutcome, state_of};
use crate::ui::auth::actions::FormState;

/// The project page's Settings tab: what it builds and its variables.
#[component]
pub(super) fn SettingsTab(workspace: Signal<String>, project: Signal<String>) -> impl IntoView {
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
    let check_value = ServerAction::<ChangeCheckValue>::new();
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
                check_value.version().get(),
            )
        },
        |(workspace, project, ..)| load_project_settings(workspace, project),
    );

    view! {
        // A transition, so a saved change refreshes the tab without tearing it down and
        // losing the message that says what was saved.
        <Transition>
            {move || Suspend::new(async move {
                let workspace = workspace.get_untracked();
                match page.await.ok().flatten() {
                    None => view! {
                        <p class="text-ink-soft">"These settings are not available."</p>
                    }.into_any(),
                    Some(settings) => view! {
                        <div class="settings-stack">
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
                                {settings.variables.clone().map(|variables| view! {
                                    <CheckValuesSection
                                        workspace=workspace.clone()
                                        environment_id=settings.environment_id.clone()
                                        names=variables.check_names
                                        can_write=variables.can_write
                                        change=check_value
                                    />
                                })}
                        </div>
                    }.into_any(),
                }
            })}
        </Transition>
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
            <a href=href target="_blank" rel="noopener" class="source-chip">
                <GithubMark/>
                <span class="truncate">{repository}</span>
            </a>
        }
    });
    let folder_shown = if settings.root_directory.is_empty() {
        "the repository root".to_owned()
    } else {
        settings.root_directory.clone()
    };

    let check_shown = if settings.release_check_path.is_empty() {
        "None".to_owned()
    } else {
        settings.release_check_path.clone()
    };

    if !settings.can_change_build {
        return view! {
            <section class="setting">
                <div class="setting__body">
                    <h2 class="setting__title">"Build and deploy"</h2>
                    <p class="setting__text">"Where Ryokai reads this project's code from, and what it builds."</p>
                    <div class="mt-4">{repository}</div>
                    <dl class="mt-5 grid gap-4 sm:grid-cols-2">
                        <div><dt class="field-label">"Branch"</dt><dd class="mt-1 font-mono text-ink">{settings.branch.clone()}</dd></div>
                        <div><dt class="field-label">"Folder"</dt><dd class="mt-1 font-mono text-ink">{folder_shown}</dd></div>
                        <div><dt class="field-label">"Release check page"</dt><dd class="mt-1 font-mono text-ink">{check_shown}</dd></div>
                    </dl>
                </div>
                <div class="setting__foot">"Changing these needs the engineer role or above."</div>
            </section>
        }
        .into_any();
    }

    view! {
        <ActionForm action=build attr:novalidate=true attr:class="setting">
            <input type="hidden" name="workspace" value=workspace/>
            <input type="hidden" name="environment_id" value=settings.environment_id.clone()/>
            <div class="setting__body">
                <h2 class="setting__title">"Build and deploy"</h2>
                <p class="setting__text">"Where Ryokai reads this project's code from, and what it builds."</p>
                <div class="mt-4">{repository}</div>
                <div class="mt-5 grid gap-5 sm:grid-cols-2">
                    <label class="block">
                        <span class="field-label">"Branch"</span>
                        <input name="branch" value=settings.branch.clone() class="control mt-2 h-11 w-full font-mono" autocomplete="off" spellcheck="false"/>
                        <span class="field-hint">"Every push to it deploys."</span>
                        <FieldProblem state field="branch"/>
                    </label>
                    <label class="block">
                        <span class="field-label">"Folder"</span>
                        <input
                            name="root_directory"
                            value=settings.root_directory.clone()
                            placeholder="The repository root"
                            class="control mt-2 h-11 w-full font-mono"
                            autocomplete="off"
                            spellcheck="false"
                        />
                        <span class="field-hint">"Where the site lives, such as apps/web."</span>
                        <FieldProblem state field="root_directory"/>
                    </label>
                    <label class="block sm:col-span-2">
                        <span class="field-label">"Release check page"</span>
                        <input
                            name="release_check_path"
                            value=settings.release_check_path.clone()
                            placeholder="/ready"
                            class="control mt-2 h-11 w-full font-mono"
                            autocomplete="off"
                            spellcheck="false"
                        />
                        <span class="field-hint">
                            "Before your site switches to a new version, Ryokai starts a private copy and asks it for this page. Have the page use your database and the other services you rely on, and answer 200 if they all work or 503 if any does not. It has 10 seconds to answer. A redirect counts as working, so it must not need signing in. Without a page, Ryokai can only tell that your app starts, and a wrong password could still go live."
                        </span>
                        <FieldProblem state field="release_check_path"/>
                    </label>
                </div>
                <FormOutcome state/>
            </div>
            <div class="setting__foot">
                <span>"Takes effect on the next deploy."</span>
                <button type="submit" class="btn btn--solid h-9 px-4" disabled=move || build.pending().get()>
                    {move || if build.pending().get() { "Saving…" } else { "Save" }}
                </button>
            </div>
        </ActionForm>
    }
    .into_any()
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
        check_names: _,
    } = variables;
    let (deploy_workspace, deploy_environment) = (workspace.clone(), environment_id.clone());

    view! {
        <section class="setting">
            <div class="setting__body">
            <div class="flex flex-wrap items-baseline justify-between gap-2">
                <h2 class="setting__title">"Environment variables"</h2>
                {updated.map(|when| view! { <span class="text-sm text-ink-faint">{format!("Changed {when}")}</span> })}
            </div>
            <p class="setting__text">
                "Read by your site as ordinary environment variables, and encrypted when saved."
            </p>

            <FormOutcome state=row_state/>
            {move || changed.get().filter(|()| can_deploy).map(|()| {
                let (workspace, environment_id) = (deploy_workspace.clone(), deploy_environment.clone());
                view! {
                    <ActionForm action=deploy attr:class="mt-3">
                        <input type="hidden" name="workspace" value=workspace/>
                        <input type="hidden" name="environment_id" value=environment_id/>
                        <button type="submit" class="btn btn--ghost h-9 px-4" disabled=move || deploy.pending().get()>
                            {move || if deploy.pending().get() { "Deploying…" } else { "Deploy now" }}
                        </button>
                    </ActionForm>
                    <FormOutcome state=deploy_state/>
                }
            })}

            {if names.is_empty() {
                view! {
                    <div class="mt-5">
                        <EmptyState
                            compact=true
                            title="No variables yet"
                            text="Add API keys and settings your site reads at runtime. They're encrypted when saved."
                        />
                    </div>
                }.into_any()
            } else {
                view! {
                    <ul class="row-list mt-5">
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

            </div>
            {(!can_write).then(|| view! {
                <div class="setting__foot">"Changing variables needs the maintainer role."</div>
            })}
        </section>

        {can_write.then(|| view! {
            <ActionForm action=set node_ref=add_form attr:novalidate=true attr:class="setting">
                <input type="hidden" name="workspace" value=workspace.clone()/>
                <input type="hidden" name="environment_id" value=environment_id.clone()/>
                <div class="setting__body">
                    <h2 class="setting__title">"Add a variable"</h2>
                    <div class="mt-4 grid gap-5 sm:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
                        <label class="block">
                            <span class="field-label">"Name"</span>
                            <input name="name" placeholder="API_URL" class="control mt-2 h-11 w-full font-mono" autocomplete="off" spellcheck="false"/>
                            <FieldProblem state=add_state field="name"/>
                        </label>
                        <label class="block">
                            <span class="field-label">"Value"</span>
                            <textarea name="value" rows="1" class="control mt-2 min-h-11 w-full py-2.5 font-mono" autocomplete="off" spellcheck="false"></textarea>
                            <FieldProblem state=add_state field="value"/>
                        </label>
                    </div>
                    <FormOutcome state=add_state/>
                </div>
                <div class="setting__foot">
                    <span>"Encrypted when saved. Takes effect on the next deploy."</span>
                    <button type="submit" class="btn btn--solid h-9 px-4" disabled=move || set.pending().get()>
                        {move || if set.pending().get() { "Saving…" } else { "Save variable" }}
                    </button>
                </div>
            </ActionForm>
        })}
    }
}

/// Values that only release checks use, and what a check can still change without them.
#[component]
fn CheckValuesSection(
    workspace: String,
    environment_id: String,
    names: Vec<String>,
    can_write: bool,
    change: ServerAction<ChangeCheckValue>,
) -> impl IntoView {
    let state = Signal::derive(move || state_of(change.value().get()));
    let rows = names
        .into_iter()
        .map(|name| {
            view! {
                <CheckValueRow
                    workspace=workspace.clone()
                    environment_id=environment_id.clone()
                    name
                    can_write
                    change
                />
            }
        })
        .collect_view();

    view! {
        <section class="setting">
            <div class="setting__body">
                <h2 class="setting__title">"Values for release checks"</h2>
                <p class="setting__text">
                    "Before your site switches to a new version, Ryokai starts a private copy of it, which runs your start-up code. Databases Ryokai hosts are copied for this and its caches start empty, so nothing there changes if the check fails."
                </p>
                <p class="setting__text mt-3">
                    "Everything else is real: a check can change a database hosted elsewhere, send emails or take payments. Add test values for those below. Use a test database that you reset between checks. Your code can also see "
                    <code class="font-mono">"RYOKAI_RELEASE_CHECK=1"</code>
                    " and skip that work. A check does not test any value you replace here."
                </p>
                <ul class="row-list mt-5">{rows}</ul>
                {can_write.then(|| view! {
                    <ActionForm action=change attr:novalidate=true attr:class="mt-5">
                        <input type="hidden" name="workspace" value=workspace.clone()/>
                        <input type="hidden" name="environment_id" value=environment_id.clone()/>
                        <input type="hidden" name="removing" value="false"/>
                        <div class="grid gap-5 sm:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
                            <label class="block">
                                <span class="field-label">"Name"</span>
                                <input name="name" placeholder="DATABASE_URL" class="control mt-2 h-11 w-full font-mono" autocomplete="off" spellcheck="false"/>
                                <FieldProblem state field="name"/>
                            </label>
                            <label class="block">
                                <span class="field-label">"Value in checks"</span>
                                <textarea name="value" rows="1" class="control mt-2 min-h-11 w-full py-2.5 font-mono" autocomplete="off" spellcheck="false"></textarea>
                                <FieldProblem state field="value"/>
                            </label>
                        </div>
                        <button type="submit" class="btn btn--solid mt-4 h-9 px-4" disabled=move || change.pending().get()>
                            {move || if change.pending().get() { "Saving…" } else { "Save check value" }}
                        </button>
                    </ActionForm>
                })}
                <FormOutcome state/>
            </div>
            <div class="setting__foot">
                {if can_write {
                    "Encrypted when saved, and cannot be shown again. Never used by your live site."
                } else {
                    "Changing these needs the maintainer role."
                }}
            </div>
        </section>
    }
}

/// One check value. Its value cannot be shown again, so removing it asks first.
#[component]
fn CheckValueRow(
    workspace: String,
    environment_id: String,
    name: String,
    can_write: bool,
    change: ServerAction<ChangeCheckValue>,
) -> impl IntoView {
    let confirming = RwSignal::new(false);
    let label = name.clone();
    let remove_label = format!("Remove the check value of {name}");

    view! {
        <li class="bg-paper px-4 py-3">
            <div class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2">
                <code class="clip font-mono text-[0.9375rem] font-semibold">{label}</code>
                {can_write.then(|| view! {
                    <button
                        type="button"
                        class="text-sm text-fail underline decoration-rule hover:decoration-fail"
                        aria-label=remove_label
                        aria-expanded=move || confirming.get().to_string()
                        on:click=move |_| confirming.update(|open| *open = !*open)
                    >
                        "Remove"
                    </button>
                })}
            </div>
            {move || confirming.get().then(|| {
                let (workspace, environment_id, name) =
                    (workspace.clone(), environment_id.clone(), name.clone());
                let question = format!(
                    "Remove the check value of {name}? Checks will use the real value, if there is one. This value cannot be shown again."
                );
                view! {
                    <ActionForm action=change attr:class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-fail/30 bg-fail/5 px-4 py-3 [overflow-wrap:anywhere]">
                        <input type="hidden" name="workspace" value=workspace/>
                        <input type="hidden" name="environment_id" value=environment_id/>
                        <input type="hidden" name="name" value=name.clone()/>
                        <input type="hidden" name="value" value=""/>
                        <input type="hidden" name="removing" value="true"/>
                        <p class="basis-full text-sm text-ink sm:flex-1">{question}</p>
                        <button type="submit" class="btn btn--danger btn--wrap" disabled=move || change.pending().get()>
                            {move || if change.pending().get() { "Removing…".to_owned() } else { format!("Remove {name}") }}
                        </button>
                        <button type="button" class="text-sm text-ink-soft hover:text-ink" on:click=move |_| confirming.set(false)>
                            "Cancel"
                        </button>
                    </ActionForm>
                }
            })}
        </li>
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
                <ActionForm action=remove attr:class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-fail/30 bg-fail/5 px-4 py-3 [overflow-wrap:anywhere]">
                    <input type="hidden" name="workspace" value=workspace/>
                    <input type="hidden" name="environment_id" value=environment_id/>
                    <input type="hidden" name="name" value=name.clone()/>
                    <p class="basis-full text-sm text-ink sm:flex-1">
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
                <code class="clip basis-full font-mono text-[0.9375rem] font-semibold sm:min-w-[12rem] sm:basis-auto">{label}</code>
                <span class="clip basis-full font-mono text-sm text-ink-soft sm:flex-1">
                    {move || shown.get().map_or_else(|| "••••••••".to_owned(), |value| if value.is_empty() { "(empty)".to_owned() } else { value })}
                </span>
                <div class="flex flex-wrap items-center gap-x-4">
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
