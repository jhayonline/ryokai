use leptos::prelude::*;

use super::actions::{
    ChangeRole, InviteMember, RemoveMember, RenameWorkspace, SignOutEverywhere, TeamMember,
    load_settings, load_team,
};
use super::shell::{ConsolePage, ConsoleSection, ConsoleShell, workspace_slug};
use crate::ui::auth::actions::FormState;

#[component]
pub fn UsagePage() -> impl IntoView {
    view! {
        <ConsoleShell active=ConsoleSection::Usage>
            <ConsolePage title="Usage" meta="November 2026" prose=true>
                <p class="max-w-[62ch] text-base leading-relaxed text-ink-soft">
                    "What November 2026 has used so far, and what it would come to. Nothing is being charged: there is no wallet and no balance yet, and these figures exist so the price is known before the money is."
                </p>

                <dl class="rule mt-7 grid grid-cols-1 gap-x-10 gap-y-5 pt-6 sm:grid-cols-3">
                    <UsageFigure label="November 2026 so far" value="₵12.84"/>
                    <UsageFigure
                        label="If nothing changes"
                        value="₵21.06"
                        note="17,460 minutes left in the month"
                    />
                    <UsageFigure label="Burning now" value="₵0.36 / day"/>
                </dl>

                <section class="mt-10">
                    <h2 class="text-xl">"By resource"</h2>
                    <table class="rule mt-4 w-full text-base">
                        <thead>
                            <tr class="text-left text-sm text-ink-faint">
                                <th class="pb-2 font-normal">"Resource"</th>
                                <th class="pb-2 font-normal">"Size"</th>
                                <th class="pb-2 text-right font-normal">"Counted"</th>
                                <th class="pb-2 text-right font-normal">"Cost"</th>
                            </tr>
                        </thead>
                        <tbody>
                            <ResourceRow resource="Compute" size="nano" counted="18,496 min" cost="₵8.56"/>
                            <ResourceRow resource="Builds" size="—" counted="42 min" cost="₵0.42"/>
                            <ResourceRow resource="Storage" size="12 GB" counted="12 GB-month" cost="₵1.86"/>
                            <ResourceRow resource="Databases" size="nano" counted="1" cost="₵2.00"/>
                        </tbody>
                    </table>
                </section>

                <section class="mt-10">
                    <h2 class="text-xl">"By environment"</h2>
                    <p class="mt-2 max-w-[62ch] text-base text-ink-soft">
                        "A deleted environment still appears for the usage it accrued this month, so these rows add up to the figure above."
                    </p>
                    <table class="rule mt-4 w-full text-base">
                        <thead>
                            <tr class="text-left text-sm text-ink-faint">
                                <th class="pb-2 font-normal">"Environment"</th>
                                <th class="pb-2 text-right font-normal">"Compute"</th>
                                <th class="pb-2 text-right font-normal">"Builds"</th>
                                <th class="pb-2 text-right font-normal">"Cost"</th>
                            </tr>
                        </thead>
                        <tbody>
                            <EnvironmentRow environment="Storefront production" compute="8,940 min" builds="18 min" cost="₵5.12"/>
                            <EnvironmentRow environment="Payments API production" compute="7,216 min" builds="16 min" cost="₵4.73"/>
                            <EnvironmentRow environment="Docs production" compute="2,340 min" builds="8 min" cost="₵2.99"/>
                        </tbody>
                    </table>
                </section>

                <section class="mt-12">
                    <h2 class="text-xl">"Prices"</h2>
                    <p class="mt-2 max-w-[62ch] text-base leading-relaxed text-ink-soft">
                        "Compute and databases are quoted per 30-day month, builds per minute, storage per GB-month. A minute is counted whenever a replica was running for any part of it, and the rate is recorded on each minute as it is counted — so changing a price changes what the next minute costs and never what a past one did."
                    </p>
                    <table class="rule mt-4 w-full text-base">
                        <thead>
                            <tr class="text-left text-sm text-ink-faint">
                                <th class="pb-2 font-normal">"Resource"</th>
                                <th class="pb-2 font-normal">"Size"</th>
                                <th class="pb-2 text-right font-normal">"Price"</th>
                                <th class="pb-2 text-right font-normal">"Counted"</th>
                            </tr>
                        </thead>
                        <tbody>
                            <PriceRow resource="Compute" size="nano" price="₵29.99 / month" counted="yes"/>
                            <PriceRow resource="Builds" size="—" price="₵0.0300 / minute" counted="yes"/>
                            <PriceRow resource="Storage" size="—" price="₵1.49 / GB-month" counted="not yet"/>
                            <PriceRow resource="Databases" size="nano" price="₵29.99 / month" counted="yes"/>
                            <PriceRow resource="Bandwidth" size="—" price="₵0.6000 / GB" counted="not yet"/>
                        </tbody>
                    </table>
                </section>
            </ConsolePage>
        </ConsoleShell>
    }
}

#[component]
fn UsageFigure(
    label: &'static str,
    value: &'static str,
    #[prop(optional)] note: Option<&'static str>,
) -> impl IntoView {
    view! {
        <div>
            <dt class="text-sm text-ink-faint">{label}</dt>
            <dd class="mt-0.5 text-2xl tabular-nums">{value}</dd>
            {note.map(|value| view! { <p class="mt-1 text-sm text-ink-faint">{value}</p> })}
        </div>
    }
}

#[component]
fn ResourceRow(
    resource: &'static str,
    size: &'static str,
    counted: &'static str,
    cost: &'static str,
) -> impl IntoView {
    view! {
        <tr class="border-t border-rule">
            <td class="py-2">{resource}</td>
            <td class="py-2 text-ink-soft">{size}</td>
            <td class="py-2 text-right tabular-nums">{counted}</td>
            <td class="py-2 text-right tabular-nums">{cost}</td>
        </tr>
    }
}

#[component]
fn EnvironmentRow(
    environment: &'static str,
    compute: &'static str,
    builds: &'static str,
    cost: &'static str,
) -> impl IntoView {
    view! {
        <tr class="border-t border-rule">
            <td class="py-2">{environment}</td>
            <td class="py-2 text-right tabular-nums">{compute}</td>
            <td class="py-2 text-right tabular-nums">{builds}</td>
            <td class="py-2 text-right tabular-nums">{cost}</td>
        </tr>
    }
}

#[component]
fn PriceRow(
    resource: &'static str,
    size: &'static str,
    price: &'static str,
    counted: &'static str,
) -> impl IntoView {
    view! {
        <tr class="border-t border-rule">
            <td class="py-2">{resource}</td>
            <td class="py-2 text-ink-soft">{size}</td>
            <td class="py-2 text-right tabular-nums">{price}</td>
            <td class="py-2 text-right text-sm text-ink-faint">{counted}</td>
        </tr>
    }
}

#[component]
pub fn BillingPage() -> impl IntoView {
    view! {
        <ConsoleShell active=ConsoleSection::Billing>
            <ConsolePage title="Billing">
                <div class="grid gap-6 lg:grid-cols-[1fr_22rem]">
                    <div>
                        <dl class="grid grid-cols-2 gap-px rounded-xl border border-rule bg-rule sm:grid-cols-3">
                            <BillingFigure label="Available" value="₵42.80"/>
                            <BillingFigure label="Accrued, not yet billed" value="₵0.0034" note="counted but under a pesewa"/>
                            <BillingFigure label="Spending limit" value="₵100.00" note="stops compute"/>
                        </dl>

                        <section class="mt-8">
                            <h2 class="text-[1.0625rem] font-semibold">"Statement"</h2>
                            <p class="mt-1 max-w-[62ch] text-[0.9375rem] text-ink-soft">
                                "Every movement, newest first. Usage is settled in whole pesewas; what is left over is carried rather than rounded away."
                            </p>
                            <div class="row-list mt-4">
                                <StatementRow kind="Usage" reason="November usage through today" amount="−₵12.84" balance="₵42.80" positive=false/>
                                <StatementRow kind="Top-up" reason="MTN Mobile Money" amount="+₵50.00" balance="₵55.64" positive=true/>
                                <StatementRow kind="Usage" reason="October usage" amount="−₵7.36" balance="₵5.64" positive=false/>
                            </div>
                        </section>
                    </div>

                    <div>
                        <TopUpForm/>
                        <section class="mt-6">
                            <h2 class="text-[1.0625rem] font-semibold">"Recent payments"</h2>
                            <ul class="mt-3 space-y-2">
                                <li class="flex items-baseline gap-3 border border-rule bg-paper-sunk px-3.5 py-2.5">
                                    <span class="font-mono text-[0.9375rem] tabular-nums">"₵50.00"</span>
                                    <span class="truncate text-[0.8125rem] text-ink-faint">"024 ••• 7781"</span>
                                    <span class="ml-auto shrink-0 text-[0.8125rem] text-cedi">"succeeded"</span>
                                </li>
                                <li class="flex items-baseline gap-3 border border-rule bg-paper-sunk px-3.5 py-2.5">
                                    <span class="font-mono text-[0.9375rem] tabular-nums">"₵20.00"</span>
                                    <span class="truncate text-[0.8125rem] text-ink-faint">"Visa •••• 2048"</span>
                                    <span class="ml-auto shrink-0 text-[0.8125rem] text-cedi">"succeeded"</span>
                                </li>
                            </ul>
                        </section>
                    </div>
                </div>
            </ConsolePage>
        </ConsoleShell>
    }
}

#[component]
fn BillingFigure(
    label: &'static str,
    value: &'static str,
    #[prop(optional)] note: Option<&'static str>,
) -> impl IntoView {
    view! {
        <div class="bg-paper p-4">
            <dt class="text-[0.8125rem] text-ink-soft">{label}</dt>
            <dd class="mt-0.5 font-mono text-xl tabular-nums text-ink">{value}</dd>
            {note.map(|value| view! { <dd class="mt-1 text-[0.8125rem] text-ink-faint">{value}</dd> })}
        </div>
    }
}

#[component]
fn StatementRow(
    kind: &'static str,
    reason: &'static str,
    amount: &'static str,
    balance: &'static str,
    positive: bool,
) -> impl IntoView {
    view! {
        <div class="row">
            <span class="min-w-0 flex-1">
                <span class="block text-[0.9375rem]">{kind}</span>
                <span class="mt-0.5 block text-[0.8125rem] text-ink-faint">{reason}</span>
            </span>
            <span class=if positive {
                "shrink-0 font-mono text-[0.9375rem] tabular-nums text-cedi"
            } else {
                "shrink-0 font-mono text-[0.9375rem] tabular-nums text-ink"
            }>{amount}</span>
            <span class="hidden shrink-0 font-mono text-[0.8125rem] tabular-nums text-ink-faint sm:block">{balance}</span>
        </div>
    }
}

#[component]
fn TopUpForm() -> impl IntoView {
    view! {
        <form novalidate class="plate bg-paper p-5">
            <fieldset class="border-0 p-0">
                <legend class="text-[0.9375rem] font-semibold">"Add money"</legend>
                <div class="mt-3 flex flex-wrap gap-2">
                    <button type="button" aria-pressed="false" class="h-9 rounded-lg border border-rule px-3 text-[0.9375rem] tabular-nums transition-colors hover:border-ink-faint">"₵10.00"</button>
                    <button type="button" aria-pressed="true" class="h-9 rounded-lg border border-ink bg-ink px-3 text-[0.9375rem] text-paper tabular-nums transition-colors">"₵20.00"</button>
                    <button type="button" aria-pressed="false" class="h-9 rounded-lg border border-rule px-3 text-[0.9375rem] tabular-nums transition-colors hover:border-ink-faint">"₵50.00"</button>
                    <button type="button" aria-pressed="false" class="h-9 rounded-lg border border-rule px-3 text-[0.9375rem] tabular-nums transition-colors hover:border-ink-faint">"₵100.00"</button>
                </div>
            </fieldset>

            <fieldset class="mt-5 border-0 p-0">
                <legend class="text-[0.9375rem] font-semibold">"Pay with"</legend>
                <p class="mt-2 text-[0.8125rem] text-ink-faint">"Mobile money"</p>
                <div class="mt-1.5 grid gap-1.5">
                    <PaymentMethod label="MTN Mobile Money" detail="Approve a prompt on your MTN number" chosen=true/>
                    <PaymentMethod label="Telecel Cash" detail="Approve a prompt on your Telecel number" chosen=false/>
                </div>
                <p class="mt-4 text-[0.8125rem] text-ink-faint">"From a bank"</p>
                <div class="mt-1.5 grid gap-1.5">
                    <PaymentMethod label="Card" detail="Visa or Mastercard" chosen=false/>
                </div>
            </fieldset>

            <label class="mt-4 block">
                <span class="block text-[0.9375rem] font-medium">"Number to charge"</span>
                <input inputmode="numeric" placeholder="0241234567" class="control mt-1.5 w-full"/>
            </label>

            <button type="submit" class="btn btn--solid mt-4">"Add ₵20.00"</button>
            <p class="mt-3 max-w-[52ch] text-[0.8125rem] leading-relaxed text-ink-faint">
                "Your network charges a transfer fee on top of this. The amount above is what reaches your Ryokai balance."
            </p>
        </form>
    }
}

#[component]
fn PaymentMethod(label: &'static str, detail: &'static str, chosen: bool) -> impl IntoView {
    view! {
        <button
            type="button"
            aria-pressed=chosen
            class=if chosen {
                "flex items-center gap-3 rounded-lg border border-ink bg-paper-sunk px-3 py-2.5 text-left transition-colors"
            } else {
                "flex items-center gap-3 rounded-lg border border-rule px-3 py-2.5 text-left transition-colors hover:border-ink-faint"
            }
        >
            <span aria-hidden="true" class=if chosen {
                "grid size-4 shrink-0 place-items-center rounded-full border border-cedi"
            } else {
                "grid size-4 shrink-0 place-items-center rounded-full border border-rule"
            }>
                {chosen.then(|| view! { <span class="size-2 rounded-full bg-cedi"></span> })}
            </span>
            <span class="min-w-0">
                <span class="block text-[0.9375rem]">{label}</span>
                <span class="block text-[0.8125rem] text-ink-faint">{detail}</span>
            </span>
        </button>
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
            <ConsolePage title="Team" prose=true>
                <p class="mt-3 max-w-[62ch] text-base leading-relaxed text-ink-soft">
                    "An observer reads. An engineer deploys and reads secret values. A maintainer runs the workspace. An owner also pays for it."
                </p>

                <Suspense>
                    {move || Suspend::new(async move {
                        let Some(team) = team.await.ok().flatten() else {
                            return view! {
                                <p class="mt-8 text-base text-ink-soft">"This team is not available."</p>
                            }.into_any();
                        };
                        let invitable = team.invitable_roles.clone();
                        let assignable = team.assignable_roles.clone();
                        view! {
                            <div class="mt-8">
                                <FormOutcome state=row_state/>
                                <table class="w-full border-collapse text-base">
                                    <thead>
                                        <tr class="border-b border-ink text-left">
                                            <th scope="col" class="py-2 pr-4 font-normal">"Member"</th>
                                            <th scope="col" class="py-2 pr-4 font-normal">"Role"</th>
                                            <th scope="col" class="py-2 font-normal"><span class="sr-only">"Actions"</span></th>
                                        </tr>
                                    </thead>
                                    <tbody>
                                        {team.members.into_iter().map(|member| view! {
                                            <Member member assignable=assignable.clone() slug change remove/>
                                        }).collect_view()}
                                    </tbody>
                                </table>

                                {(!invitable.is_empty()).then(|| view! {
                                    <InviteForm slug invite state=invite_state roles=invitable/>
                                })}
                            </div>
                        }.into_any()
                    })}
                </Suspense>
            </ConsolePage>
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
        <ActionForm action=invite attr:novalidate=true attr:class="plate mt-10 bg-paper">
            <input type="hidden" name="workspace" value=move || slug.get()/>
            <div class="p-6">
                <h2 class="text-lg">"Invite someone"</h2>
                <p class="mt-2 max-w-[56ch] text-base leading-relaxed text-ink-soft">
                    "They get an email with a link to set a password. Until they use it they have no access, so an address typed wrong costs nothing."
                </p>
                <div class="flex flex-wrap items-end gap-4">
                    <div class="min-w-[16rem] flex-1">
                        <label for="invite-email" class="mt-5 block text-base">"Email"</label>
                        <input id="invite-email" name="email" type="email" class="control mt-2 w-full"/>
                    </div>
                    <div class="mt-5">
                        <label for="role" class="block text-base">"Role"</label>
                        <select id="role" name="role" class="mt-2 border border-ink bg-paper px-3 py-2.5 text-base">
                            {roles.into_iter().map(|role| {
                                let selected = role == default_role;
                                view! { <option value=role.clone() selected=selected>{role.clone()}</option> }
                            }).collect_view()}
                        </select>
                    </div>
                    <button type="submit" class="btn btn--solid mt-5">"Send invitation"</button>
                </div>
                <FieldProblem state field="email"/>
                <FieldProblem state field="role"/>
                <FormOutcome state/>
            </div>
        </ActionForm>
    }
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
    let role_cell = if can_change_role {
        let label = format!("Role for {email}");
        view! {
            <ActionForm action=change attr:class="flex items-center gap-2">
                <input type="hidden" name="workspace" value=move || slug.get()/>
                <input type="hidden" name="member_id" value=id/>
                <select name="role" aria-label=label class="border border-ink bg-paper px-2 py-1.5 text-base">
                    {assignable.into_iter().map(|option| {
                        let selected = option == role;
                        view! { <option value=option.clone() selected=selected>{option.clone()}</option> }
                    }).collect_view()}
                </select>
                <button type="submit" class="text-sm text-ink-soft underline hover:text-ink">"Change"</button>
            </ActionForm>
        }.into_any()
    } else {
        view! {
            <span>
                {role}
                {you.then(|| view! { <span class="ml-2 text-sm text-ink-faint">"you"</span> })}
            </span>
        }
        .into_any()
    };

    let action_cell = can_remove.then(|| {
        let form = view! {
            <ActionForm action=remove attr:class="inline">
                <input type="hidden" name="workspace" value=move || slug.get()/>
                <input type="hidden" name="member_id" value=remove_id/>
                <button type="submit" class="text-base text-charge underline decoration-charge/40 hover:decoration-charge">
                    {if you { "Leave this workspace" } else { "Remove" }}
                </button>
            </ActionForm>
        };
        if you {
            // Leaving cannot be undone by the person who did it, so it takes a second,
            // deliberate press. A <details> does that without the script.
            view! {
                <details class="inline-block text-left">
                    <summary class="cursor-pointer text-base text-charge underline decoration-charge/40">"Leave"</summary>
                    <p class="mt-2 max-w-[28ch] text-sm text-ink-soft">"You lose access until someone invites you again."</p>
                    <div class="mt-2">{form}</div>
                </details>
            }.into_any()
        } else {
            form.into_any()
        }
    });

    view! {
        <tr class="border-b border-rule align-top">
            <td class="py-3 pr-4">
                <span class="block">{name}</span>
                <span class="block text-sm text-ink-faint">
                    {email}
                    {pending.then(|| view! { <span class="ml-2">"· invited"</span> })}
                </span>
            </td>
            <td class="py-3 pr-4">{role_cell}</td>
            <td class="py-3 text-right">{action_cell}</td>
        </tr>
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
            <ConsolePage title="Settings" prose=true>
                <Suspense>
                    {move || Suspend::new(async move {
                        let Some(settings) = settings.await.ok().flatten() else {
                            return view! {
                                <p class="mt-8 text-base text-ink-soft">"These settings are not available."</p>
                            }.into_any();
                        };
                        let (slug, name) = (settings.slug.clone(), settings.name.clone());
                        view! {
                            <section class="mt-8">
                                <h2 class="text-lg">"Workspace"</h2>
                                {if settings.can_rename {
                                    view! {
                                        <ActionForm action=rename attr:novalidate=true attr:class="mt-2">
                                            <input type="hidden" name="workspace" value=slug/>
                                            <label for="workspace-name" class="mt-5 block text-base">"Name"</label>
                                            <input id="workspace-name" name="name" value=name class="control mt-2 w-full"/>
                                            <FieldProblem state field="name"/>
                                            <div class="mt-4 flex items-center gap-4">
                                                <button type="submit" class="btn btn--solid">"Save changes"</button>
                                            </div>
                                            <FormOutcome state/>
                                        </ActionForm>
                                    }.into_any()
                                } else {
                                    view! {
                                        <dl class="mt-4 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 text-base">
                                            <dt class="text-ink-soft">"Name"</dt>
                                            <dd>{settings.name.clone()}</dd>
                                        </dl>
                                    }.into_any()
                                }}

                                <dl class="rule-faint mt-6 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 pt-5 text-base">
                                    <dt class="text-ink-soft">"Address"</dt>
                                    <dd>
                                        <code class="text-ink">{settings.slug.clone()}</code>
                                        <p class="mt-1 max-w-[56ch] text-sm leading-relaxed text-ink-faint">
                                            "Fixed. It appears in your app URLs and in any DNS records you point at them, so renaming the workspace deliberately leaves it alone."
                                        </p>
                                    </dd>
                                    <dt class="text-ink-soft">"Your role"</dt>
                                    <dd>{settings.role.clone()}</dd>
                                </dl>
                            </section>

                            <section class="rule mt-10 pt-6">
                                <h2 class="text-lg">"Your account"</h2>
                                <dl class="mt-4 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 text-base">
                                    <dt class="text-ink-soft">"Email"</dt>
                                    <dd>{settings.email.clone()}</dd>
                                </dl>
                                <ActionForm action=everywhere attr:class="mt-6">
                                    <button type="submit" class="border border-ink px-5 py-2.5 text-base transition-colors hover:bg-ink hover:text-paper">
                                        "Sign out everywhere"
                                    </button>
                                </ActionForm>
                            </section>
                        }.into_any()
                    })}
                </Suspense>
            </ConsolePage>
        </ConsoleShell>
    }
}
