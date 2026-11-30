//! Managed databases: a project's Databases tab, where one is added and removed, and
//! the workspace's list of all of them.
//!
//! A database is set up by `steward` a few seconds after it is asked for, so while any
//! is still being set up the page checks again every few seconds on its own.

use leptos::prelude::*;

use super::actions::{
    AddDatabase, DatabaseLine, DatabasesView, RemoveDatabase, RestoreDatabase, load_databases,
    load_recovery, load_workspace_databases,
};
use super::copy_button::CopyButton;
use super::kit::{EmptyState, PageHeader, Skeleton};
use super::shell::{ConsoleSection, ConsoleShell, Status, workspace_slug};
use super::workspace::{FieldProblem, FormOutcome, state_of};

/// Reloads `version` every few seconds while `settling` says something is still being
/// set up. Only in the browser.
fn refresh_while(settling: Signal<bool>, version: RwSignal<u32>) {
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if settling.get() {
            set_timeout(
                move || version.update(|n| *n += 1),
                std::time::Duration::from_secs(3),
            );
        }
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = (settling, version);
}

/// A status in words a customer reads.
fn shown_status(status: &str) -> &str {
    match status {
        "requested" | "provisioning" => "setting up",
        "available" => "ready",
        "deleting" => "removing",
        other => other,
    }
}

/// The project page's Databases tab.
#[component]
pub(super) fn DatabasesTab(workspace: Signal<String>, project: Signal<String>) -> impl IntoView {
    let add = ServerAction::<AddDatabase>::new();
    let remove = ServerAction::<RemoveDatabase>::new();
    let restore = ServerAction::<RestoreDatabase>::new();
    let tick = RwSignal::new(0_u32);
    let page = Resource::new(
        move || {
            (
                workspace.get(),
                project.get(),
                add.version().get(),
                remove.version().get(),
                restore.version().get(),
                tick.get(),
            )
        },
        |(workspace, project, ..)| load_databases(workspace, project),
    );
    let settling = Signal::derive(move || {
        page.get()
            .and_then(Result::ok)
            .flatten()
            .is_some_and(|view| view.databases.iter().any(DatabaseLine::settling))
    });
    refresh_while(settling, tick);

    view! {
        <Transition fallback=|| view! { <Skeleton class="h-48 w-full rounded-2xl"/> }>
            {move || Suspend::new(async move {
                let workspace = workspace.get_untracked();
                match page.await.ok().flatten() {
                    None => view! {
                        <p class="text-ink-soft">"Databases are not available for this project."</p>
                    }.into_any(),
                    Some(view) => view! { <Databases workspace view add remove restore/> }.into_any(),
                }
            })}
        </Transition>
    }
}

#[component]
fn Databases(
    workspace: String,
    view: DatabasesView,
    add: ServerAction<AddDatabase>,
    remove: ServerAction<RemoveDatabase>,
    restore: ServerAction<RestoreDatabase>,
) -> impl IntoView {
    let add_state = Signal::derive(move || state_of(add.value().get()));
    let remove_state = Signal::derive(move || state_of(remove.value().get()));
    let DatabasesView {
        environment_id,
        databases,
        can_add,
        can_remove,
        postgres_price,
        valkey_price,
    } = view;

    view! {
        <div class="settings-stack">
            <section class="setting">
                <div class="setting__body">
                    <h3 class="setting__title">"Databases"</h3>
                    <p class="setting__text">
                        "Managed PostgreSQL and Valkey, backed up continuously. Your site reads each one's connection string from its own variable, and nothing else can reach it."
                    </p>
                    <FormOutcome state=remove_state/>
                    {if databases.is_empty() {
                        view! {
                            <div class="mt-5">
                                <EmptyState
                                    compact=true
                                    title="No databases yet"
                                    text="Add one below. It is ready in seconds, and your site restarts with its connection string set."
                                />
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <ul class="row-list mt-5">
                                {databases.into_iter().map(|database| view! {
                                    <DatabaseRow
                                        workspace=workspace.clone()
                                        environment_id=environment_id.clone()
                                        database
                                        can_remove
                                        can_restore=can_add
                                        remove
                                        restore
                                    />
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </div>
                {(!can_add).then(|| view! {
                    <div class="setting__foot">"Adding a database needs the maintainer role."</div>
                })}
            </section>

            {can_add.then(|| view! {
                <ActionForm action=add attr:novalidate=true attr:class="setting">
                    <input type="hidden" name="workspace" value=workspace.clone()/>
                    <input type="hidden" name="environment_id" value=environment_id.clone()/>
                    <div class="setting__body">
                        <h3 class="setting__title">"Add a database"</h3>
                        <div class="mt-4 grid gap-5 sm:grid-cols-[minmax(0,2fr)_minmax(0,3fr)]">
                            <label class="block">
                                <span class="field-label">"Name"</span>
                                <input name="name" placeholder="main" class="control mt-2 h-11 w-full font-mono" autocomplete="off" spellcheck="false"/>
                                <span class="field-hint">"main gives you MAIN_DATABASE_URL."</span>
                                <FieldProblem state=add_state field="name"/>
                            </label>
                            <fieldset class="block">
                                <legend class="field-label">"Kind"</legend>
                                <div class="mt-2 grid gap-2 sm:grid-cols-2">
                                    <label class="choice">
                                        <input type="radio" name="engine" value="postgres" checked=true/>
                                        <span>
                                            <span class="block font-semibold text-ink">"PostgreSQL"</span>
                                            <span class="block text-sm text-ink-soft">"Your app's data"</span>
                                            <span class="mt-1 block text-sm text-ink">{postgres_price}</span>
                                        </span>
                                    </label>
                                    <label class="choice">
                                        <input type="radio" name="engine" value="valkey"/>
                                        <span>
                                            <span class="block font-semibold text-ink">"Valkey"</span>
                                            <span class="block text-sm text-ink-soft">"A Redis-compatible cache"</span>
                                            <span class="mt-1 block text-sm text-ink">{valkey_price}</span>
                                        </span>
                                    </label>
                                </div>
                                <FieldProblem state=add_state field="engine"/>
                            </fieldset>
                        </div>
                        <p class="mt-4 max-w-prose text-sm text-ink-soft">
                            "It is charged by the minute from when it is ready until you remove it, even while your app is asleep or paused."
                        </p>
                        <FormOutcome state=add_state/>
                    </div>
                    <div class="setting__foot">
                        <span>"Your site restarts once it is ready."</span>
                        <button type="submit" class="btn btn--solid h-9 px-4" disabled=move || add.pending().get()>
                            {move || if add.pending().get() { "Adding…" } else { "Add database" }}
                        </button>
                    </div>
                </ActionForm>
            })}
        </div>
    }
}

#[component]
fn DatabaseRow(
    workspace: String,
    environment_id: String,
    database: DatabaseLine,
    can_remove: bool,
    can_restore: bool,
    remove: ServerAction<RemoveDatabase>,
    restore: ServerAction<RestoreDatabase>,
) -> impl IntoView {
    let confirming = RwSignal::new(false);
    let recovering = RwSignal::new(false);
    let restorable = database.engine == "PostgreSQL" && database.status == "available";
    let recovery_panel = {
        let (workspace, environment_id, id) = (
            workspace.clone(),
            environment_id.clone(),
            database.id.clone(),
        );
        move || {
            recovering.get().then(|| {
                view! {
                    <RecoveryPanel
                        workspace=workspace.clone()
                        environment_id=environment_id.clone()
                        database_id=id.clone()
                        can_restore
                        restore
                    />
                }
            })
        }
    };
    let DatabaseLine {
        id,
        name,
        engine,
        status,
        variable,
        prefix_variable,
        failure,
        added,
        ..
    } = database;
    let label = name.clone();

    view! {
        <li class="bg-paper px-4 py-3">
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
                <span class="clip basis-full sm:min-w-[10rem] sm:basis-auto">
                    <span class="block font-mono text-[0.9375rem] font-semibold">{label}</span>
                    <span class="block text-sm text-ink-faint">{format!("{engine} · added {added}")}</span>
                </span>
                <span class="shrink-0 sm:w-28"><Status status=shown_status(&status).to_owned()/></span>
                <span class="flex min-w-0 basis-full items-center gap-2 sm:flex-1">
                    <code class="clip font-mono text-sm text-ink-soft">{variable.clone()}</code>
                    <CopyButton text=variable label="Copy the variable name"/>
                </span>
                {restorable.then(|| view! {
                    <button
                        type="button"
                        class="text-sm underline decoration-rule hover:decoration-ink"
                        aria-expanded=move || recovering.get().to_string()
                        on:click=move |_| recovering.update(|open| *open = !*open)
                    >
                        "Backups"
                    </button>
                })}
                {can_remove.then(|| view! {
                    <button
                        type="button"
                        class="text-sm text-fail underline decoration-rule hover:decoration-fail"
                        aria-expanded=move || confirming.get().to_string()
                        on:click=move |_| confirming.update(|open| *open = !*open)
                    >
                        "Remove"
                    </button>
                })}
            </div>
            {prefix_variable.map(|prefix| view! {
                <p class="mt-1 text-sm text-ink-faint">
                    "Keys must start with the prefix in "
                    <code class="font-mono">{prefix}</code>
                    "."
                </p>
            })}
            {failure.map(|reason| view! {
                <p class="mt-1 text-sm text-fail" role="alert">{reason}</p>
            })}
            {recovery_panel}
            {move || confirming.get().then(|| {
                let (workspace, environment_id, id, name) =
                    (workspace.clone(), environment_id.clone(), id.clone(), name.clone());
                view! {
                    <ActionForm action=remove attr:class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-fail/30 bg-fail/5 px-4 py-3 [overflow-wrap:anywhere]">
                        <input type="hidden" name="workspace" value=workspace/>
                        <input type="hidden" name="environment_id" value=environment_id/>
                        <input type="hidden" name="database_id" value=id/>
                        <p class="basis-full text-sm text-ink sm:flex-1">
                            {format!("Remove {name}? Everything in it is deleted, and this cannot be undone.")}
                        </p>
                        <button type="submit" class="border border-fail bg-fail px-4 py-1.5 text-sm text-paper transition-opacity hover:opacity-90" disabled=move || remove.pending().get()>
                            {move || if remove.pending().get() { "Removing…".to_owned() } else { format!("Remove {name}") }}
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

/// A database's backups, the moments it can be restored to, and a restore form that
/// always lands in a new database.
#[component]
fn RecoveryPanel(
    workspace: String,
    environment_id: String,
    database_id: String,
    can_restore: bool,
    restore: ServerAction<RestoreDatabase>,
) -> impl IntoView {
    let state = Signal::derive(move || state_of(restore.value().get()));
    let recovery = {
        let (workspace, database_id) = (workspace.clone(), database_id.clone());
        Resource::new(
            move || restore.version().get(),
            move |_| load_recovery(workspace.clone(), database_id.clone()),
        )
    };

    view! {
        <div class="mt-3 rounded-md border border-rule px-4 py-3">
            <Suspense fallback=|| view! { <p class="text-sm text-ink-faint">"Loading backups…"</p> }>
                {move || {
                    let (workspace, environment_id, database_id) =
                        (workspace.clone(), environment_id.clone(), database_id.clone());
                    Suspend::new(async move {
                        let Some(found) = recovery.await.ok().flatten() else {
                            return view! { <p class="text-sm text-ink-faint">"Backups are not available."</p> }.into_any();
                        };
                        let window = match &found.earliest {
                            Some(earliest) => format!("Can be restored to any minute from {earliest} until now. Times are GMT, Accra's time."),
                            None => "No backup has completed yet. The first runs tonight at 01:30 GMT, and from then this database can be restored to any minute since.".to_owned(),
                        };
                        view! {
                            <p class="text-sm text-ink-soft">{window}</p>
                            {(can_restore && found.earliest_input.is_some()).then(|| view! {
                                <p class="mt-2 max-w-prose text-sm text-ink-soft">
                                    {format!("The new database costs {}, on top of this one. Both are charged until you remove them, even while your app is asleep or paused.", found.price)}
                                </p>
                                <ActionForm action=restore attr:class="mt-3 flex flex-wrap items-end gap-3">
                                    <input type="hidden" name="workspace" value=workspace.clone()/>
                                    <input type="hidden" name="environment_id" value=environment_id.clone()/>
                                    <input type="hidden" name="database_id" value=database_id.clone()/>
                                    <label class="block">
                                        <span class="field-label">"Restore to"</span>
                                        <input
                                            type="datetime-local"
                                            name="at"
                                            min=found.earliest_input.clone()
                                            max=found.now_input.clone()
                                            value=found.now_input.clone()
                                            class="control mt-2 h-10 max-w-full font-mono"
                                        />
                                    </label>
                                    <button type="submit" class="btn btn--solid h-10 px-4" disabled=move || restore.pending().get()>
                                        {move || if restore.pending().get() { "Starting…" } else { "Restore into a new database" }}
                                    </button>
                                </ActionForm>
                                <FieldProblem state field="at"/>
                                <FormOutcome state/>
                            })}
                            {(!found.restores.is_empty()).then(|| view! {
                                <h4 class="mt-4 text-sm font-semibold text-ink">"Restores"</h4>
                                <ul class="mt-1 text-sm text-ink-soft">
                                    {found.restores.iter().map(|(into, to, status)| view! {
                                        <li>{format!("Into {into}, as it was at {to}: {status}")}</li>
                                    }).collect_view()}
                                </ul>
                            })}
                            {(!found.backups.is_empty()).then(|| view! {
                                <h4 class="mt-4 text-sm font-semibold text-ink">"Backups"</h4>
                                <ul class="mt-1 text-sm text-ink-soft">
                                    {found.backups.iter().take(7).map(|(when, size)| view! {
                                        <li>{format!("{when} · {size}")}</li>
                                    }).collect_view()}
                                </ul>
                            })}
                        }.into_any()
                    })
                }}
            </Suspense>
        </div>
    }
}

/// Every database in the workspace, each linking to its project.
#[component]
pub fn DatabasesPage() -> impl IntoView {
    let slug = workspace_slug();
    let tick = RwSignal::new(0_u32);
    let list = Resource::new(
        move || (slug.get(), tick.get()),
        |(slug, _)| load_workspace_databases(slug),
    );
    let settling = Signal::derive(move || {
        list.get()
            .and_then(Result::ok)
            .flatten()
            .is_some_and(|rows| rows.iter().any(DatabaseLine::settling))
    });
    refresh_while(settling, tick);

    view! {
        <ConsoleShell active=ConsoleSection::Databases>
            <div class="console__body pt-8">
                <PageHeader
                    title="Databases"
                    description="Managed PostgreSQL and Valkey for your projects. Each belongs to one project, and only that project can reach it."
                />
                <Transition fallback=|| view! { <Skeleton class="h-48 w-full rounded-2xl"/> }>
                    {move || Suspend::new(async move {
                        let workspace = slug.get_untracked();
                        match list.await.ok().flatten() {
                            None => view! { <p class="text-ink-soft">"Databases are not available."</p> }.into_any(),
                            Some(rows) if rows.is_empty() => view! {
                                <EmptyState
                                    title="No databases yet"
                                    text="Open a project and add one from its Databases tab. Your site gets its connection string as a variable."
                                    action_href=format!("/{workspace}/projects")
                                    action_label="Your projects"
                                />
                            }.into_any(),
                            Some(rows) => view! {
                                <ul class="row-list">
                                    {rows.into_iter().map(|row| {
                                        let (project_slug, project_name) = row.project.clone().unwrap_or_default();
                                        let href = format!("/{workspace}/projects/{project_slug}/databases");
                                        view! {
                                            <li class="bg-paper">
                                                <a href=href class="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3 hover:bg-paper-deep">
                                                    <span class="clip basis-full sm:min-w-[10rem] sm:basis-auto">
                                                        <span class="block font-mono text-[0.9375rem] font-semibold text-ink">{row.name.clone()}</span>
                                                        <span class="block text-sm text-ink-faint">{format!("{} · {}", row.engine, project_name)}</span>
                                                    </span>
                                                    <span class="shrink-0 sm:w-28"><Status status=shown_status(&row.status).to_owned()/></span>
                                                    <code class="clip basis-full font-mono text-sm text-ink-soft sm:flex-1">{row.variable.clone()}</code>
                                                    <span class="text-sm text-ink-faint">{format!("added {}", row.added)}</span>
                                                </a>
                                            </li>
                                        }
                                    }).collect_view()}
                                </ul>
                            }.into_any(),
                        }
                    })}
                </Transition>
            </div>
        </ConsoleShell>
    }
}
