use leptos::prelude::*;

use super::actions::{
    BillingView, ChangeRole, InviteMember, RemoveMember, RenameWorkspace, SettleSandboxTopUp,
    SignOutEverywhere, StartTopUp, TeamMember, UsageView, load_billing, load_settings, load_team,
    load_usage,
};
use super::app_state::Refreshed;
use super::art::Art;
use super::avatar::{Avatar, PictureSetting};
use super::balance::{BalanceWarning, CHARGED, FailedTopUp};
use super::copy_button::CopyButton;
use super::kit::{EmptyState, LoadProblem, PageHeader, Skeleton, StatTile};
use super::shell::{ConsoleSection, ConsoleShell, workspace_slug};
use crate::ui::auth::actions::FormState;

#[component]
pub fn UsagePage() -> impl IntoView {
    let slug = workspace_slug();
    let usage = Resource::new(move || slug.get(), load_usage);

    view! {
        <ConsoleShell active=ConsoleSection::Usage>
            <div class="console__body pt-8">
                <PageHeader
                    title="Usage"
                    description=format!("What your apps, builds and databases have used this month. {CHARGED}")
                />
                <Suspense fallback=|| view! { <Skeleton class="h-72 w-full rounded-2xl"/> }>
                    {move || Suspend::new(async move {
                        let workspace = slug.get_untracked();
                        match usage.await {
                            Err(_) => view! { <LoadProblem retry=move |()| usage.refetch()/> }.into_any(),
                            Ok(None) => view! { <p class="text-ink-soft">"Usage is not available."</p> }.into_any(),
                            Ok(Some(view)) => view! { <UsageBody workspace view/> }.into_any(),
                        }
                    })}
                </Suspense>
            </div>
        </ConsoleShell>
    }
}

#[component]
fn UsageBody(workspace: String, view: UsageView) -> impl IntoView {
    let UsageView {
        month,
        so_far,
        projected,
        any,
        resources,
        projects,
        first_used,
        rates,
    } = view;

    view! {
        <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
            <StatTile
                label=format!("So far in {month}")
                value=so_far
                note="The last few minutes may not have come out of your balance yet."
            />
            <StatTile
                label="On course for"
                value=projected
                note="An estimate: apps and databases carry on as in the last hour, and builds at this month's average."
                tone="cedi"
            />
        </div>
        {first_used.map(|day| view! {
            <p class="mt-4 text-sm text-ink-faint">
                {format!("The first usage recorded this month was on {day}.")}
            </p>
        })}

        {if any {
            view! {
                <div class="mt-8 grid gap-8 xl:grid-cols-2">
                    <section class="min-w-0">
                        <div class="section-head"><h2>"By project"</h2></div>
                        <ul class="row-list">
                            {projects.into_iter().map(|project| {
                                let href = (!project.slug.is_empty())
                                    .then(|| format!("/{workspace}/projects/{}", project.slug));
                                view! {
                                    <li class="row flex-wrap">
                                        <span class="clip basis-full font-semibold text-ink sm:flex-1">
                                            {match href {
                                                Some(href) => view! { <a href=href class="hover:underline">{project.name}</a> }.into_any(),
                                                None => view! { <span>{project.name}</span> }.into_any(),
                                            }}
                                        </span>
                                        <span class="font-mono text-ink">{project.so_far}</span>
                                        <span class="ml-auto shrink-0 text-right text-sm text-ink-faint sm:ml-0 sm:w-36">
                                            {format!("on course for {}", project.projected)}
                                        </span>
                                    </li>
                                }
                            }).collect_view()}
                        </ul>
                    </section>
                    <section class="min-w-0">
                        <div class="section-head"><h2>"By resource"</h2></div>
                        <ul class="row-list">
                            {resources.into_iter().map(|line| view! {
                                <li class="row flex-wrap">
                                    <span class="basis-full font-semibold text-ink sm:w-40 sm:shrink-0 sm:basis-auto">{line.label}</span>
                                    <span class="min-w-0 flex-1 text-ink-soft">{line.quantity}</span>
                                    <span class="font-mono text-ink">{line.amount}</span>
                                </li>
                            }).collect_view()}
                        </ul>
                    </section>
                </div>
            }.into_any()
        } else {
            view! {
                <div class="mt-8">
                    <EmptyState
                        title="Nothing used yet this month"
                        text="Builds, running apps and databases appear here within a few minutes, with what they cost."
                    />
                </div>
            }.into_any()
        }}

        <section class="mt-10">
            <div class="section-head"><h2>"What is charged"</h2></div>
            <dl class="rates">
                {rates.into_iter().map(|(name, rule)| view! {
                    <div class="rates__item">
                        <dt>{name}</dt>
                        <dd>{rule}</dd>
                    </div>
                }).collect_view()}
            </dl>
        </section>
    }
}

#[component]
pub fn BillingPage() -> impl IntoView {
    let slug = workspace_slug();
    let query = leptos_router::hooks::use_query_map();
    let sandbox_reference = Signal::derive(move || query.read().get("sandbox_reference"));
    let start = ServerAction::<StartTopUp>::new();
    let settle = ServerAction::<SettleSandboxTopUp>::new();
    let billing = Resource::new(move || slug.get(), load_billing);
    // Off to the provider's checkout once the top-up is recorded.
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        if let Some(Ok(super::actions::TopUpStart {
            go_to: Some(url), ..
        })) = start.value().get()
            && let Some(window) = web_sys::window()
        {
            let _ = window.location().assign(&url);
        }
    });

    view! {
        <ConsoleShell active=ConsoleSection::Billing>
            <div class="console__body pt-8">
                <PageHeader
                    title="Billing"
                    description=format!("Money you pay in advance, in cedis, with Mobile Money or a card. {CHARGED}")
                />
                <Transition fallback=|| view! { <Skeleton class="h-72 w-full rounded-2xl"/> }>
                    {move || Suspend::new(async move {
                        let workspace = slug.get_untracked();
                        match billing.await {
                            Err(_) => view! { <LoadProblem retry=move |()| billing.refetch()/> }.into_any(),
                            Ok(None) => view! { <p class="text-ink-soft">"Billing is not available."</p> }.into_any(),
                            Ok(Some(view)) => view! {
                                <BillingBody workspace view start settle sandbox_reference/>
                            }.into_any(),
                        }
                    })}
                </Transition>
            </div>
        </ConsoleShell>
    }
}

#[component]
fn BillingBody(
    workspace: String,
    view: BillingView,
    start: ServerAction<StartTopUp>,
    settle: ServerAction<SettleSandboxTopUp>,
    sandbox_reference: Signal<Option<String>>,
) -> impl IntoView {
    let start_state = Signal::derive(move || match start.value().get() {
        Some(Ok(outcome)) => outcome.state,
        Some(Err(_)) => {
            FormState::form_problem("Something went wrong on our side. Try again in a moment.")
        }
        None => FormState::default(),
    });
    let settle_state = Signal::derive(move || state_of(settle.value().get()));
    // These do not change while the page is open. Everything else is kept up to date
    // around the form, which is made once, so that nothing typed in it is lost.
    let (can_top_up, payments_off, sandbox) = (view.can_top_up, view.payments_off, view.sandbox);
    let channels = view.channels.clone();
    let shown = {
        let workspace = workspace.clone();
        Refreshed::new(view, move || load_billing(workspace.clone()))
    };
    keep_up_to_date(shown, start, settle);
    let pending = Memo::new(move |_| {
        shown
            .value
            .with(|view| view.top_ups.iter().find(|top_up| top_up.pending).cloned())
    });
    let failed = Memo::new(move |_| shown.value.with(|view| view.failed.clone()));
    let warning = Signal::derive(move || shown.value.with(|view| view.warning.clone()));
    let retry_workspace = workspace.clone();

    view! {
        <BalanceWarning state=warning linked=false/>
        <div class="grid grid-cols-1 gap-4 sm:grid-cols-2">
            {move || shown.value.with(|view| {
                let notice = view.warning.notice.as_ref();
                view! {
                    <StatTile
                        label="Balance"
                        value=view.balance.clone()
                        tone=match notice {
                            Some(notice) if notice.paused => "fail",
                            Some(_) => "charge",
                            None if view.empty => "",
                            None => "cedi",
                        }
                        note=if view.empty {
                            "Apps can't run on an empty balance."
                        } else {
                            "What you have left to spend."
                        }
                    />
                }
            })}
        </div>
        {move || shown.out_of_date.get().then(|| view! {
            <p class="mt-4 text-sm text-charge" role="status">
                "Could not refresh, so this may be out of date."
            </p>
        })}
        {sandbox.then(|| view! {
            <p class="mt-4 rounded-md border border-work/30 bg-work/5 px-4 py-3 text-sm text-ink">
                "Sandbox: no money moves. Approving a payment below stands in for the prompt on a phone, and sends the same signed confirmation a provider would."
            </p>
        })}
        {payments_off.then(|| view! {
            <p class="mt-4 text-sm text-ink-faint">"Payments are not set up on this Ryokai yet."</p>
        })}

        {let sandbox_workspace = workspace.clone();
        move || {
            let workspace = sandbox_workspace.clone();
            sandbox
                .then_some(())
                .and(sandbox_reference.get())
                .and(pending.get())
                .map(|top_up| {
                    let (approve_workspace, decline_workspace) = (workspace.clone(), workspace.clone());
                    let (approve_reference, decline_reference) = (top_up.reference.clone(), top_up.reference.clone());
                    view! {
                    <section class="setting mt-6">
                        <div class="setting__body">
                            <h2 class="setting__title">{format!("Approve {} by {}?", top_up.amount, top_up.channel)}</h2>
                            <p class="setting__text">"This is where a phone would ask for a PIN."</p>
                            <div class="mt-4 flex gap-3">
                                <ActionForm action=settle>
                                    <input type="hidden" name="workspace" value=approve_workspace/>
                                    <input type="hidden" name="reference" value=approve_reference/>
                                    <input type="hidden" name="approve" value="true"/>
                                    <button type="submit" class="btn btn--solid h-9 px-4">"Approve payment"</button>
                                </ActionForm>
                                <ActionForm action=settle>
                                    <input type="hidden" name="workspace" value=decline_workspace/>
                                    <input type="hidden" name="reference" value=decline_reference/>
                                    <input type="hidden" name="approve" value="false"/>
                                    <button type="submit" class="btn btn--ghost h-9 px-4">"Decline"</button>
                                </ActionForm>
                            </div>
                            <FormOutcome state=settle_state/>
                        </div>
                    </section>
                    }
                })
        }}

        {(can_top_up && !payments_off).then(|| view! {
            {move || failed.get().map(|failed| view! {
                <FailedPayment workspace=retry_workspace.clone() failed start/>
            })}
            {move || pending.get().map(|top_up| view! {
                <p class="mt-6 max-w-prose text-ink-soft" role="status">
                    {format!("Your {} top-up by {} is waiting for payment. ", top_up.amount, top_up.channel)}
                    "If you may have paid, wait for it to show here. Paying again could charge you twice."
                </p>
            })}
            <ActionForm action=start attr:novalidate=true attr:class="setting mt-6">
                <input type="hidden" name="workspace" value=workspace.clone()/>
                <div class="setting__body">
                    <h2 class="setting__title">"Top up"</h2>
                    <div class="mt-4 grid gap-5 lg:grid-cols-[minmax(0,1fr)_minmax(0,2fr)]">
                        <label class="block">
                            <span class="field-label">"Amount in cedis"</span>
                            <input name="amount" inputmode="decimal" placeholder="50" class="control mt-2 h-11 w-full font-mono" autocomplete="off"/>
                            <span class="field-hint">"From ₵5 to ₵10,000."</span>
                            <FieldProblem state=start_state field="amount"/>
                        </label>
                        <fieldset class="block">
                            <legend class="field-label">"Pay with"</legend>
                            <div class="mt-2 grid gap-2 sm:grid-cols-2">
                                {channels.iter().enumerate().map(|(index, (value, label))| view! {
                                    <label class="choice">
                                        <input type="radio" name="channel" value=value.clone() checked=index == 0/>
                                        <span class="font-semibold text-ink">{label.clone()}</span>
                                    </label>
                                }).collect_view()}
                            </div>
                            <FieldProblem state=start_state field="channel"/>
                        </fieldset>
                    </div>
                    <FormOutcome state=start_state/>
                </div>
                <div class="setting__foot">
                    <span>"The provider may add a small fee on top. Your balance shows once the payment is confirmed."</span>
                    <button type="submit" class="btn btn--solid h-9 px-4" disabled=move || start.pending().get()>
                        {move || if start.pending().get() { "Starting…" } else { "Continue" }}
                    </button>
                </div>
            </ActionForm>
        })}
        {(!can_top_up).then(|| view! {
            <p class="mt-6 text-sm text-ink-faint">"Only an owner can top up this workspace."</p>
        })}

        <div class="mt-8 grid gap-8 xl:grid-cols-2">
            <section class="min-w-0">
                <div class="section-head"><h2>"Top-ups"</h2></div>
                {move || { let top_ups = shown.value.with(|view| view.top_ups.clone()); if top_ups.is_empty() {
                    view! { <p class="text-sm text-ink-faint">"None yet."</p> }.into_any()
                } else {
                    view! {
                        <ul class="row-list">
                            {top_ups.into_iter().map(|top_up| {
                                let tone = if top_up.pending {
                                    "money-row__status text-work"
                                } else if top_up.failed {
                                    "money-row__status text-fail"
                                } else {
                                    "money-row__status text-cedi"
                                };
                                view! {
                                <li class="row money-row">
                                    <span class="money-row__what text-ink-soft">{top_up.channel}</span>
                                    <span class="money-row__amount">{top_up.amount}</span>
                                    <span class=tone>{top_up.status}</span>
                                    <span class="money-row__when">{top_up.when}</span>
                                </li>
                                }
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}}
            </section>
            <section class="min-w-0">
                <div class="section-head"><h2>"Statement"</h2></div>
                {move || { let statement = shown.value.with(|view| view.statement.clone()); if statement.is_empty() {
                    view! { <p class="text-sm text-ink-faint">"Top-ups and usage appear here as they happen."</p> }.into_any()
                } else {
                    view! {
                        <ul class="row-list">
                            {statement.into_iter().map(|(when, what, amount, after)| view! {
                                <li class="row money-row money-row--statement">
                                    <span class="money-row__what text-ink">{what}</span>
                                    <span class="money-row__amount">{amount}</span>
                                    <span class="money-row__after"><span class="sm:sr-only">"Balance "</span>{after}</span>
                                    <span class="money-row__when">{when}</span>
                                </li>
                            }).collect_view()}
                        </ul>
                    }.into_any()
                }}}
            </section>
        </div>
    }
}

/// Asks again after a form is sent, and every few seconds while a payment is waiting. A
/// payment is confirmed by the provider's delivery, not by the browser coming back.
fn keep_up_to_date(
    shown: Refreshed<BillingView>,
    start: ServerAction<StartTopUp>,
    settle: ServerAction<SettleSandboxTopUp>,
) {
    Effect::new(move |before: Option<usize>| {
        let sent = start.version().get() + settle.version().get();
        if before.is_some_and(|before| before != sent) {
            shown.again.run(());
        }
        sent
    });
    // One wait at a time. Coming back to the tab asks at once, so nothing is asked
    // while it is hidden.
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        let waiting = shown
            .value
            .with(|view| view.top_ups.iter().any(|top_up| top_up.pending));
        if !waiting || shown.loading.get() {
            return;
        }
        let timer = set_interval_with_handle(
            move || {
                if !document().hidden() {
                    shown.again.run(());
                }
            },
            std::time::Duration::from_secs(3),
        );
        on_cleanup(move || {
            if let Ok(timer) = timer {
                timer.clear();
            }
        });
    });
}

/// The newest top-up, if it failed, and a way to pay again when that is safe.
#[component]
fn FailedPayment(
    workspace: String,
    failed: FailedTopUp,
    start: ServerAction<StartTopUp>,
) -> impl IntoView {
    view! {
        <div class="alert alert--fail mt-6" role="alert">
            <p class="font-semibold">{failed.title}</p>
            <p class="mt-1 max-w-prose text-ink">{failed.text}</p>
            {failed.again.map(|(amount, channel)| {
                let label = format!("Try ₵{amount} again");
                view! {
                    <ActionForm action=start attr:class="mt-4">
                        <input type="hidden" name="workspace" value=workspace/>
                        <input type="hidden" name="amount" value=amount/>
                        <input type="hidden" name="channel" value=channel/>
                        <button type="submit" class="btn btn--ghost h-11 px-4" disabled=move || start.pending().get()>
                            {move || if start.pending().get() { "Starting…".to_owned() } else { label.clone() }}
                        </button>
                    </ActionForm>
                }
            })}
        </div>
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
                    description="The people in this workspace, and what each of them can do."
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
                        let mine = team
                            .members
                            .iter()
                            .find(|member| member.you)
                            .map(|member| member.role.clone())
                            .unwrap_or_default();
                        let (joined, invited): (Vec<_>, Vec<_>) =
                            team.members.into_iter().partition(|member| !member.pending);
                        let invited_list = (!invited.is_empty()).then(|| {
                            let count = invited.len();
                            let assignable = assignable.clone();
                            view! {
                                <section class="mt-8">
                                    <div class="section-head">
                                        <h2 class="flex items-center gap-2">"Invitations" <span class="count">{count}</span></h2>
                                    </div>
                                    <ul class="row-list">
                                        {invited.into_iter().map(|member| view! {
                                            <Member member assignable=assignable.clone() slug change remove/>
                                        }).collect_view()}
                                    </ul>
                                </section>
                            }
                        });
                        let count = joined.len();
                        view! {
                            <div class="grid items-start gap-8 xl:grid-cols-[minmax(0,1fr)_23rem]">
                                <div class="min-w-0">
                                    <section>
                                        <div class="section-head">
                                            <h2 class="flex items-center gap-2">"Members" <span class="count">{count}</span></h2>
                                        </div>
                                        <FormOutcome state=row_state/>
                                        <ul class="row-list">
                                            {joined.into_iter().map(|member| view! {
                                                <Member member assignable=assignable.clone() slug change remove/>
                                            }).collect_view()}
                                        </ul>
                                    </section>
                                    {invited_list}
                                </div>
                                <aside class="flex flex-col gap-5">
                                    {(!invitable.is_empty()).then(|| view! {
                                        <InviteForm slug invite state=invite_state roles=invitable/>
                                    })}
                                    <Roles mine/>
                                </aside>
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
        <ActionForm action=invite attr:novalidate=true attr:class="side-card">
            <input type="hidden" name="workspace" value=move || slug.get()/>
            <h2 class="side-card__title">"Invite someone"</h2>
            <label class="mt-4 block">
                <span class="field-label">"Email"</span>
                <input id="invite-email" name="email" type="email" placeholder="ama@example.com" class="control mt-2 h-10 w-full"/>
                <FieldProblem state field="email"/>
            </label>
            <label class="mt-4 block">
                <span class="field-label">"Role"</span>
                <select id="role" name="role" class="control mt-2 h-10 w-full">
                    {roles.into_iter().map(|role| {
                        let selected = role == default_role;
                        view! { <option value=role.clone() selected=selected>{role.clone()}</option> }
                    }).collect_view()}
                </select>
                <FieldProblem state field="role"/>
            </label>
            <button type="submit" class="btn btn--solid mt-5 w-full">"Send invitation"</button>
            <FormOutcome state/>
            <p class="mt-3 text-[0.8125rem] leading-relaxed text-ink-faint">
                "They get an email with a link to set a password. Until they use it they have no access, so a mistyped address costs nothing."
            </p>
        </ActionForm>
    }
}

/// What each role can do, with the viewer's own marked.
#[component]
fn Roles(mine: String) -> impl IntoView {
    const ROLES: [(&str, &str); 4] = [
        (
            "owner",
            "Everything, including billing and deleting the workspace.",
        ),
        (
            "maintainer",
            "Runs the workspace: the team, settings and environment variables.",
        ),
        (
            "engineer",
            "Creates projects and deploys them, and can read variable values.",
        ),
        (
            "observer",
            "Sees projects, deployments and logs, and changes nothing.",
        ),
    ];
    view! {
        <section class="side-card">
            <h2 class="side-card__title">"Roles"</h2>
            <ul class="mt-3 flex flex-col">
                {ROLES.into_iter().map(|(role, text)| {
                    let yours = role == mine;
                    view! {
                        <li class=if yours { "role-line role-line--yours" } else { "role-line" }>
                            <span class="flex items-center gap-2">
                                <span class="font-semibold capitalize text-ink">{role}</span>
                                {yours.then(|| view! { <span class="you-tag">"you"</span> })}
                            </span>
                            <span class="mt-0.5 block text-[0.8125rem] leading-relaxed text-ink-soft">{text}</span>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </section>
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
        avatar,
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
                <select name="role" aria-label=label class="role-select" on:change=submit_on_change>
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

    let who = if name.is_empty() {
        email.clone()
    } else {
        name.clone()
    };
    view! {
        <li class="bg-paper">
            <div class="member member--person">
                <Avatar class="member__glyph" name=who.clone() picture=Signal::stored(avatar)/>
                <span class="member__who">
                    <span class="flex flex-wrap items-center gap-x-2 sm:flex-nowrap">
                        <span class="clip font-semibold text-ink">{name}</span>
                        {you.then(|| view! { <span class="text-[0.8125rem] text-ink-faint">"you"</span> })}
                        {pending.then(|| view! { <span class="badge badge--working">"invitation sent"</span> })}
                    </span>
                    <span class="clip block text-[0.875rem] text-ink-faint">{email}</span>
                </span>
                <span class="member__role">{role_cell}</span>
                <span class="flex w-20 shrink-0 justify-end">{action_cell}</span>
            </div>
            {move || confirming.get().then(|| {
                let remove_id = remove_id.clone();
                let question = if you {
                    "Leave this workspace? You lose access until someone invites you again.".to_owned()
                } else {
                    format!("Remove {who}? They lose access straight away.")
                };
                view! {
                    <ActionForm action=remove attr:class="mx-4 mb-4 flex flex-wrap items-center gap-x-4 gap-y-2 rounded-md border border-fail/30 bg-fail-wash px-4 py-3 [overflow-wrap:anywhere]">
                        <input type="hidden" name="workspace" value=move || slug.get()/>
                        <input type="hidden" name="member_id" value=remove_id/>
                        <p class="basis-full text-sm text-ink sm:flex-1">{question}</p>
                        <button type="submit" class="btn btn--danger btn--wrap">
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
                                                <h2 class="setting__title">"Workspace name"</h2>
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
                                                <h2 class="setting__title">"Workspace name"</h2>
                                                <p class="mt-3 text-[1.0625rem] text-ink">{settings.name.clone()}</p>
                                            </div>
                                            <div class="setting__foot">"Renaming the workspace needs the maintainer role."</div>
                                        </section>
                                    }.into_any()
                                }}

                                <PictureSetting
                                    logo=true
                                    workspace=address.clone()
                                    name=settings.name.clone()
                                    picture=settings.logo.clone()
                                    can_change=settings.can_rename
                                />

                                <section class="setting">
                                    <div class="setting__body">
                                        <h2 class="setting__title">"Workspace address"</h2>
                                        <p class="setting__text">"Part of every site's address in this workspace."</p>
                                        <div class="mt-4 flex items-center gap-2">
                                            <code class="source-chip font-mono">{address.clone()}</code>
                                            <CopyButton text=address label="Copy the address"/>
                                        </div>
                                    </div>
                                    <div class="setting__foot">"Fixed, so renaming the workspace never breaks a site's address or a DNS record pointed at it."</div>
                                </section>

                                <PictureSetting
                                    logo=false
                                    workspace=settings.slug.clone()
                                    name=settings.person.clone()
                                    picture=settings.avatar.clone()
                                    can_change=true
                                />

                                <ActionForm action=everywhere attr:class="setting">
                                    <div class="setting__body">
                                        <h2 class="setting__title">"Your account"</h2>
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
