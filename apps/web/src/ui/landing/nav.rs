use leptos::{html, prelude::*};

use super::marks::Arrow;

const LINKS: [(&str, &str); 4] = [
    ("#stacks", "Frameworks"),
    ("#work", "How it goes"),
    ("#rates", "Rates"),
    ("#why", "Why Ryokai"),
];

#[component]
pub(super) fn Nav() -> impl IntoView {
    let open = RwSignal::new(false);
    let bar = NodeRef::<html::Header>::new();

    #[cfg(feature = "hydrate")]
    {
        use leptos::leptos_dom::helpers::{
            document, request_animation_frame, window, window_event_listener,
        };
        use std::{cell::Cell, rc::Rc};
        use wasm_bindgen::JsCast;

        let measure = Rc::new(move || {
            let Some(element) = bar.get_untracked() else {
                return;
            };
            let y = window().scroll_y().unwrap_or(0.0);
            let _ = element.set_attribute("data-lifted", if y > 28.0 { "true" } else { "false" });

            let probe = y + f64::from(element.offset_height()) / 2.0;
            if let Ok(rooms) = document().query_selector_all(".rx-dark, .rx-light, .rx-footer") {
                for index in 0..rooms.length() {
                    let Some(room) = rooms
                        .item(index)
                        .and_then(|node| node.dyn_into::<web_sys::HtmlElement>().ok())
                    else {
                        continue;
                    };
                    let top = f64::from(room.offset_top());
                    let bottom = top + f64::from(room.offset_height());
                    if probe >= top && probe < bottom {
                        let classes = room.get_attribute("class").unwrap_or_default();
                        let _ = element.set_attribute(
                            "data-room",
                            if classes
                                .split_ascii_whitespace()
                                .any(|class| class == "rx-light")
                            {
                                "light"
                            } else {
                                "dark"
                            },
                        );
                        break;
                    }
                }
            }

            let mut current = None;
            for (index, (href, _)) in LINKS.into_iter().enumerate() {
                if document()
                    .query_selector(href)
                    .ok()
                    .flatten()
                    .is_some_and(|mark| mark.get_bounding_client_rect().top() <= 140.0)
                {
                    current = Some(index);
                }
            }
            if let Ok(tabs) = element.query_selector_all(".rx-nav__links a") {
                for index in 0..tabs.length() {
                    let Some(tab) = tabs
                        .item(index)
                        .and_then(|node| node.dyn_into::<web_sys::Element>().ok())
                    else {
                        continue;
                    };
                    if current == Some(index as usize) {
                        let _ = tab.set_attribute("data-on", "");
                        let _ = tab.set_attribute("aria-current", "true");
                    } else {
                        let _ = tab.remove_attribute("data-on");
                        let _ = tab.remove_attribute("aria-current");
                    }
                }
            }
        });

        let queued = Rc::new(Cell::new(false));
        let schedule = {
            let measure = Rc::clone(&measure);
            let queued = Rc::clone(&queued);
            move || {
                if queued.replace(true) {
                    return;
                }
                let measure = Rc::clone(&measure);
                let queued = Rc::clone(&queued);
                request_animation_frame(move || {
                    queued.set(false);
                    measure();
                });
            }
        };
        measure();
        let on_scroll = window_event_listener(leptos::ev::scroll, {
            let schedule = schedule.clone();
            move |_| schedule()
        });
        let on_resize = window_event_listener(leptos::ev::resize, move |_| schedule());
        let on_key = window_event_listener(leptos::ev::keydown, move |event| {
            if event.key() == "Escape" {
                open.set(false);
            }
        });
        Effect::new(move |_| {
            if let Some(body) = document().body() {
                let _ = body
                    .style()
                    .set_property("overflow", if open.get() { "hidden" } else { "" });
            }
        });
        on_cleanup(move || {
            on_scroll.remove();
            on_resize.remove();
            on_key.remove();
            if let Some(body) = document().body() {
                let _ = body.style().remove_property("overflow");
            }
        });
    }

    view! {
        <header
            class="rx-nav"
            node_ref=bar
            data-room="dark"
            data-lifted="false"
            data-open=move || open.get().to_string()
        >
            <a class="rx-nav__brand" href="/" aria-label="Ryokai home">
                "Ryo"<b>"kai"</b>
            </a>
            <nav class="rx-nav__links" aria-label="Sections">
                {LINKS.into_iter().map(|(href, label)| view! { <a href=href>{label}</a> }).collect_view()}
            </nav>
            <div class="rx-nav__actions">
                <a class="rx-nav__plain" href="/sign-in">"Sign in"</a>
                <a class="rx-nav__cta" href="/sign-up">"Start deploying"<Arrow/></a>
            </div>
            <button
                type="button"
                class="rx-nav__menu"
                aria-expanded=move || if open.get() { "true" } else { "false" }
                aria-controls="rx-drawer"
                on:click=move |_| open.update(|value| *value = !*value)
            >
                {move || if open.get() { "Close" } else { "Menu" }}
            </button>
        </header>

        <div class="rx-drawer" id="rx-drawer" data-open=move || open.get().to_string() inert=move || !open.get()>
            <ul class="rx-drawer__links">
                {LINKS.into_iter().enumerate().map(|(index, (href, label))| view! {
                    <li><a href=href on:click=move |_| open.set(false)><span>{format!("{:02}", index + 1)}</span>{label}</a></li>
                }).collect_view()}
                <li><a href="/sign-up" on:click=move |_| open.set(false)><span>"05"</span>"Start deploying"</a></li>
                <li><a href="/sign-in" on:click=move |_| open.set(false)><span>"06"</span>"Sign in"</a></li>
            </ul>
            <div class="rx-drawer__foot rx-label">
                <span>"Accra, Ghana"</span>
                <a href="mailto:hello@ryokai.gh">"hello@ryokai.gh"</a>
            </div>
        </div>
    }
}
