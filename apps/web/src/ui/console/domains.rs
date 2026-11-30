//! A customer's own domains: a project's Domains tab, where one is added with the
//! exact records to create at the registrar, and the workspace's list of them all.
//!
//! The controller looks for the TXT record about once a minute and then asks for a
//! certificate, so while any domain is still on its way the page checks again on its
//! own.

use leptos::prelude::*;

use super::actions::{
    AddDomain, DomainLine, DomainsView, MakeDomainPrimary, RemoveDomain, load_domains,
    load_workspace_domains,
};
use super::copy_button::CopyButton;
use super::kit::{EmptyState, PageHeader, Skeleton};
use super::shell::{ConsoleSection, ConsoleShell, Status, workspace_slug};
use super::workspace::{FieldProblem, FormOutcome, state_of};

/// Reloads `version` every few seconds while `settling` says something is still on
/// its way. Only in the browser.
fn refresh_while(settling: Signal<bool>, version: RwSignal<u32>) {
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if settling.get() {
            set_timeout(
                move || version.update(|n| *n += 1),
                std::time::Duration::from_secs(10),
            );
        }
    });
    #[cfg(not(feature = "hydrate"))]
    let _ = (settling, version);
}

/// The project page's Domains tab.
#[component]
pub(super) fn DomainsTab(workspace: Signal<String>, project: Signal<String>) -> impl IntoView {
    let add = ServerAction::<AddDomain>::new();
    let remove = ServerAction::<RemoveDomain>::new();
    let primary = ServerAction::<MakeDomainPrimary>::new();
    let tick = RwSignal::new(0_u32);
    let page = Resource::new(
        move || {
            (
                workspace.get(),
                project.get(),
                add.version().get(),
                remove.version().get(),
                primary.version().get(),
                tick.get(),
            )
        },
        |(workspace, project, ..)| load_domains(workspace, project),
    );
    let settling = Signal::derive(move || {
        page.get()
            .and_then(Result::ok)
            .flatten()
            .is_some_and(|view| view.domains.iter().any(DomainLine::settling))
    });
    refresh_while(settling, tick);

    view! {
        <Transition fallback=|| view! { <Skeleton class="h-48 w-full rounded-2xl"/> }>
            {move || Suspend::new(async move {
                let workspace = workspace.get_untracked();
                match page.await.ok().flatten() {
                    None => view! {
                        <p class="text-ink-soft">"Domains are not available for this project."</p>
                    }.into_any(),
                    Some(view) => view! { <Domains workspace view add remove primary/> }.into_any(),
                }
            })}
        </Transition>
    }
}

#[component]
fn Domains(
    workspace: String,
    view: DomainsView,
    add: ServerAction<AddDomain>,
    remove: ServerAction<RemoveDomain>,
    primary: ServerAction<MakeDomainPrimary>,
) -> impl IntoView {
    let add_state = Signal::derive(move || state_of(add.value().get()));
    let row_state = Signal::derive(move || {
        let removed = state_of(remove.value().get());
        if removed.notice.is_some() || !removed.problems.is_empty() {
            removed
        } else {
            state_of(primary.value().get())
        }
    });
    let DomainsView {
        environment_id,
        target,
        domains,
        can_change,
    } = view;
    let can_add = can_change && target.is_some();

    view! {
        <div class="settings-stack">
            <section class="setting">
                <div class="setting__body">
                    <h2 class="setting__title">"Domains"</h2>
                    <p class="setting__text">
                        "Serve this project on a domain you own. Add it here, create the records shown at your registrar, and it is live with HTTPS once they are found, usually within minutes."
                    </p>
                    <FormOutcome state=row_state/>
                    {if domains.is_empty() {
                        view! {
                            <div class="mt-5">
                                <EmptyState
                                    compact=true
                                    title="No domains yet"
                                    text=if target.is_some() {
                                        "Add one below, such as www.yourshop.com.gh."
                                    } else {
                                        "Deploy this project first: a domain points at its Ryokai address."
                                    }
                                />
                            </div>
                        }.into_any()
                    } else {
                        view! {
                            <ul class="mt-5 flex flex-col gap-3">
                                {domains.into_iter().map(|domain| view! {
                                    <DomainCard
                                        workspace=workspace.clone()
                                        environment_id=environment_id.clone()
                                        domain
                                        can_change
                                        remove
                                        primary
                                    />
                                }).collect_view()}
                            </ul>
                        }.into_any()
                    }}
                </div>
                {(!can_change).then(|| view! {
                    <div class="setting__foot">"Adding a domain needs the maintainer role."</div>
                })}
            </section>

            {can_add.then(|| view! {
                <ActionForm action=add attr:novalidate=true attr:class="setting">
                    <input type="hidden" name="workspace" value=workspace.clone()/>
                    <input type="hidden" name="environment_id" value=environment_id.clone()/>
                    <div class="setting__body">
                        <h2 class="setting__title">"Add a domain"</h2>
                        <label class="mt-4 block max-w-xl">
                            <span class="field-label">"Domain"</span>
                            <input name="hostname" placeholder="www.yourshop.com.gh" class="control mt-2 h-11 w-full font-mono" autocomplete="off" spellcheck="false" inputmode="url"/>
                            <span class="field-hint">"A name you control at your registrar. Pasting a full address is fine."</span>
                            <FieldProblem state=add_state field="hostname"/>
                        </label>
                        <FormOutcome state=add_state/>
                    </div>
                    <div class="setting__foot">
                        <span>"You'll get the exact records to add."</span>
                        <button type="submit" class="btn btn--solid h-9 px-4" disabled=move || add.pending().get()>
                            {move || if add.pending().get() { "Adding…" } else { "Add domain" }}
                        </button>
                    </div>
                </ActionForm>
            })}
        </div>
    }
}

#[component]
fn DomainCard(
    workspace: String,
    environment_id: String,
    domain: DomainLine,
    can_change: bool,
    remove: ServerAction<RemoveDomain>,
    primary: ServerAction<MakeDomainPrimary>,
) -> impl IntoView {
    let confirming = RwSignal::new(false);
    let DomainLine {
        id,
        hostname,
        status,
        primary: is_primary,
        verified,
        failure,
        checked,
        records,
        ..
    } = domain;
    let href = format!("https://{hostname}");
    let (primary_workspace, primary_environment, primary_id) =
        (workspace.clone(), environment_id.clone(), id.clone());
    let name = hostname.clone();

    view! {
        <li class="rounded-xl border border-rule bg-paper px-4 py-4">
            <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
                <span class="clip basis-full sm:flex-1">
                    {if verified {
                        view! { <a href=href target="_blank" rel="noopener" class="touch-link font-mono text-[0.9375rem] font-semibold text-ink hover:underline">{hostname.clone()}</a> }.into_any()
                    } else {
                        view! { <span class="font-mono text-[0.9375rem] font-semibold text-ink">{hostname.clone()}</span> }.into_any()
                    }}
                    {is_primary.then(|| view! { <span class="ml-2 text-sm text-cedi">"primary"</span> })}
                    {checked.filter(|_| !verified).map(|checked| view! {
                        <span class="block text-sm text-ink-faint">{checked}</span>
                    })}
                </span>
                <Status status=status.clone()/>
                {(can_change && verified && !is_primary).then(|| view! {
                    <ActionForm action=primary>
                        <input type="hidden" name="workspace" value=primary_workspace.clone()/>
                        <input type="hidden" name="environment_id" value=primary_environment.clone()/>
                        <input type="hidden" name="domain_id" value=primary_id.clone()/>
                        <button type="submit" class="text-sm underline decoration-rule hover:decoration-ink">"Make primary"</button>
                    </ActionForm>
                })}
                {can_change.then(|| view! {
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

            {failure.map(|reason| view! { <p class="mt-2 text-sm text-fail" role="alert">{reason}</p> })}

            {(!verified).then(|| view! {
                <div class="mt-4">
                    <p class="text-sm text-ink-soft">"Add these at your registrar. The TXT record proves the domain is yours; the other points it here."</p>
                    <div class="mt-3">
                        // The roles keep it a table for a screen reader on a phone, where
                        // each record is stacked so nothing is off to the side.
                        <table role="table" class="records">
                            <thead role="rowgroup">
                                <tr role="row">
                                    <th role="columnheader">"Type"</th>
                                    <th role="columnheader">"Name"</th>
                                    <th role="columnheader">"Value"</th>
                                </tr>
                            </thead>
                            <tbody role="rowgroup">
                                {records.into_iter().map(|(kind, name, value)| view! {
                                    <tr role="row">
                                        <td role="cell" class="font-semibold text-ink">{kind}</td>
                                        <td role="cell">
                                            <span class="records__label" aria-hidden="true">"Name"</span>
                                            <span class="flex items-center gap-2">
                                                <code class="break-all font-mono text-ink">{name.clone()}</code>
                                                <CopyButton text=name label="Copy the record name"/>
                                            </span>
                                        </td>
                                        <td role="cell">
                                            <span class="records__label" aria-hidden="true">"Value"</span>
                                            <span class="flex items-center gap-2">
                                                <code class="break-all font-mono text-ink">{value.clone()}</code>
                                                <CopyButton text=value label="Copy the record value"/>
                                            </span>
                                        </td>
                                    </tr>
                                }).collect_view()}
                            </tbody>
                        </table>
                    </div>
                    <p class="mt-2 text-sm text-ink-faint">"Some registrars add your domain to the name for you: if yours does, enter only the part before it."</p>
                </div>
            })}

            {move || confirming.get().then(|| {
                let (workspace, environment_id, id, name) =
                    (workspace.clone(), environment_id.clone(), id.clone(), name.clone());
                view! {
                    <ActionForm action=remove attr:class="mt-3 flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-fail/30 bg-fail/5 px-4 py-3 [overflow-wrap:anywhere]">
                        <input type="hidden" name="workspace" value=workspace/>
                        <input type="hidden" name="environment_id" value=environment_id/>
                        <input type="hidden" name="domain_id" value=id/>
                        <p class="basis-full text-sm text-ink sm:flex-1">{format!("Remove {name}? It stops being served.")}</p>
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

/// Every domain in the workspace, each linking to its project.
#[component]
pub fn DomainsPage() -> impl IntoView {
    let slug = workspace_slug();
    let tick = RwSignal::new(0_u32);
    let list = Resource::new(
        move || (slug.get(), tick.get()),
        |(slug, _)| load_workspace_domains(slug),
    );
    let settling = Signal::derive(move || {
        list.get()
            .and_then(Result::ok)
            .flatten()
            .is_some_and(|rows| rows.iter().any(DomainLine::settling))
    });
    refresh_while(settling, tick);

    view! {
        <ConsoleShell active=ConsoleSection::Domains>
            <div class="console__body pt-8">
                <PageHeader
                    title="Domains"
                    description="Your own domains, each serving one project over HTTPS once you've proved it's yours."
                />
                <Transition fallback=|| view! { <Skeleton class="h-48 w-full rounded-2xl"/> }>
                    {move || Suspend::new(async move {
                        let workspace = slug.get_untracked();
                        match list.await.ok().flatten() {
                            None => view! { <p class="text-ink-soft">"Domains are not available."</p> }.into_any(),
                            Some(rows) if rows.is_empty() => view! {
                                <EmptyState
                                    title="No domains yet"
                                    text="Open a project and add one from its Domains tab. You'll get the exact records to add at your registrar."
                                    action_href=format!("/{workspace}/projects")
                                    action_label="Your projects"
                                />
                            }.into_any(),
                            Some(rows) => view! {
                                <ul class="row-list">
                                    {rows.into_iter().map(|row| {
                                        let (project_slug, project_name) = row.project.clone().unwrap_or_default();
                                        let href = format!("/{workspace}/projects/{project_slug}/domains");
                                        view! {
                                            <li class="bg-paper">
                                                <a href=href class="flex flex-wrap items-center gap-x-4 gap-y-2 px-4 py-3 hover:bg-paper-deep">
                                                    <span class="clip basis-full sm:flex-1">
                                                        <span class="block font-mono text-[0.9375rem] font-semibold text-ink">{row.hostname.clone()}</span>
                                                        <span class="block text-sm text-ink-faint">{project_name}</span>
                                                    </span>
                                                    {row.primary.then(|| view! { <span class="text-sm text-cedi">"primary"</span> })}
                                                    <Status status=row.status.clone()/>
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
