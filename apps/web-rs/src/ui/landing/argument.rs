use leptos::{html, prelude::*};

const WORDS: [&str; 18] = [
    "We",
    "charge",
    "for",
    "the",
    "minutes",
    "your",
    "application",
    "actually",
    "runs,",
    "not",
    "for",
    "a",
    "server",
    "that",
    "sits",
    "there",
    "being",
    "yours.",
];

#[component]
pub(super) fn Argument() -> impl IntoView {
    let lit = RwSignal::new(0usize);
    let host = NodeRef::<html::P>::new();

    #[cfg(feature = "hydrate")]
    {
        use leptos::leptos_dom::helpers::{request_animation_frame, window, window_event_listener};
        use std::{cell::Cell, rc::Rc};

        let reduced = window()
            .match_media("(prefers-reduced-motion: reduce)")
            .ok()
            .flatten()
            .is_some_and(|query| query.matches());

        if reduced {
            // Run after hydration has attached the class bindings to the SSR nodes.
            request_animation_frame(move || lit.set(WORDS.len()));
        } else {
            let measure = Rc::new(move || {
                let Some(element) = host.get_untracked() else {
                    return;
                };
                let viewport = window()
                    .inner_height()
                    .ok()
                    .and_then(|height| height.as_f64())
                    .unwrap_or(0.0);
                let span = viewport * 0.62;
                let travelled = viewport * 0.86 - element.get_bounding_client_rect().top();
                let progress = if span > 0.0 {
                    (travelled / span).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                lit.set((progress * WORDS.len() as f64).round() as usize);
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
            on_cleanup(move || {
                on_scroll.remove();
                on_resize.remove();
            });
        }
    }

    view! {
        <section class="rx-light rx-band">
            <div class="rx-shell">
                <p class="rx-argument" data-scroll-argument node_ref=host>
                    {WORDS.into_iter().enumerate().map(|(index, word)| view! {
                        <span class:is-lit=move || index < lit.get()>{word}" "</span>
                    }).collect_view()}
                </p>
            </div>
        </section>
    }
}
