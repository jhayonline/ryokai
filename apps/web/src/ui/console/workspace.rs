use leptos::prelude::*;

use super::actions::{
    ChangeRole, InviteMember, RemoveMember, RenameWorkspace, SignOutEverywhere, TeamMember,
    load_settings, load_team,
};
use super::art::Art;
use super::copy_button::CopyButton;
use super::kit::{EmptyState, PageHeader};
use super::shell::{ConsoleSection, ConsoleShell, workspace_slug};
use crate::ui::auth::actions::FormState;

#[component]
pub fn UsagePage() -> impl IntoView {
    view! {
        <ConsoleShell active=ConsoleSection::Usage>
            <div class="console__body pt-8">
                <PageHeader
                    title="Usage"
                    description="What this workspace's sites use, measured by the minute and shown in cedis."
                />
                <EmptyState
                    title="Usage starts when metering does"
                    text="Nothing is being measured or charged yet. Once it is, this page shows what each site has used this month, and what it's likely to come to, before any money moves."
                />
                <section class="mt-8">
                    <div class="section-head"><h3>"What will be measured"</h3></div>
                    <ul class="row-list">
                        <Measured name="Compute" text="Minutes a site is running. A sleeping site's minutes aren't counted."/>
                        <Measured name="Builds" text="Minutes spent building a deploy."/>
                        <Measured name="Storage" text="Disk a site keeps, by the gigabyte-month, including while it sleeps."/>
                    </ul>
                </section>
            </div>
        </ConsoleShell>
    }
}

#[component]
fn Measured(name: &'static str, text: &'static str) -> impl IntoView {
    view! {
        <li class="row">
            <span class="w-28 shrink-0 font-semibold text-ink">{name}</span>
            <span class="text-ink-soft">{text}</span>
        </li>
    }
}

#[component]
pub fn BillingPage() -> impl IntoView {
    view! {
        <ConsoleShell active=ConsoleSection::Billing>
            <div class="console__body pt-8">
                <PageHeader
                    title="Billing"
                    description="A balance in cedis that usage draws from, topped up when you choose."
                />
                <EmptyState
                    title="Billing hasn't started"
                    text="Nothing is charged yet, so there's no balance and no statement. When billing starts you'll top up here and see every movement, newest first."
                />
                <section class="mt-8">
                    <div class="section-head"><h3>"Ways you'll be able to pay"</h3></div>
                    <div class="provider-row">
                        <span class="provider provider--soon">"MTN Mobile Money"<span class="soon-tag">"Soon"</span></span>
                        <span class="provider provider--soon">"Telecel Cash"<span class="soon-tag">"Soon"</span></span>
                        <span class="provider provider--soon">"Card"<span class="soon-tag">"Soon"</span></span>
                    </div>
                </section>
            </div>
        </ConsoleShell>
    }
}

/// The state a console form shows for its last submission.
pub(super) fn state_of(result: Option<Result<FormState, ServerFnError>>) -> FormState {
    match result {
        None => FormState::default(),
        Some(Ok(state)) => state,
        Some(Err(_)) => {
            FormState::form_problem("Something went wrong on our side. Try again in a moment.")
        }
    }
}

/// A form's notice or whole-form problem, announced to screen readers.
#[component]
pub(super) fn FormOutcome(state: Signal<FormState>) -> impl IntoView {
    move || {
        let state = state.get();
        if let Some(problem) = state.problem("") {
            Some(
                view! { <p class="mt-4 text-base text-fail" role="alert">{problem}</p> }.into_any(),
            )
        } else {
            state.notice.map(|notice| {
                view! { <p class="mt-4 text-base text-ink-soft" role="status">{notice}</p> }
                    .into_any()
            })
        }
    }
}

#[component]
pub(super) fn FieldProblem(state: Signal<FormState>, field: &'static str) -> impl IntoView {
    move || {
        state.get().problem(field).map(|problem| {
            view! { <p class="mt-1 text-sm text-fail">{problem}</p> }
        })
    }
}

#[component]
pub fn TeamPage() -> impl IntoView {
    let slug = workspace_slug();
    let invite = ServerAction::<InviteMember>::new();
    let change = ServerAction::<ChangeRole>::new();
    let remove = ServerAction::<RemoveMember>::new();
    let team = Resource::new_blocking(
        move || {
            (
                slug.get(),
                invite.version().get(),
                change.version().get(),
                remove.version().get(),
            )
        },
        |(slug, ..)| load_team(slug),
    );
    let invite_state = Signal::derive(move || state_of(invite.value().get()));
    let row_state = Signal::derive(move || {
        // Whichever row form ran last speaks for the table.
        let changed = change.value().get();
        let removed = remove.value().get();
        match (changed, removed) {
            (_, Some(removed)) if remove.version().get() >= change.version().get() => {
                state_of(Some(removed))
            }
            (changed, _) => state_of(changed),
        }
    });

    view! {
        <ConsoleShell active=ConsoleSection::Team>
            <div class="console__body pt-8">
                <PageHeader
                    art=Art::Team
                    title="Team"
                    description="An observer reads. An engineer deploys and reads secret values. A maintainer runs the workspace. An owner also pays for it."
                />

                <Suspense>
                    {move || Suspend::new(async move {
                        let Some(team) = team.await.ok().flatten() else {
                            return view! {
                                <p class="mt-8 text-base text-ink-soft">"This team is not available."</p>
                            }.into_any();
                        };
                        let invitable = team.invitable_roles.clone();
                        let assignable = team.assignable_roles.clone();
                        let count = team.members.len();
                        view! {
                            <div class="max-w-4xl">
                                <div class="section-head">
                                    <h3>{if count == 1 { "One member".to_owned() } else { format!("{count} members") }}</h3>
                                </div>
                                <FormOutcome state=row_state/>
                                <ul class="row-list">
                                    {team.members.into_iter().map(|member| view! {
                                        <Member member assignable=assignable.clone() slug change remove/>
                                    }).collect_view()}
                                </ul>

                                {(!invitable.is_empty()).then(|| view! {
                                    <InviteForm slug invite state=invite_state roles=invitable/>
                                })}
                            </div>
                        }.into_any()
                    })}
                </Suspense>
            </div>
        </ConsoleShell>
    }
}

#[component]
fn InviteForm(
    slug: Signal<String>,
    invite: ServerAction<InviteMember>,
    state: Signal<FormState>,
    roles: Vec<String>,
) -> impl IntoView {
    let default_role = if roles.iter().any(|role| role == "engineer") {
        "engineer"
    } else {
        "observer"
    };
    view! {
        <ActionForm action=invite attr:novalidate=true attr:class="setting mt-8">
            <input type="hidden" name="workspace" value=move || slug.get()/>
            <div class="setting__body">
                <h3 class="setting__title">"Invite someone"</h3>
                <p class="setting__text">"They get an email with a link to set a password."</p>
                <div class="mt-4 grid gap-4 sm:grid-cols-[minmax(0,1fr)_12rem]">
                    <label class="block">
                        <span class="field-label">"Email"</span>
                        <input id="invite-email" name="email" type="email" placeholder="ama@example.com" class="control mt-2 h-11 w-full"/>
                        <FieldProblem state field="email"/>
                    </label>
                    <label class="block">
                        <span class="field-label">"Role"</span>
                        <select id="role" name="role" class="control mt-2 h-11 w-full">
                            {roles.into_iter().map(|role| {
                                let selected = role == default_role;
                                view! { <option value=role.clone() selected=selected>{role.clone()}</option> }
                            }).collect_view()}
                        </select>
                        <FieldProblem state field="role"/>
                    </label>
                </div>
                <FormOutcome state/>
            </div>
            <div class="setting__foot">
                <span>"Until they use the link they have no access, so a mistyped address costs nothing."</span>
                <button type="submit" class="btn btn--solid h-9 px-4">"Send invitation"</button>
            </div>
        </ActionForm>
    }
}

/// Submits the form a dropdown belongs to as soon as a new option is picked.
fn submit_on_change(event: leptos::ev::Event) {
    #[cfg(feature = "hydrate")]
    {
        use wasm_bindgen::JsCast as _;
        if let Some(form) = event
            .target()
            .and_then(|target| target.dyn_into::<web_sys::HtmlSelectElement>().ok())
            .and_then(|select| select.form())
        {
            let _ = form.request_submit();
        }
    }
    #[cfg(not(feature = "hydrate"))]
    let _ = event;
}

#[component]
fn Member(
    member: TeamMember,
    assignable: Vec<String>,
    slug: Signal<String>,
    change: ServerAction<ChangeRole>,
    remove: ServerAction<RemoveMember>,
) -> impl IntoView {
    let TeamMember {
        id,
        name,
        email,
        role,
        pending,
        you,
        can_change_role,
        can_remove,
    } = member;
    let remove_id = id.clone();
    let confirming = RwSignal::new(false);
    let role_cell = if can_change_role {
        let label = format!("Role for {email}");
        view! {
            <ActionForm action=change attr:class="flex items-center gap-2">
                <input type="hidden" name="workspace" value=move || slug.get()/>
                <input type="hidden" name="member_id" value=id/>
                <select name="role" aria-label=label class="control h-9" on:change=submit_on_change>
                    {assignable.into_iter().map(|option| {
                        let selected = option == role;
                        view! { <option value=option.clone() selected=selected>{option.clone()}</option> }
                    }).collect_view()}
                </select>
                // Picking a role saves it; the button remains for keyboards and for
                // anyone without the page's script.
                <button type="submit" class="sr-only focus:not-sr-only focus:rounded-md focus:border focus:border-rule focus:px-3 focus:py-1.5 focus:text-sm">"Change"</button>
            </ActionForm>
        }.into_any()
    } else {
        view! { <span class="badge">{role}</span> }.into_any()
    };

    let action_cell = can_remove.then(|| {
        view! {
            <button
                type="button"
                class="text-[0.875rem] text-fail hover:underline"
                aria-expanded=move || confirming.get().to_string()
                on:click=move |_| confirming.update(|open| *open = !*open)
            >
                {if you { "Leave" } else { "Remove" }}
            </button>
        }
    });

    let initial = name
        .chars()
        .next()
        .or_else(|| email.chars().next())
        .map(|first| first.to_uppercase().collect::<String>())
        .unwrap_or_default();
    let who = if name.is_empty() {
        email.clone()
    } else {
        name.clone()
    };
    view! {
        <li class="bg-paper">
            <div class="member">
                <span class="member__glyph" aria-hidden="true">{initial}</span>
                <span class="min-w-0 flex-1">
                    <span class="flex items-center gap-2">
                        <span class="truncate font-semibold text-ink">{name}</span>
                        {you.then(|| view! { <span class="text-[0.8125rem] text-ink-faint">"you"</span> })}
                        {pending.then(|| view! { <span class="badge badge--working">"invited"</span> })}
                    </span>
                    <span class="block truncate text-[0.875rem] text-ink-faint">{email}</span>
                </span>
                <span class="shrink-0">{role_cell}</span>
                <span class="w-16 shrink-0 text-right">{action_cell}</span>
            </div>
            {move || confirming.get().then(|| {
                let remove_id = remove_id.clone();
                let question = if you {
                    "Leave this workspace? You lose access until someone invites you again.".to_owned()
                } else {
                    format!("Remove {who}? They lose access straight away.")
                };
                view! {
                    <ActionForm action=remove attr:class="mx-4 mb-4 flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-fail/30 bg-fail-wash px-4 py-3">
                        <input type="hidden" name="workspace" value=move || slug.get()/>
                        <input type="hidden" name="member_id" value=remove_id/>
                        <p class="flex-1 text-sm text-ink">{question}</p>
                        <button type="submit" class="border border-fail bg-fail px-4 py-1.5 text-sm text-paper-sunk transition-opacity hover:opacity-90">
                            {if you { "Leave this workspace" } else { "Remove" }}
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

#[component]
pub fn SettingsPage() -> impl IntoView {
    let slug = workspace_slug();
    let rename = ServerAction::<RenameWorkspace>::new();
    let everywhere = ServerAction::<SignOutEverywhere>::new();
    let settings = Resource::new_blocking(
        move || (slug.get(), rename.version().get()),
        |(slug, _)| load_settings(slug),
    );
    let state = Signal::derive(move || state_of(rename.value().get()));

    view! {
        <ConsoleShell active=ConsoleSection::Settings>
            <div class="console__body pt-8">
                <PageHeader title="Settings" description="This workspace, and your own account." art=Art::Settings/>
                <Suspense>
                    {move || Suspend::new(async move {
                        let Some(settings) = settings.await.ok().flatten() else {
                            return view! {
                                <p class="mt-8 text-base text-ink-soft">"These settings are not available."</p>
                            }.into_any();
                        };
                        let (slug, name) = (settings.slug.clone(), settings.name.clone());
                        let address = settings.slug.clone();
                        view! {
                            <div class="settings-stack">
                                {if settings.can_rename {
                                    view! {
                                        <ActionForm action=rename attr:novalidate=true attr:class="setting">
                                            <input type="hidden" name="workspace" value=slug/>
                                            <div class="setting__body">
                                                <h3 class="setting__title">"Workspace name"</h3>
                                                <p class="setting__text">"What your team sees in the sidebar and in invitations."</p>
                                                <input id="workspace-name" name="name" value=name aria-label="Workspace name" class="control mt-4 h-11 w-full max-w-md"/>
                                                <FieldProblem state field="name"/>
                                                <FormOutcome state/>
                                            </div>
                                            <div class="setting__foot">
                                                <span>"Up to 64 characters."</span>
                                                <button type="submit" class="btn btn--solid h-9 px-4">"Save"</button>
                                            </div>
                                        </ActionForm>
                                    }.into_any()
                                } else {
                                    view! {
                                        <section class="setting">
                                            <div class="setting__body">
                                                <h3 class="setting__title">"Workspace name"</h3>
                                                <p class="mt-3 text-[1.0625rem] text-ink">{settings.name.clone()}</p>
                                            </div>
                                            <div class="setting__foot">"Renaming the workspace needs the maintainer role."</div>
                                        </section>
                                    }.into_any()
                                }}

                                <section class="setting">
                                    <div class="setting__body">
                                        <h3 class="setting__title">"Workspace address"</h3>
                                        <p class="setting__text">"Part of every site's address in this workspace."</p>
                                        <div class="mt-4 flex items-center gap-2">
                                            <code class="source-chip font-mono">{address.clone()}</code>
                                            <CopyButton text=address label="Copy the address"/>
                                        </div>
                                    </div>
                                    <div class="setting__foot">"Fixed, so renaming the workspace never breaks a site's address or a DNS record pointed at it."</div>
                                </section>

                                <ActionForm action=everywhere attr:class="setting">
                                    <div class="setting__body">
                                        <h3 class="setting__title">"Your account"</h3>
                                        <dl class="mt-4 grid gap-4 sm:grid-cols-2">
                                            <div><dt class="field-label">"Email"</dt><dd class="mt-1 text-ink-soft">{settings.email.clone()}</dd></div>
                                            <div><dt class="field-label">"Your role here"</dt><dd class="mt-1"><span class="badge">{settings.role.clone()}</span></dd></div>
                                        </dl>
                                    </div>
                                    <div class="setting__foot">
                                        <span>"Signs you out on every device, this one included."</span>
                                        <button type="submit" class="btn btn--ghost h-9 px-4">"Sign out everywhere"</button>
                                    </div>
                                </ActionForm>
                            </div>
                        }.into_any()
                    })}
                </Suspense>
            </div>
        </ConsoleShell>
    }
}
