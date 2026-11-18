use leptos::prelude::*;

use super::shell::{ConsolePage, ConsoleSection, ConsoleShell, Status};

#[component]
pub fn ProjectDetailPage() -> impl IntoView {
    view! {
        <ConsoleShell active=ConsoleSection::Projects>
            <ConsolePage
                title="Storefront"
                back_href="/northstar"
                back_label="Projects"
                meta="northstar/storefront · main"
                actions=Box::new(|| view! {
                    <button type="button" class="btn btn--solid">"Deploy"</button>
                }.into_any())
            >
                <div class="plate bg-paper">
                    <div class="p-6">
                        <div class="flex flex-wrap items-baseline justify-between gap-4">
                            <Status status="live"/>
                            <span class="text-sm text-ink-faint">"revision 18 · accra-1"</span>
                        </div>
                        <p class="rule-faint mt-4 break-all pt-4 text-base">
                            <a
                                href="https://storefront.ryokai.app"
                                class="underline decoration-rule hover:decoration-cedi"
                            >
                                "https://storefront.ryokai.app"
                            </a>
                        </p>
                    </div>
                </div>

                <section class="mt-10">
                    <div class="flex flex-wrap items-baseline justify-between gap-4">
                        <h2 class="text-2xl">"Sleep"</h2>
                        <span class="text-sm text-ink-faint">"measured, not estimated"</span>
                    </div>
                    <div class="mt-4">
                        <SleepPanel/>
                    </div>
                </section>

                <section class="mt-10">
                    <DomainPanel/>
                </section>

                <section class="mt-10">
                    <DatastorePanel/>
                </section>

                <section class="mt-10">
                    <h2 class="text-2xl">"How it is doing"</h2>
                    <Metrics/>
                </section>

                <section class="mt-10">
                    <div class="flex flex-wrap items-baseline justify-between gap-4">
                        <h2 class="text-2xl">"Revisions"</h2>
                        <a
                            href="/northstar/deployments"
                            class="text-sm text-ink-soft underline decoration-rule hover:text-ink"
                        >
                            "All deployments"
                        </a>
                    </div>
                    <RevisionList/>
                </section>

                <section class="mt-10">
                    <h2 class="text-2xl">"Recent builds"</h2>
                    <ul class="mt-4 divide-y divide-rule border-t border-rule">
                        <li class="py-3">
                            <a
                                href="/northstar/deployments/dep_01JQ8DY4F98NR"
                                class="flex flex-wrap items-baseline gap-x-5 gap-y-1 hover:text-cedi"
                            >
                                <Status status="live" framework="nextjs"/>
                                <span class="text-sm text-ink-faint">"push · 4b1df28"</span>
                            </a>
                        </li>
                        <li class="py-3">
                            <a
                                href="/northstar/deployments/dep_01JQ7TXW5HZD2"
                                class="flex flex-wrap items-baseline gap-x-5 gap-y-1 hover:text-cedi"
                            >
                                <Status status="live" framework="nextjs"/>
                                <span class="text-sm text-ink-faint">"push · d04ebc1"</span>
                            </a>
                        </li>
                    </ul>
                </section>

                <section class="mt-10">
                    <h2 class="text-2xl">"Logs"</h2>
                    <p class="mt-2 max-w-[62ch] text-base leading-relaxed text-ink-soft">
                        "A live tail of every pod serving the current revision."
                    </p>
                    <div class="mt-4">
                        <div class="flex flex-wrap items-center gap-4">
                            <button
                                type="button"
                                class="border border-ink px-4 py-2 text-base transition-colors hover:bg-ink hover:text-paper"
                            >
                                "Start watching"
                            </button>
                        </div>
                    </div>
                </section>

                <section class="mt-10">
                    <h2 class="text-2xl">"Environment variables"</h2>
                    <Secrets/>
                </section>
            </ConsolePage>
        </ConsoleShell>
    }
}

#[component]
fn SleepPanel() -> impl IntoView {
    view! {
        <div class="plate bg-paper">
            <div class="flex flex-wrap items-baseline gap-x-4 gap-y-1 border-b border-rule px-6 py-4">
                <span class="inline-flex items-baseline gap-2">
                    <span class="inline-block h-2 w-2 translate-y-[-1px] rounded-full bg-charge" aria-hidden="true"></span>
                    <span class="text-[0.9375rem] font-semibold">"sleeping after 10 minutes idle"</span>
                </span>
                <span class="text-sm text-ink-faint">"nano · nextjs"</span>
            </div>
            <dl class="grid grid-cols-1 gap-px bg-rule sm:grid-cols-3">
                <SleepFigure label="Recent wakes" value="18" note="request wakes measured"/>
                <SleepFigure label="Median wake" value="412 ms" note="this environment"/>
                <SleepFigure label="95th percentile" value="690 ms" note="this environment"/>
            </dl>
            <div class="border-t border-rule px-6 py-5">
                <div class="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-2">
                    <div>
                        <p class="text-[0.9375rem] font-semibold">"Keep this service awake"</p>
                        <p class="mt-1 max-w-[58ch] text-sm leading-relaxed text-ink-soft">
                            "Reserve one nano replica so the first request never waits for a wake."
                        </p>
                    </div>
                    <div class="text-right">
                        <p class="font-mono text-xl tabular-nums">"₵5.00"</p>
                        <p class="mt-0.5 text-[0.8125rem] text-ink-faint">"per month, always"</p>
                    </div>
                </div>
                <button type="button" class="btn btn--solid mt-4">"Keep awake"</button>
                <p class="mt-4 text-[0.8125rem] text-ink-faint">
                    "Storage and databases keep their own prices whether this service is awake or asleep."
                </p>
            </div>
        </div>
    }
}

#[component]
fn SleepFigure(label: &'static str, value: &'static str, note: &'static str) -> impl IntoView {
    view! {
        <div class="bg-paper px-6 py-4">
            <dt class="text-sm text-ink-soft">{label}</dt>
            <dd class="mt-1 font-mono text-2xl tabular-nums">{value}</dd>
            <dd class="mt-1 text-[0.8125rem] text-ink-faint">{note}</dd>
        </div>
    }
}

#[component]
fn DomainPanel() -> impl IntoView {
    view! {
        <div>
            <div class="flex flex-wrap items-baseline justify-between gap-4">
                <h2 class="text-2xl">"Domains"</h2>
                <button type="button" class="text-link text-sm">"Add domain"</button>
            </div>
            <div class="mt-4 space-y-4">
                <div class="plate bg-paper">
                    <div class="flex flex-wrap items-baseline gap-x-4 gap-y-1 border-b border-rule px-5 py-3.5">
                        <span class="inline-flex items-baseline gap-2">
                            <span class="inline-block h-2 w-2 translate-y-[-1px] rounded-full bg-cedi" aria-hidden="true"></span>
                            <span class="text-[0.9375rem] font-semibold">"store.northstar.dev"</span>
                        </span>
                        <span class="text-[0.75rem] text-ink-faint">"canonical"</span>
                        <span class="text-sm text-ink-soft">"serving over HTTPS"</span>
                        <span class="ml-auto flex gap-4 text-[0.8125rem]">
                            <button type="button" class="text-link">"Check again"</button>
                            <button type="button" class="text-ink-faint underline decoration-rule hover:text-fail">"Remove"</button>
                        </span>
                    </div>
                    <div class="px-5 py-4">
                        <p class="text-[0.8125rem] text-ink-soft">
                            "Point these records at Ryokai. DNS changes can take time to appear."
                        </p>
                        <table class="mt-3 w-full border-collapse text-[0.875rem]">
                            <thead>
                                <tr class="border-b border-rule text-left text-[0.75rem] text-ink-faint">
                                    <th scope="col" class="py-1.5 pr-4 font-medium">"Type"</th>
                                    <th scope="col" class="py-1.5 pr-4 font-medium">"Name"</th>
                                    <th scope="col" class="py-1.5 font-medium">"Value"</th>
                                </tr>
                            </thead>
                            <tbody>
                                <tr class="border-b border-rule-soft">
                                    <td class="py-2 pr-4 font-mono text-[0.8125rem]">"CNAME"</td>
                                    <td class="break-all py-2 pr-4 font-mono text-[0.8125rem]">"store"</td>
                                    <td class="break-all py-2 font-mono text-[0.8125rem]">"ingress.ryokai.app"</td>
                                </tr>
                            </tbody>
                        </table>
                    </div>
                </div>
            </div>
        </div>
    }
}

#[component]
fn DatastorePanel() -> impl IntoView {
    view! {
        <div>
            <div class="flex flex-wrap items-baseline justify-between gap-4">
                <h2 class="text-2xl">"Databases"</h2>
                <button type="button" class="text-link text-sm">"Add database"</button>
            </div>
            <ul class="row-list mt-4">
                <li class="bg-paper px-4 py-3.5">
                    <div class="flex flex-wrap items-baseline gap-x-5 gap-y-1">
                        <span class="inline-flex items-baseline gap-2">
                            <span class="inline-block h-2 w-2 translate-y-[-1px] rounded-full bg-cedi" aria-hidden="true"></span>
                            <span class="text-[0.9375rem] font-semibold">"storefront-db"</span>
                        </span>
                        <span class="text-sm text-ink-faint">"PostgreSQL · nano"</span>
                        <span class="font-mono text-[0.8125rem] text-ink-soft">"DATABASE_URL"</span>
                        <span class="ml-auto font-mono text-sm tabular-nums">
                            "₵7.00"<span class="text-ink-faint">" / month"</span>
                        </span>
                    </div>
                    <div class="mt-2 flex flex-wrap items-baseline gap-x-4 gap-y-1 text-[0.8125rem]">
                        <span class="text-ink-faint">"12 backups · restore point 8 minutes ago"</span>
                        <button type="button" class="text-link text-[0.8125rem]">"Restore"</button>
                        <button type="button" class="text-[0.8125rem] text-ink-faint underline decoration-rule hover:text-fail">"Delete"</button>
                    </div>
                </li>
            </ul>
        </div>
    }
}

#[component]
fn Metrics() -> impl IntoView {
    view! {
        <div class="mt-4">
            <div class="flex flex-wrap items-baseline gap-4">
                <div class="flex gap-3">
                    <button type="button" class="border-b-2 border-cedi pb-0.5 text-base text-ink">"1h"</button>
                    <button type="button" class="border-b-2 border-transparent pb-0.5 text-base text-ink-soft">"6h"</button>
                    <button type="button" class="border-b-2 border-transparent pb-0.5 text-base text-ink-soft">"24h"</button>
                </div>
                <span class="text-sm text-ink-faint">"updated just now"</span>
            </div>
            <dl class="rule mt-4 grid grid-cols-2 gap-x-8 gap-y-4 pt-5 sm:grid-cols-3">
                <Metric label="Requests" value="12,840"/>
                <Metric label="Error rate" value="0.04%"/>
                <Metric label="p95 latency" value="84 ms"/>
                <Metric label="CPU" value="18%"/>
                <Metric label="Memory" value="76 MB"/>
                <Metric label="Replicas" value="1"/>
            </dl>
        </div>
    }
}

#[component]
fn Metric(label: &'static str, value: &'static str) -> impl IntoView {
    view! {
        <div>
            <dt class="text-sm text-ink-faint">{label}</dt>
            <dd class="mt-0.5 text-lg tabular-nums">{value}</dd>
        </div>
    }
}

#[component]
fn RevisionList() -> impl IntoView {
    view! {
        <div class="mt-4">
            <ul class="divide-y divide-rule border-t border-rule" data-figures>
                <Revision version="18" commit="4b1df28 · sha256:918ce8733c9a" active=true/>
                <Revision version="17" commit="d04ebc1 · sha256:638cd0f9ee32" active=false/>
                <Revision version="16" commit="688ef3b · sha256:12789ea31f64" active=false/>
            </ul>
        </div>
    }
}

#[component]
fn Revision(version: &'static str, commit: &'static str, active: bool) -> impl IntoView {
    view! {
        <li class="flex flex-wrap items-baseline gap-x-6 gap-y-1 py-3">
            <span class="min-w-[7rem] text-base tabular-nums">
                "revision "{version}
                {active.then(|| view! { <span class="ml-2 text-sm text-cedi">"serving"</span> })}
            </span>
            <span class="min-w-[14rem] flex-1 text-sm text-ink-faint">{commit}</span>
            {(!active).then(|| view! {
                <button type="button" class="text-base text-ink-soft underline decoration-rule hover:text-ink">
                    "Roll back"
                </button>
            })}
        </li>
    }
}

#[component]
fn Secrets() -> impl IntoView {
    view! {
        <div class="mt-4">
            <ul class="space-y-3">
                <li class="flex flex-wrap items-start gap-3">
                    <div class="min-w-[12rem] flex-1">
                        <input value="STRIPE_SECRET_KEY" readonly class="w-full border border-ink/40 bg-paper px-3 py-2 text-base"/>
                    </div>
                    <div class="min-w-[12rem] flex-1">
                        <button type="button" class="w-full border border-ink/40 bg-paper px-3 py-2 text-left text-base text-ink-soft hover:border-ink">
                            "Reveal"
                        </button>
                    </div>
                </li>
                <li class="flex flex-wrap items-start gap-3">
                    <div class="min-w-[12rem] flex-1">
                        <input value="PUBLIC_API_URL" readonly class="w-full border border-ink/40 bg-paper px-3 py-2 text-base"/>
                    </div>
                    <div class="min-w-[12rem] flex-1">
                        <button type="button" class="w-full border border-ink/40 bg-paper px-3 py-2 text-left text-base text-ink-soft hover:border-ink">
                            "Reveal"
                        </button>
                    </div>
                </li>
            </ul>
            <div class="mt-5 flex flex-wrap items-center gap-4">
                <button type="button" class="border border-ink px-4 py-2 text-base transition-colors hover:bg-ink hover:text-paper">"Add variable"</button>
                <button type="button" class="btn btn--solid">"Save changes"</button>
                <span class="text-sm text-ink-faint">"Changes apply on the next deploy."</span>
            </div>
        </div>
    }
}
