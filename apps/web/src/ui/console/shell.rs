use leptos::prelude::*;
use leptos_router::hooks::use_params_map;

use super::actions::CreateWorkspace;
use super::avatar::{Avatar, Changed};
use super::balance::BalanceBanner;
use crate::ui::auth::actions::{SignOut, Viewer, WorkspaceLink, current_viewer};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ConsoleSection {
    Overview,
    Projects,
    Deployments,
    Domains,
    Databases,
    Usage,
    Billing,
    Team,
    Audit,
    Settings,
}

/// The workspace slug in the current URL.
pub(super) fn workspace_slug() -> Signal<String> {
    let params = use_params_map();
    Signal::derive(move || params.read().get("workspace").unwrap_or_default())
}

impl ConsoleSection {
    const fn label(self) -> &'static str {
        match self {
            Self::Overview => "Overview",
            Self::Projects => "Projects",
            Self::Deployments => "Deployments",
            Self::Domains => "Domains",
            Self::Databases => "Databases",
            Self::Usage => "Usage",
            Self::Billing => "Billing",
            Self::Team => "Team",
            Self::Audit => "Audit log",
            Self::Settings => "Settings",
        }
    }

    const fn path(self) -> &'static str {
        match self {
            Self::Overview => "",
            Self::Projects => "/projects",
            Self::Deployments => "/deployments",
            Self::Domains => "/domains",
            Self::Databases => "/databases",
            Self::Usage => "/usage",
            Self::Billing => "/billing",
            Self::Team => "/team",
            Self::Audit => "/audit",
            Self::Settings => "/settings",
        }
    }
}

/// The navigation, in groups: the work, what is coming, the money, the people.
const GROUPS: [&[Nav]; 4] = [
    &[
        Nav::Page(ConsoleSection::Overview),
        Nav::Page(ConsoleSection::Projects),
        Nav::Page(ConsoleSection::Deployments),
    ],
    &[
        Nav::Page(ConsoleSection::Domains),
        Nav::Page(ConsoleSection::Databases),
    ],
    &[
        Nav::Page(ConsoleSection::Usage),
        Nav::Page(ConsoleSection::Billing),
    ],
    &[
        Nav::Page(ConsoleSection::Team),
        Nav::Page(ConsoleSection::Audit),
        Nav::Page(ConsoleSection::Settings),
    ],
];

#[derive(Clone, Copy)]
enum Nav {
    Page(ConsoleSection),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Glyph {
    Section(ConsoleSection),
}

#[component]
pub fn ConsoleShell(active: ConsoleSection, children: Children) -> impl IntoView {
    let slug = workspace_slug();
    // A picture changed in the settings is changed in the bar as well.
    let changed = Changed::default();
    provide_context(changed);
    // Blocking, so the identity is in the first HTML rather than swapped in later.
    let viewer = Resource::new_blocking(move || slug.get(), |slug| current_viewer(Some(slug)));
    let sign_out = ServerAction::<SignOut>::new();

    view! {
        <div class="console">
            // `external` leaves it to the browser, which moves the focus as well.
            <a href="#main" rel="external" class="skip-link">"Skip to content"</a>
            <Suspense>
                {move || Suspend::new(async move {
                    let viewer = viewer.await.ok().flatten();
                    view! { <ConsoleSide active viewer/> }
                })}
            </Suspense>

            <div class="console__main">
                <Suspense>
                    {move || Suspend::new(async move {
                        let viewer = viewer.await.ok().flatten();
                        view! { <ConsoleTop active viewer sign_out/> }
                    })}
                </Suspense>
                <main id="main" tabindex="-1" class="console__panel">
                    <Suspense>
                        {move || Suspend::new(async move {
                            viewer
                                .await
                                .ok()
                                .flatten()
                                .filter(|viewer| !viewer.email_verified)
                                .map(|viewer| view! {
                                    <p
                                        class="break-words border-b border-rule bg-charge-wash px-4 py-2.5 text-[0.875rem] text-charge sm:px-8 lg:rounded-t-2xl"
                                        role="status"
                                    >
                                        "Confirm your email address: we sent a link to "
                                        {viewer.email}
                                        "."
                                    </p>
                                })
                        })}
                    </Suspense>
                    // Billing has its own, which changes as payments arrive.
                    {(active != ConsoleSection::Billing).then(|| view! {
                        <Suspense>
                            {move || Suspend::new(async move {
                                viewer
                                    .await
                                    .ok()
                                    .flatten()
                                    .and_then(|viewer| viewer.workspace)
                                    .map(|workspace| view! {
                                        <BalanceBanner workspace=workspace.slug initial=workspace.balance/>
                                    })
                            })}
                        </Suspense>
                    })}
                    {children()}
                </main>
            </div>
        </div>
    }
}

#[component]
fn ConsoleSide(active: ConsoleSection, viewer: Option<Viewer>) -> impl IntoView {
    let show_audit = can_read_audit(viewer.as_ref());

    view! {
        <aside class="console__side">
            <a href="/" class="rail-brand" aria-label="Ryokai home">
                "Ryo"<b>"kai"</b>
            </a>
            <WorkspaceNav active=active show_audit=show_audit/>
        </aside>
    }
}

fn can_read_audit(viewer: Option<&Viewer>) -> bool {
    viewer
        .and_then(|viewer| viewer.workspace.as_ref())
        .is_some_and(|workspace| workspace.can("audit.read"))
}

/// The top bar's menus share this name, so the browser keeps only one open.
const TOP_MENU: &str = "top-menu";

/// The sidebar's links, on a screen too narrow for the sidebar.
///
/// A `<details>` element, like the bar's other menus, so it opens while the app is
/// still downloading, which takes a while on slow data.
#[component]
fn PagesMenu(active: ConsoleSection, show_audit: bool) -> impl IntoView {
    view! {
        <details class="top-menu pages-menu" name=TOP_MENU>
            <summary class="pages-menu__button">
                <svg viewBox="0 0 16 16" aria-hidden="true" class="size-5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round">
                    <path d="M2.5 4.5h11M2.5 8h11M2.5 11.5h11"/>
                </svg>
                <span class="sr-only">"Menu"</span>
            </summary>
            <div class="top-menu__panel pages-menu__panel">
                <WorkspaceNav active show_audit/>
                <a href="/" class="rail-brand" aria-label="Ryokai home">
                    "Ryo"<b>"kai"</b>
                </a>
            </div>
        </details>
    }
}

/// Closes the bar's open menu on Escape, and on a press outside it or on one of its
/// links. Until the app has loaded, a menu still closes from its own button.
fn close_top_menus() {
    #[cfg(feature = "hydrate")]
    Effect::new(move |_| {
        use leptos::leptos_dom::helpers::window_event_listener;
        use wasm_bindgen::JsCast as _;

        fn open_menu() -> Option<web_sys::Element> {
            document()
                .query_selector("details.top-menu[open]")
                .ok()
                .flatten()
        }

        let pressed = window_event_listener(leptos::ev::click, |event| {
            let (Some(menu), Some(target)) = (
                open_menu(),
                event
                    .target()
                    .and_then(|target| target.dyn_into::<web_sys::Element>().ok()),
            ) else {
                return;
            };
            let inside = target.closest("details.top-menu").ok().flatten();
            let on_link = target.closest("a").ok().flatten().is_some();
            if inside.as_ref() != Some(&menu) || on_link {
                let _ = menu.remove_attribute("open");
            }
        });
        let escaped = window_event_listener(leptos::ev::keydown, |event| {
            if event.key() != "Escape" {
                return;
            }
            let Some(menu) = open_menu() else {
                return;
            };
            let button = menu
                .query_selector("summary")
                .ok()
                .flatten()
                .and_then(|button| button.dyn_into::<web_sys::HtmlElement>().ok());
            let _ = menu.remove_attribute("open");
            if let Some(button) = button {
                let _ = button.focus();
            }
        });
        on_cleanup(move || {
            pressed.remove();
            escaped.remove();
        });
    });
}

/// The signed-in person: a round initial that opens their email, their settings and
/// the way out.
#[component]
fn AccountMenu(
    person: String,
    email: String,
    avatar: Option<String>,
    settings: String,
    sign_out: ServerAction<SignOut>,
) -> impl IntoView {
    let picture = Changed::latest(|changed| changed.person, avatar);

    view! {
        <details class="account top-menu" name=TOP_MENU>
            <summary class="account__button" title=email.clone()>
                <Avatar class="account__glyph" name=person picture/>
                <span class="sr-only">"Your account"</span>
            </summary>
            <div class="account__menu top-menu__panel">
                <p class="truncate px-2.5 pb-2 pt-1.5 text-[0.875rem] text-ink-faint">{email}</p>
                <a href=settings class="account__item">"Settings"</a>
                <ActionForm action=sign_out>
                    <button
                        type="submit"
                        class="account__item"
                        disabled=move || sign_out.pending().get()
                    >
                        "Sign out"
                    </button>
                </ActionForm>
            </div>
        </details>
    }
}

/// The bar above the panel: which workspace, where in it, and the one thing people
/// most often come to do.
#[component]
fn ConsoleTop(
    active: ConsoleSection,
    viewer: Option<Viewer>,
    sign_out: ServerAction<SignOut>,
) -> impl IntoView {
    close_top_menus();
    let show_audit = can_read_audit(viewer.as_ref());
    let email = viewer
        .as_ref()
        .map(|viewer| viewer.email.clone())
        .unwrap_or_default();
    let person = viewer
        .as_ref()
        .map(|viewer| viewer.name.clone())
        .unwrap_or_default();
    let avatar = viewer.as_ref().and_then(|viewer| viewer.avatar.clone());
    let joined = viewer
        .as_ref()
        .map(|viewer| viewer.workspaces.clone())
        .unwrap_or_default();
    let (name, role, current, logo) = viewer
        .and_then(|viewer| viewer.workspace)
        .map(|workspace| {
            (
                workspace.name,
                workspace.role,
                workspace.slug,
                workspace.logo,
            )
        })
        .unwrap_or_default();
    let section_href = format!("/{current}{}", active.path());
    let new_project = format!("/{current}/new");
    let settings = format!("/{current}/settings");

    view! {
        <header class="console__top">
            <PagesMenu active show_audit/>
            <WorkspaceSwitcher name role current logo joined/>
            <nav class="crumbs" aria-label="You are here">
                <span class="crumbs__sep" aria-hidden="true">"/"</span>
                <a href=section_href aria-current="page" class="truncate">{active.label()}</a>
            </nav>
            <a href=new_project class="btn btn--solid console__new">
                <svg viewBox="0 0 16 16" aria-hidden="true" class="size-4" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round">
                    <path d="M8 3v10M3 8h10"/>
                </svg>
                <span class="sr-only sm:not-sr-only">"New project"</span>
            </a>
            <AccountMenu person email avatar settings sign_out/>
        </header>
    }
}

/// The workspace's name and the viewer's role; opens a menu of every workspace they
/// belong to, and a form to start another.
///
/// A `<details>` element rather than a scripted menu, so it opens while the app is
/// still downloading.
#[component]
fn WorkspaceSwitcher(
    name: String,
    role: String,
    current: String,
    logo: Option<String>,
    joined: Vec<WorkspaceLink>,
) -> impl IntoView {
    let create = ServerAction::<CreateWorkspace>::new();
    let problem = move || {
        create
            .value()
            .get()
            .and_then(Result::ok)
            .and_then(|state| state.problem("name").or_else(|| state.problem("")))
    };
    let picture = Changed::latest(|changed| changed.logo, logo);
    let shown = name.clone();

    view! {
        <details class="top-menu workspace-menu" name=TOP_MENU>
            <summary class="switcher cursor-pointer list-none">
                <Avatar class="switcher__glyph" name=shown picture/>
                <span class="min-w-0 text-left">
                    <span class="block max-w-[14rem] truncate text-[0.9375rem] font-semibold leading-tight text-ink">
                        {name}
                    </span>
                    <span class="block text-[0.75rem] leading-tight text-ink-faint">{role}</span>
                </span>
                <svg viewBox="0 0 16 16" aria-hidden="true" class="ml-1 size-3.5 shrink-0 text-ink-faint" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
                    <path d="m5 6.5 3-3 3 3M5 9.5l3 3 3-3"/>
                </svg>
                <span class="sr-only">"Switch workspace"</span>
            </summary>
            <div class="switcher__menu top-menu__panel">
                <nav aria-label="Your workspaces">
                    {joined
                        .into_iter()
                        .map(|workspace| {
                            let here = workspace.slug == current;
                            let shown = workspace.name.clone();
                            let logo = if here {
                                picture
                            } else {
                                Signal::stored(workspace.logo)
                            };
                            view! {
                                <a
                                    href=format!("/{}", workspace.slug)
                                    class="switcher__option"
                                    aria-current=here.then_some("page")
                                >
                                    <Avatar class="switcher__glyph" name=shown picture=logo/>
                                    <span class="min-w-0 flex-1 truncate">{workspace.name}</span>
                                    {here.then(|| view! {
                                        <span class="text-[0.75rem] text-ink-faint">"current"</span>
                                    })}
                                </a>
                            }
                        })
                        .collect_view()}
                </nav>
                <ActionForm action=create attr:novalidate=true attr:class="mt-1 border-t border-rule p-1.5 pt-2.5">
                    <label for="new-workspace-name" class="block text-[0.8125rem] text-ink-soft">
                        "New workspace"
                    </label>
                    <div class="mt-1.5 flex gap-2">
                        <input
                            id="new-workspace-name"
                            name="name"
                            placeholder="Name"
                            class="control min-w-0 flex-1"
                        />
                        <button type="submit" class="btn btn--solid h-9 px-3">
                            "Create"
                        </button>
                    </div>
                    {move || problem().map(|message| view! {
                        <p class="mt-1.5 text-[0.8125rem] text-fail" role="alert">{message}</p>
                    })}
                </ActionForm>
            </div>
        </details>
    }
}

#[component]
pub fn WorkspaceNav(active: ConsoleSection, #[prop(optional)] show_audit: bool) -> impl IntoView {
    let slug = workspace_slug();

    view! {
        <nav class="side-nav" aria-label="Workspace">
            {GROUPS
                .into_iter()
                .map(|group| view! {
                    <div class="side-nav__group flex flex-col gap-0.5">
                        {group
                            .iter()
                            .copied()
                            .filter(move |item| show_audit || !matches!(item, Nav::Page(ConsoleSection::Audit)))
                            .map(|item| match item {
                                Nav::Page(section) => view! {
                                    <a
                                        href=move || format!("/{}{}", slug.get(), section.path())
                                        aria-current=(active == section).then_some("page")
                                        class="side-nav__item"
                                    >
                                        <NavGlyph glyph=Glyph::Section(section)/>
                                        <span>{section.label()}</span>
                                    </a>
                                }.into_any(),
                            })
                            .collect_view()}
                    </div>
                })
                .collect_view()}
        </nav>
    }
}

#[component]
fn NavGlyph(glyph: Glyph) -> impl IntoView {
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
                Glyph::Section(ConsoleSection::Overview) => view! {
                    <g>
                        <path d="M2.2 7.4 8 2.6l5.8 4.8"/>
                        <path d="M3.6 6.4v7h3.2V10h2.4v3.4h3.2v-7"/>
                    </g>
                }.into_any(),
                Glyph::Section(ConsoleSection::Projects) => view! {
                    <g>
                        <rect x="2" y="2" width="5" height="5" rx="1"/>
                        <rect x="9" y="2" width="5" height="5" rx="1"/>
                        <rect x="2" y="9" width="5" height="5" rx="1"/>
                        <rect x="9" y="9" width="5" height="5" rx="1"/>
                    </g>
                }.into_any(),
                Glyph::Section(ConsoleSection::Deployments) => view! {
                    <g>
                        <path d="M8 1.6 14 5v6l-6 3.4L2 11V5z"/>
                        <path d="M2 5l6 3.4L14 5"/>
                        <path d="M8 8.4v6"/>
                    </g>
                }.into_any(),
                Glyph::Section(ConsoleSection::Billing) => view! {
                    <g>
                        <rect x="1.8" y="3.6" width="12.4" height="8.8" rx="1.6"/>
                        <path d="M1.8 6.8h12.4"/>
                        <path d="M4.4 10.2h2.4"/>
                    </g>
                }.into_any(),
                Glyph::Section(ConsoleSection::Usage) => view! {
                    <g>
                        <path d="M2 13.2h12"/>
                        <path d="M4 13V9"/>
                        <path d="M7.3 13V5"/>
                        <path d="M10.7 13v-3"/>
                        <path d="M14 13V7"/>
                    </g>
                }.into_any(),
                Glyph::Section(ConsoleSection::Team) => view! {
                    <g>
                        <circle cx="6" cy="5.4" r="2.4"/>
                        <path d="M1.8 13.6c.5-2.2 2.2-3.5 4.2-3.5s3.7 1.3 4.2 3.5"/>
                        <path d="M11 3.3a2.4 2.4 0 0 1 0 4.5"/>
                        <path d="M12.1 10.5c1 .5 1.8 1.6 2.1 3.1"/>
                    </g>
                }.into_any(),
                Glyph::Section(ConsoleSection::Audit) => view! {
                    <g>
                        <rect x="2.6" y="1.8" width="10.8" height="12.4" rx="1.4"/>
                        <path d="M5.2 5.4h5.6M5.2 8h5.6M5.2 10.6h3.4"/>
                    </g>
                }.into_any(),
                Glyph::Section(ConsoleSection::Settings) => view! {
                    <g>
                        <circle cx="8" cy="8" r="2.1"/>
                        <path d="M8 1.5v1.8M8 12.7v1.8M14.5 8h-1.8M3.3 8H1.5M12.6 3.4l-1.3 1.3M4.7 11.3l-1.3 1.3M12.6 12.6l-1.3-1.3M4.7 4.7 3.4 3.4"/>
                    </g>
                }.into_any(),
                Glyph::Section(ConsoleSection::Domains) => view! {
                    <g>
                        <circle cx="8" cy="8" r="6.2"/>
                        <path d="M1.8 8h12.4M8 1.8c1.8 1.7 2.7 3.8 2.7 6.2S9.8 12.5 8 14.2M8 1.8C6.2 3.5 5.3 5.6 5.3 8s.9 4.5 2.7 6.2"/>
                    </g>
                }.into_any(),
                Glyph::Section(ConsoleSection::Databases) => view! {
                    <g>
                        <ellipse cx="8" cy="3.8" rx="5.4" ry="2"/>
                        <path d="M2.6 3.8v8.4c0 1.1 2.4 2 5.4 2s5.4-.9 5.4-2V3.8M2.6 8c0 1.1 2.4 2 5.4 2s5.4-.9 5.4-2"/>
                    </g>
                }.into_any(),
            }}
        </svg>
    }
}

#[component]
pub fn ConsolePage(
    #[prop(into)] title: String,
    #[prop(optional, into)] meta: Option<String>,
    #[prop(optional, into)] back_href: Option<String>,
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

/// A status as a badge: a dot and the word, on a wash of the status's own ink.
#[component]
pub(super) fn Status(
    #[prop(into)] status: String,
    #[prop(optional, into)] framework: Option<String>,
) -> impl IntoView {
    let tone = match status.as_str() {
        "failed" => "badge--failed",
        "sleeping" => "badge--sleeping",
        "live" | "running" | "ready" => "badge--live",
        "not found" | "certificate failed" => "badge--failed",
        "queued"
        | "detecting"
        | "building"
        | "publishing"
        | "releasing"
        | "setting up"
        | "removing"
        | "checking DNS"
        | "issuing certificate" => "badge--working",
        _ => "",
    };

    view! {
        <span class="inline-flex items-center gap-2">
            <span class=format!("badge {tone}")>{status}</span>
            {framework.filter(|value| value != "unknown").map(|value| view! {
                <span class="text-sm text-ink-faint">{value}</span>
            })}
        </span>
    }
}
