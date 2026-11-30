use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use super::actions::{AuditLine, AuditView, load_audit};
use super::kit::{EmptyState, PageHeader, Skeleton};
use super::shell::{ConsoleSection, ConsoleShell, workspace_slug};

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
            <div class="console__body pt-8">
                <PageHeader
                    title="Audit log"
                    description="Every change to this workspace, its team and its settings, newest first. Entries are written with the change itself and are never edited or deleted."
                />
                <Suspense fallback=|| view! { <Skeleton class="h-64 w-full rounded-xl"/> }>
                    {move || Suspend::new(async move {
                        match log.await.ok().flatten() {
                            None => view! { <p class="text-ink-soft">"This log is not available."</p> }.into_any(),
                            Some(AuditView::Refused { role }) => view! {
                                <EmptyState
                                    title="The audit log is for maintainers and owners"
                                    text=format!("Your role here is {role}. Ask a maintainer or owner if you need to see what changed.")
                                />
                            }.into_any(),
                            Some(AuditView::Page { entries, next }) => {
                                let older = next.map(|next| {
                                    let href = format!("/{}/audit?before={next}", slug.get_untracked());
                                    view! { <a href=href class="btn btn--ghost mt-6">"Older entries"</a> }
                                });
                                view! {
                                    <AuditFeed entries/>
                                    {older}
                                }.into_any()
                            }
                        }
                    })}
                </Suspense>
            </div>
        </ConsoleShell>
    }
}

/// What an action code means, in words. Unknown codes are shown as they are.
fn phrase(action: &str) -> String {
    match action {
        "workspace.created" => "created the workspace",
        "workspace.updated" => "renamed the workspace",
        "workspace.logo_changed" => "changed the workspace logo",
        "member.invited" => "invited someone",
        "member.role_changed" => "changed a role",
        "member.removed" => "removed a member",
        "password.changed" => "changed their password",
        "password.reset" => "reset their password",
        "email.verified" => "confirmed their email",
        "session.revoked" => "signed out a session",
        "github.connected" => "connected GitHub",
        "project.connected" => "added a project",
        "deployment.queued" => "deployed",
        "environment.rolled_back" => "rolled back",
        "environment.updated" => "changed what a project builds",
        "secret.updated" => "changed environment variables",
        "secret.revealed" => "revealed a variable",
        "datastore.created" => "added a database",
        "datastore.removed" => "removed a database",
        "domain.added" => "added a domain",
        "domain.removed" => "removed a domain",
        "domain.made_primary" => "changed the primary domain",
        "datastore.restored" => "restored a database",
        "wallet.top_up_started" => "started a top-up",
        other => other,
    }
    .to_owned()
}

#[component]
fn AuditFeed(entries: Vec<AuditLine>) -> impl IntoView {
    if entries.is_empty() {
        return view! {
            <EmptyState
                title="Nothing has been recorded yet"
                text="Every change to this workspace (who joined, what deployed, which variable changed) is written here as it happens."
            />
        }
        .into_any();
    }
    // `when` is "2026-11-21 14:03" (UTC, which is Accra's time): the date groups, the
    // time sits beside each entry.
    let mut days: Vec<(String, Vec<AuditLine>)> = Vec::new();
    for entry in entries {
        let day = entry.when.split(' ').next().unwrap_or_default().to_owned();
        match days.last_mut() {
            Some((current, group)) if *current == day => group.push(entry),
            _ => days.push((day, vec![entry])),
        }
    }
    days.into_iter()
        .map(|(day, entries)| {
            view! {
                <section class="day-group">
                    <h2 class="day-group__title">{day}</h2>
                    <ul class="row-list">
                        {entries.into_iter().map(|entry| view! { <AuditEntry entry/> }).collect_view()}
                    </ul>
                </section>
            }
        })
        .collect_view()
        .into_any()
}

#[component]
fn AuditEntry(entry: AuditLine) -> impl IntoView {
    let initial = entry
        .actor
        .chars()
        .next()
        .map(|first| first.to_uppercase().collect::<String>())
        .unwrap_or_default();
    let time = entry.when.split(' ').nth(1).unwrap_or_default().to_owned();
    view! {
        <li class="member items-start">
            <span class="member__glyph" aria-hidden="true">{initial}</span>
            <span class="min-w-0 flex-1">
                <span class="block">
                    <span class="font-semibold text-ink">{entry.actor}</span>
                    <span class="text-ink-soft">{format!(" {}", phrase(&entry.action))}</span>
                </span>
                <span class="mt-0.5 block text-[0.875rem] text-ink-faint">
                    {entry.subject}
                    <code class="ml-2 font-mono text-[0.75rem]">{entry.action}</code>
                </span>
                {(!entry.change.is_empty()).then(|| view! {
                    <span class="audit-change">{entry.change}</span>
                })}
            </span>
            <span class="shrink-0 font-mono text-[0.8125rem] text-ink-faint">{time}</span>
        </li>
    }
}
