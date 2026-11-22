use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use super::actions::{AuditLine, AuditView, load_audit};
use super::kit::EmptyState;
use super::shell::{ConsolePage, ConsoleSection, ConsoleShell, workspace_slug};

#[component]
pub fn AuditPage() -> impl IntoView {
    let slug = workspace_slug();
    let query = use_query_map();
    let before = Signal::derive(move || query.read().get("before"));
    let log = Resource::new_blocking(
        move || (slug.get(), before.get()),
        |(slug, before)| load_audit(slug, before),
    );

    view! {
        <ConsoleShell active=ConsoleSection::Audit>
            <ConsolePage title="Audit log">
                <p class="mt-3 max-w-[62ch] text-base leading-relaxed text-ink-soft">
                    "Every change to this workspace, its team and its settings, newest first. Entries are written with the change itself and are never edited or deleted."
                </p>
                <Suspense>
                    {move || Suspend::new(async move {
                        match log.await.ok().flatten() {
                            None => view! {
                                <p class="mt-8 text-base text-ink-soft">"This log is not available."</p>
                            }.into_any(),
                            Some(AuditView::Refused { role }) => view! {
                                <p class="mt-8 max-w-[56ch] text-base text-ink-soft" role="status">
                                    "The audit log is for maintainers and owners. Your role here is "
                                    {role}
                                    ", so ask one of them if you need to see what changed."
                                </p>
                            }.into_any(),
                            Some(AuditView::Page { entries, next }) => {
                                let older = next.map(|next| {
                                    let href = format!("/{}/audit?before={next}", slug.get_untracked());
                                    view! {
                                        <a href=href class="mt-6 inline-block text-base underline decoration-rule hover:decoration-ink">
                                            "Older entries"
                                        </a>
                                    }
                                });
                                view! {
                                    <AuditTable entries/>
                                    {older}
                                }.into_any()
                            }
                        }
                    })}
                </Suspense>
            </ConsolePage>
        </ConsoleShell>
    }
}

#[component]
fn AuditTable(entries: Vec<AuditLine>) -> impl IntoView {
    if entries.is_empty() {
        return view! {
            <div class="mt-8">
                <EmptyState
                    title="Nothing has been recorded yet"
                    text="Every change to this workspace (who joined, what deployed, which variable changed) is written here as it happens."
                />
            </div>
        }
        .into_any();
    }
    view! {
        <table class="mt-8 w-full border-collapse text-base">
            <thead>
                <tr class="border-b border-ink text-left">
                    <th scope="col" class="py-2 pr-4 font-normal">"When (UTC)"</th>
                    <th scope="col" class="py-2 pr-4 font-normal">"Who"</th>
                    <th scope="col" class="py-2 pr-4 font-normal">"What"</th>
                    <th scope="col" class="py-2 font-normal">"Change"</th>
                </tr>
            </thead>
            <tbody>
                {entries.into_iter().map(|entry| view! {
                    <tr class="border-b border-rule align-top">
                        <td class="whitespace-nowrap py-3 pr-4 font-mono text-[0.8125rem] text-ink-soft">{entry.when}</td>
                        <td class="py-3 pr-4 text-[0.9375rem]">{entry.actor}</td>
                        <td class="py-3 pr-4">
                            <code class="text-[0.875rem]">{entry.action}</code>
                            <span class="block text-sm text-ink-faint">{entry.subject}</span>
                        </td>
                        <td class="py-3 text-[0.875rem] text-ink-soft">{entry.change}</td>
                    </tr>
                }).collect_view()}
            </tbody>
        </table>
    }
    .into_any()
}
