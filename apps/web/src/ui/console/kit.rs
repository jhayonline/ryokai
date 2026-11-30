//! Pieces every console page is built from, so the pages agree with each other.

use leptos::prelude::*;
use leptos_meta::Title;

use super::art::{Art, Illustration};

/// A section's opening, and the name of its browser tab: a title, a sentence about it, an optional drawing, and the
/// actions that belong to the whole section.
#[component]
pub fn PageHeader(
    #[prop(into)] title: String,
    #[prop(optional, into)] description: Option<String>,
    #[prop(optional)] art: Option<Art>,
    #[prop(optional)] actions: Option<Children>,
) -> impl IntoView {
    view! {
        <Title text=format!("{title} · Ryokai")/>
        <header class="page-header">
            {art.map(|art| view! { <Illustration art class="page-header__art"/> })}
            <div class="min-w-0 flex-1">
                <h1 class="page-header__title">{title}</h1>
                {description.map(|text| view! { <p class="page-header__text">{text}</p> })}
            </div>
            {actions.map(|content| view! { <div class="page-header__actions">{content()}</div> })}
        </header>
    }
}

/// One real number, and where to go to see what it counts.
#[component]
pub fn StatTile(
    #[prop(into)] label: String,
    #[prop(into)] value: String,
    #[prop(optional, into)] note: Option<String>,
    #[prop(optional, into)] href: Option<String>,
    /// `cedi`, `fail`, `work`, or empty for the ordinary ink.
    #[prop(optional)]
    tone: &'static str,
) -> impl IntoView {
    let value_class = if tone.is_empty() {
        "stat__value".to_owned()
    } else {
        format!("stat__value text-{tone}")
    };
    let body = view! {
        <span class="stat__label">{label}</span>
        <span class=value_class>{value}</span>
        {note.map(|note| view! { <span class="stat__note">{note}</span> })}
    };
    match href {
        Some(href) => view! { <a href=href class="stat stat--link">{body}</a> }.into_any(),
        None => view! { <div class="stat">{body}</div> }.into_any(),
    }
}

/// Nothing here yet, and the one thing to do about it.
#[component]
pub fn EmptyState(
    #[prop(into)] title: String,
    #[prop(into)] text: String,
    #[prop(optional)] art: Option<Art>,
    #[prop(optional, into)] action_href: Option<String>,
    #[prop(optional, into)] action_label: Option<String>,
    /// A smaller version, for an empty list inside a page rather than an empty page.
    #[prop(optional)]
    compact: bool,
) -> impl IntoView {
    let class = if compact {
        "empty empty--compact"
    } else {
        "empty"
    };
    view! {
        <div class=class>
            <div class="empty__art">
                <Illustration art=art.unwrap_or(Art::Empty) class="h-full w-full"/>
            </div>
            // Compact ones sit inside a section, which has a heading of its own.
            {if compact {
                view! { <h3 class="empty__title">{title}</h3> }.into_any()
            } else {
                view! { <h2 class="empty__title">{title}</h2> }.into_any()
            }}
            <p class="empty__text">{text}</p>
            {action_href.zip(action_label).map(|(href, label)| view! {
                <a href=href class="btn btn--solid mt-5">{label}</a>
            })}
        </div>
    }
}

/// A key to press, drawn as a key.
#[component]
pub fn Kbd(#[prop(into)] key: String) -> impl IntoView {
    view! { <kbd class="kbd">{key}</kbd> }
}

/// A search box that filters what is already on the page. Pressing `/` anywhere
/// focuses it, as in most tools people already use.
#[component]
pub fn SearchField(
    #[prop(into)] placeholder: String,
    query: RwSignal<String>,
    #[prop(into)] label: String,
) -> impl IntoView {
    let input = NodeRef::<leptos::html::Input>::new();
    #[cfg(feature = "hydrate")]
    {
        use wasm_bindgen::{JsCast as _, closure::Closure};
        Effect::new(move |_| {
            let Some(window) = web_sys::window() else {
                return;
            };
            let on_key = Closure::<dyn FnMut(web_sys::KeyboardEvent)>::new(
                move |event: web_sys::KeyboardEvent| {
                    let typing = event
                        .target()
                        .and_then(|target| target.dyn_into::<web_sys::HtmlElement>().ok())
                        .is_some_and(|element| {
                            matches!(element.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT")
                                || element.is_content_editable()
                        });
                    if event.key() == "/" && !typing {
                        if let Some(field) = input.get_untracked() {
                            event.prevent_default();
                            let _ = field.focus();
                        }
                    }
                },
            );
            let _ =
                window.add_event_listener_with_callback("keydown", on_key.as_ref().unchecked_ref());
            on_key.forget();
        });
    }

    view! {
        <label class="search">
            <svg viewBox="0 0 16 16" aria-hidden="true" class="search__icon" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round">
                <circle cx="7" cy="7" r="4.5"/>
                <path d="m10.5 10.5 3 3"/>
            </svg>
            <span class="sr-only">{label}</span>
            <input
                node_ref=input
                type="search"
                class="search__input"
                placeholder=placeholder
                autocomplete="off"
                prop:value=move || query.get()
                on:input=move |event| query.set(event_target_value(&event))
            />
            <Kbd key="/"/>
        </label>
    }
}

/// A grey block standing in for content that is on its way.
#[component]
pub fn Skeleton(#[prop(into)] class: String) -> impl IntoView {
    view! { <span aria-hidden="true" class=format!("skeleton {class}")></span> }
}

/// A page that could not be loaded. Not an empty one, which would say that there is
/// nothing there.
#[component]
pub fn LoadProblem(#[prop(into)] retry: Callback<()>) -> impl IntoView {
    view! {
        <div class="alert alert--fail" role="alert">
            <p class="font-semibold">"This page could not be loaded."</p>
            <p class="mt-1">"This says nothing about your apps. Check your connection, then try again."</p>
            <button type="button" class="btn btn--ghost mt-4 h-11 px-4" on:click=move |_| retry.run(())>
                "Try again"
            </button>
        </div>
    }
}
