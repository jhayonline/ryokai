use leptos::prelude::*;

#[component]
pub(super) fn Stroke() -> impl IntoView {
    view! {
        <svg viewBox="0 0 424 34" preserveAspectRatio="none" aria-hidden="true">
            <path
                d="M4 26C96 8 302 2 420 13"
                fill="none"
                stroke="currentColor"
                stroke-width="6"
                stroke-linecap="round"
            />
        </svg>
    }
}

#[component]
pub(super) fn Arrow() -> impl IntoView {
    view! {
        <svg width="16" height="12" viewBox="0 0 16 12" aria-hidden="true">
            <path
                d="M0 6h13.4M9.4 1.4 14 6l-4.6 4.6"
                fill="none"
                stroke="currentColor"
                stroke-width="1.5"
            />
        </svg>
    }
}
