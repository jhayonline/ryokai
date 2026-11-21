use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use crate::ui::auth::actions::{SignOut, Viewer, current_viewer};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConsoleSection {
    Projects,
    Deployments,
    Usage,
    Billing,
    Team,
    Settings,
}

/// The workspace slug in the current URL.
pub(super) fn workspace_slug() -> Signal<String> {
    let params = use_params_map();
    Signal::derive(move || params.read().get("workspace").unwrap_or_default())
}

#[component]
pub fn ConsoleShell(active: ConsoleSection, children: Children) -> impl IntoView {
    let slug = workspace_slug();
    // Blocking, so the identity is in the first HTML rather than swapped in later.
    let viewer = Resource::new_blocking(move || slug.get(), |slug| current_viewer(Some(slug)));
    let sign_out = ServerAction::<SignOut>::new();

    view! {
        <div class="console">
            <Suspense>
                {move || Suspend::new(async move {
                    let viewer = viewer.await.ok().flatten();
                    view! { <ConsoleSide active viewer sign_out/> }
                })}
            </Suspense>

            <div class="console__main">
                <Suspense>
                    {move || Suspend::new(async move {
                        viewer
                            .await
                            .ok()
                            .flatten()
                            .filter(|viewer| !viewer.email_verified)
                            .map(|viewer| view! {
                                <p
                                    class="border-b border-rule px-5 py-2.5 text-[0.875rem] text-ink-soft"
                                    role="status"
                                >
                                    "Confirm your email address: we sent a link to "
                                    {viewer.email}
                                    "."
                                </p>
                            })
                    })}
                </Suspense>
                {children()}
            </div>
        </div>
    }
}

#[component]
fn ConsoleSide(
    active: ConsoleSection,
    viewer: Option<Viewer>,
    sign_out: ServerAction<SignOut>,
) -> impl IntoView {
    let email = viewer
        .as_ref()
        .map(|viewer| viewer.email.clone())
        .unwrap_or_default();
    let workspace = viewer.and_then(|viewer| viewer.workspace);
    let (name, role) = workspace
        .map(|workspace| (workspace.name, workspace.role))
        .unwrap_or_default();
    let glyph = name
        .chars()
        .next()
        .map(|first| first.to_uppercase().collect::<String>())
        .unwrap_or_default();

    view! {
        <aside class="console__side">
            <a href="/" class="rail-brand" aria-label="Ryokai home">
                "Ryo"<b>"kai"</b>
            </a>

            <div class="min-w-0 flex-1 lg:flex-none">
                <div class="switcher switcher--static">
                    <span class="switcher__glyph" aria-hidden="true">{glyph}</span>
                    <span class="min-w-0 flex-1 text-left">
                        <span class="block truncate text-[0.9375rem] font-semibold text-ink">
                            {name}
                        </span>
                        <span class="block text-[0.75rem] text-ink-faint">{role}</span>
                    </span>
                </div>
            </div>

            <WorkspaceNav active=active/>

            <div class="ml-auto lg:ml-0 lg:mt-auto lg:w-full lg:border-t lg:border-rule lg:pt-3">
                <p
                    class="hidden truncate px-1.5 text-[0.8125rem] text-ink-faint lg:block"
                    title=email.clone()
                >
                    {email.clone()}
                </p>
                <ActionForm action=sign_out attr:class="lg:mt-1 lg:px-1.5">
                    <button
                        type="submit"
                        class="text-[0.875rem] text-ink-faint underline decoration-rule hover:text-ink"
                        disabled=move || sign_out.pending().get()
                    >
                        "Sign out"
                    </button>
                </ActionForm>
            </div>
        </aside>
    }
}

const SECTIONS: [(ConsoleSection, &str, &str); 6] = [
    (ConsoleSection::Projects, "", "Projects"),
    (ConsoleSection::Deployments, "/deployments", "Deployments"),
    (ConsoleSection::Usage, "/usage", "Usage"),
    (ConsoleSection::Billing, "/billing", "Billing"),
    (ConsoleSection::Team, "/team", "Team"),
    (ConsoleSection::Settings, "/settings", "Settings"),
];

#[component]
pub fn WorkspaceNav(active: ConsoleSection) -> impl IntoView {
    let slug = workspace_slug();

    view! {
        <nav class="side-nav" aria-label="Workspace">
            {SECTIONS
                .into_iter()
                .map(|(section, path, label)| view! {
                    <NavItem
                        href=Signal::derive(move || format!("/{}{path}", slug.get()))
                        label=label
                        current=active == section
                        glyph=section
                    />
                })
                .collect_view()}
        </nav>
    }
}

#[component]
fn NavItem(
    href: Signal<String>,
    label: &'static str,
    current: bool,
    glyph: ConsoleSection,
) -> impl IntoView {
    view! {
        <a
            href=href
            aria-current=current.then_some("page")
            class="side-nav__item"
        >
            <NavGlyph glyph=glyph/>
            <span>{label}</span>
        </a>
    }
}

#[component]
fn NavGlyph(glyph: ConsoleSection) -> impl IntoView {
    view! {
        <svg
            viewBox="0 0 16 16"
            aria-hidden="true"
            class="size-4 shrink-0"
            fill="none"
            stroke="currentColor"
            stroke-width="1.4"
            stroke-linecap="round"
            stroke-linejoin="round"
        >
            {match glyph {
                ConsoleSection::Projects => view! {
                    <g>
                        <rect x="2" y="2" width="5" height="5" rx="1"/>
                        <rect x="9" y="2" width="5" height="5" rx="1"/>
                        <rect x="2" y="9" width="5" height="5" rx="1"/>
                        <rect x="9" y="9" width="5" height="5" rx="1"/>
                    </g>
                }.into_any(),
                ConsoleSection::Deployments => view! {
                    <g>
                        <path d="M8 1.6 14 5v6l-6 3.4L2 11V5z"/>
                        <path d="M2 5l6 3.4L14 5"/>
                        <path d="M8 8.4v6"/>
                    </g>
                }.into_any(),
                ConsoleSection::Billing => view! {
                    <g>
                        <rect x="1.8" y="3.6" width="12.4" height="8.8" rx="1.6"/>
                        <path d="M1.8 6.8h12.4"/>
                        <path d="M4.4 10.2h2.4"/>
                    </g>
                }.into_any(),
                ConsoleSection::Usage => view! {
                    <g>
                        <path d="M2 13.2h12"/>
                        <path d="M4 13V9"/>
                        <path d="M7.3 13V5"/>
                        <path d="M10.7 13v-3"/>
                        <path d="M14 13V7"/>
                    </g>
                }.into_any(),
                ConsoleSection::Team => view! {
                    <g>
                        <circle cx="6" cy="5.4" r="2.4"/>
                        <path d="M1.8 13.6c.5-2.2 2.2-3.5 4.2-3.5s3.7 1.3 4.2 3.5"/>
                        <path d="M11 3.3a2.4 2.4 0 0 1 0 4.5"/>
                        <path d="M12.1 10.5c1 .5 1.8 1.6 2.1 3.1"/>
                    </g>
                }.into_any(),
                ConsoleSection::Settings => view! {
                    <g>
                        <circle cx="8" cy="8" r="2.1"/>
                        <path d="M8 1.5v1.8M8 12.7v1.8M14.5 8h-1.8M3.3 8H1.5M12.6 3.4l-1.3 1.3M4.7 11.3l-1.3 1.3M12.6 12.6l-1.3-1.3M4.7 4.7 3.4 3.4"/>
                    </g>
                }.into_any(),
            }}
        </svg>
    }
}

#[component]
pub fn WorkspaceTabs(active: ConsoleSection) -> impl IntoView {
    let slug = workspace_slug();

    view! {
        <nav class="flex gap-6" aria-label="Workspace pages">
            {SECTIONS
                .into_iter()
                .filter(|(section, _, _)| *section != ConsoleSection::Billing)
                .map(|(section, path, label)| view! {
                    <Tab
                        href=Signal::derive(move || format!("/{}{path}", slug.get()))
                        label=label
                        current=active == section
                    />
                })
                .collect_view()}
        </nav>
    }
}

#[component]
fn Tab(href: Signal<String>, label: &'static str, current: bool) -> impl IntoView {
    let class = if current {
        "-mb-px border-b-2 border-cedi pb-3 text-base text-ink"
    } else {
        "-mb-px border-b-2 border-transparent pb-3 text-base text-ink-soft hover:text-ink"
    };

    view! {
        <a href=href aria-current=current.then_some("page") class=class>{label}</a>
    }
}

#[component]
pub fn ConsolePage(
    title: &'static str,
    #[prop(optional)] meta: Option<&'static str>,
    #[prop(optional)] back_href: Option<&'static str>,
    #[prop(optional)] back_label: Option<&'static str>,
    #[prop(optional)] prose: bool,
    #[prop(optional)] actions: Option<Children>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="console__bar">
            <div class="min-w-0">
                {back_href.zip(back_label).map(|(href, label)| view! {
                    <a
                        href=href
                        class="mb-0.5 block truncate text-[0.8125rem] text-ink-faint hover:text-ink"
                    >
                        "← "{label}
                    </a>
                })}
                <div class="flex flex-wrap items-baseline gap-x-3">
                    <h1 class="truncate text-[1.0625rem] font-semibold">{title}</h1>
                    {meta.map(|value| view! {
                        <span class="text-[0.875rem] text-ink-faint">{value}</span>
                    })}
                </div>
            </div>
            {actions.map(|content| view! { <div class="ml-auto">{content()}</div> })}
        </div>

        <div class="console__body">
            <div class=if prose { "max-w-2xl" } else { "max-w-6xl" }>
                {children()}
            </div>
        </div>
    }
}

#[component]
pub(super) fn Status(
    status: &'static str,
    #[prop(optional)] framework: Option<&'static str>,
) -> impl IntoView {
    let (dot, colour) = match status {
        "failed" => ("bg-fail", "text-fail"),
        "sleeping" => ("bg-charge", "text-charge"),
        "live" | "running" => ("bg-cedi", "text-cedi"),
        "detecting" | "building" | "publishing" | "releasing" => {
            ("animate-pulse bg-work", "text-work")
        }
        _ => ("bg-ink-faint", "text-ink-faint"),
    };

    view! {
        <span class="inline-flex items-baseline gap-2">
            <span
                aria-hidden="true"
                class=format!("inline-block h-2 w-2 translate-y-[-1px] rounded-full {dot}")
            ></span>
            <span class=format!("text-[0.9375rem] {colour}")>{status}</span>
            {framework.filter(|value| *value != "unknown").map(|value| view! {
                <span class="text-sm text-ink-faint">{value}</span>
            })}
        </span>
    }
}
