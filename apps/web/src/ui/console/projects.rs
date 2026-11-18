use leptos::prelude::*;

use super::shell::{ConsolePage, ConsoleSection, ConsoleShell, Status};

#[component]
pub fn DashboardPage() -> impl IntoView {
    view! { <WorkspaceOverviewPage/> }
}

#[component]
pub fn WorkspaceOverviewPage() -> impl IntoView {
    view! {
        <ConsoleShell active=ConsoleSection::Projects>
            <div class="console__bar">
                <h1 class="text-[1.0625rem] font-semibold">"Projects"</h1>
                <span class="text-[0.875rem] text-ink-faint">"3 projects"</span>
                <a href="/northstar/new" class="btn btn--solid ml-auto h-9">
                    "Add new project"
                </a>
            </div>

            <div class="console__body">
                <div class="max-w-6xl">
                    <div class="flex flex-wrap items-center gap-3">
                        <label class="relative min-w-0 flex-1 sm:max-w-sm">
                            <span class="sr-only">"Search projects"</span>
                            <SearchGlyph/>
                            <input
                                type="search"
                                placeholder="Search projects"
                                class="control w-full pl-9"
                            />
                        </label>

                        <div class="ml-auto flex items-center gap-1 rounded-lg border border-rule p-0.5">
                            <button
                                type="button"
                                aria-pressed="true"
                                title="List view"
                                class="grid size-8 place-items-center rounded-md bg-paper-sunk text-ink transition-colors"
                            >
                                <span class="sr-only">"List view"</span>
                                <svg
                                    viewBox="0 0 16 16"
                                    aria-hidden="true"
                                    class="size-4"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.4"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                >
                                    <path d="M2 4h12M2 8h12M2 12h12"/>
                                </svg>
                            </button>
                            <button
                                type="button"
                                aria-pressed="false"
                                title="Grid view"
                                class="grid size-8 place-items-center rounded-md text-ink-faint transition-colors hover:text-ink"
                            >
                                <span class="sr-only">"Grid view"</span>
                                <svg
                                    viewBox="0 0 16 16"
                                    aria-hidden="true"
                                    class="size-4"
                                    fill="none"
                                    stroke="currentColor"
                                    stroke-width="1.4"
                                    stroke-linecap="round"
                                    stroke-linejoin="round"
                                >
                                    <rect x="2" y="2" width="5" height="5" rx="1"/>
                                    <rect x="9" y="2" width="5" height="5" rx="1"/>
                                    <rect x="2" y="9" width="5" height="5" rx="1"/>
                                    <rect x="9" y="9" width="5" height="5" rx="1"/>
                                </svg>
                            </button>
                        </div>
                    </div>

                    <div class="row-list mt-5">
                        <ProjectRow
                            name="Storefront"
                            project="storefront"
                            hostname="storefront.ryokai.app"
                            message="Polish checkout summary"
                            repository="northstar/storefront"
                            branch="main"
                            when="8 minutes ago"
                            status="live"
                            framework="nextjs"
                        />
                        <ProjectRow
                            name="Payments API"
                            project="payments-api"
                            hostname="payments-api.ryokai.app"
                            message="Add settlement reconciliation"
                            repository="northstar/payments-api"
                            branch="main"
                            when="42 minutes ago"
                            status="building"
                            framework="node"
                        />
                        <ProjectRow
                            name="Docs"
                            project="docs"
                            hostname="docs.ryokai.app"
                            message="Refresh quickstart"
                            repository="northstar/docs"
                            branch="main"
                            when="yesterday"
                            status="sleeping"
                            framework="astro"
                        />
                    </div>
                </div>
            </div>
        </ConsoleShell>
    }
}

#[component]
fn SearchGlyph() -> impl IntoView {
    view! {
        <svg
            viewBox="0 0 16 16"
            aria-hidden="true"
            class="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-ink-faint"
            fill="none"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linecap="round"
        >
            <circle cx="7" cy="7" r="4.5"/>
            <path d="m10.5 10.5 3 3"/>
        </svg>
    }
}

#[component]
fn ProjectRow(
    name: &'static str,
    project: &'static str,
    hostname: &'static str,
    message: &'static str,
    repository: &'static str,
    branch: &'static str,
    when: &'static str,
    status: &'static str,
    framework: &'static str,
) -> impl IntoView {
    let href = format!("/northstar/projects/{project}");
    let glyph = name.chars().next().unwrap_or('P').to_string();

    view! {
        <a href=href class="row">
            <span class="row__glyph" aria-hidden="true">{glyph}</span>
            <span class="min-w-0 flex-1">
                <span class="block truncate text-[0.9375rem] font-semibold text-ink">{name}</span>
                <span class="mt-0.5 block truncate font-mono text-[0.8125rem] text-ink-soft">
                    {hostname}
                </span>
            </span>
            <span class="hidden min-w-0 flex-1 md:block">
                <span class="block truncate text-[0.875rem] text-ink-soft">{message}</span>
                <span class="mt-0.5 block truncate text-[0.8125rem] text-ink-faint">
                    {repository}" · "{branch}" · "{when}
                </span>
            </span>
            <span class="hidden shrink-0 sm:block">
                <Status status=status framework=framework/>
            </span>
            <svg
                viewBox="0 0 16 16"
                aria-hidden="true"
                class="size-4 shrink-0 text-ink-faint"
                fill="none"
                stroke="currentColor"
                stroke-width="1.5"
                stroke-linecap="round"
                stroke-linejoin="round"
            >
                <path d="m6 3.5 5 4.5-5 4.5"/>
            </svg>
        </a>
    }
}

#[component]
pub fn NewProjectPage() -> impl IntoView {
    view! {
        <ConsoleShell active=ConsoleSection::Projects>
            <ConsolePage title="Connect a repository" prose=true>
                <p class="max-w-[62ch] text-base leading-relaxed text-ink-soft">
                    "Pick one and we will work out how it builds. You will see what we found before anything runs."
                </p>

                <div class="mt-6">
                    <div class="plate bg-paper p-5">
                        <h3 class="text-[1.0625rem] font-semibold">"What this will cost"</h3>
                        <dl class="mt-4 divide-y divide-rule-soft border-y border-rule-soft">
                            <CostLine
                                term="Compute, nano, running"
                                value="₵29.99 / month"
                                note="counted by the minute; a minute nobody used is not charged"
                            />
                            <CostLine
                                term="Storage, 1 GB"
                                value="₵1.49 / month"
                                note="charged while the application is asleep"
                                charging=true
                            />
                            <CostLine
                                term="This build"
                                value="about ₵0.0900"
                                note="around three minutes at ₵0.03 a minute"
                            />
                        </dl>
                        <div class="mt-4 rounded-lg border border-charge/30 bg-charge-wash p-3.5">
                            <p class="text-[0.9375rem] font-semibold text-charge">
                                "Asleep, this still costs ₵0.0499 a day"
                            </p>
                            <p class="mt-1 max-w-[52ch] text-[0.9375rem] leading-relaxed text-ink-soft">
                                "Compute stops when nobody is using it. The disk does not — it is still there, holding your data, and it is still charged. Your balance covers about 856 days of that even if the application never wakes up."
                            </p>
                        </div>
                        <p class="mt-3 text-[0.8125rem] text-ink-faint">
                            "Busy around the clock, the most this could reach is ₵31.49 a month. Set a spending limit if you want a ceiling that stops it."
                        </p>
                    </div>
                </div>

                <div class="mt-8">
                    <label for="filter" class="block text-base">"Find a repository"</label>
                    <input
                        id="filter"
                        placeholder="owner/name"
                        class="mt-2 w-full max-w-sm border border-ink bg-paper px-3 py-2.5 text-base placeholder:text-ink-faint"
                    />

                    <ul class="mt-6 divide-y divide-rule border-t border-rule">
                        <Repository name="northstar/catalogue" branch="main" private=true/>
                        <Repository name="northstar/operations" branch="main" private=true/>
                        <Repository name="northstar/status-page" branch="main" private=false/>
                    </ul>
                </div>

                <p class="mt-8 text-sm text-ink-faint">
                    "Missing a repository? "
                    <a href="https://github.com/settings/installations" class="text-ink underline decoration-rule">
                        "Adjust what Ryokai can see on GitHub"
                    </a>
                    ", or "
                    <a href="/northstar" class="text-ink underline decoration-rule">"go back"</a>
                    "."
                </p>
            </ConsolePage>
        </ConsoleShell>
    }
}

#[component]
fn CostLine(
    term: &'static str,
    value: &'static str,
    note: &'static str,
    #[prop(optional)] charging: bool,
) -> impl IntoView {
    view! {
        <div class="flex flex-wrap items-baseline gap-x-4 gap-y-1 py-2.5">
            <dt class="min-w-0 flex-1">
                <span class="block text-[0.9375rem]">{term}</span>
                <span class="mt-0.5 block text-[0.8125rem] text-ink-faint">{note}</span>
            </dt>
            <dd class=if charging {
                "shrink-0 font-mono text-[0.9375rem] tabular-nums text-charge"
            } else {
                "shrink-0 font-mono text-[0.9375rem] tabular-nums text-ink"
            }>{value}</dd>
        </div>
    }
}

#[component]
fn Repository(name: &'static str, branch: &'static str, private: bool) -> impl IntoView {
    view! {
        <li class="flex flex-wrap items-baseline gap-x-6 gap-y-2 py-3">
            <div class="min-w-[16rem] flex-1">
                <span class="block text-base">{name}</span>
                <span class="block text-sm text-ink-faint">
                    {branch}{private.then_some(" · private")}
                </span>
            </div>
            <button
                type="button"
                class="border border-ink px-4 py-2 text-base transition-colors hover:bg-ink hover:text-paper disabled:border-ink/25 disabled:text-ink-faint"
            >
                "Deploy this"
            </button>
        </li>
    }
}
