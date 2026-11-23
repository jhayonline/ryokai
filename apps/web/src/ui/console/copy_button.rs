use std::time::Duration;

use leptos::prelude::*;

/// A small button that copies `text`, and says so for two seconds.
///
/// It sits beside a plain link or code element, so without the page's script the
/// text is still there to select by hand; the button just does nothing.
#[component]
pub fn CopyButton(
    /// Read when clicked, so it can be something still growing, such as a live log.
    #[prop(into)]
    text: Signal<String>,
    #[prop(into)] label: String,
    /// The word on the button; "Copy" unless given.
    #[prop(optional)]
    caption: Option<&'static str>,
) -> impl IntoView {
    let caption = caption.unwrap_or("Copy");
    let copied = RwSignal::new(false);
    let on_click = move |_| {
        #[cfg(feature = "hydrate")]
        if let Some(window) = web_sys::window() {
            let _ = window
                .navigator()
                .clipboard()
                .write_text(&text.get_untracked());
        }
        #[cfg(not(feature = "hydrate"))]
        let _ = &text;
        copied.set(true);
        set_timeout(move || copied.set(false), Duration::from_secs(2));
    };

    view! {
        <button
            type="button"
            on:click=on_click
            aria-label=label
            title="Copy"
            class="inline-flex h-8 shrink-0 items-center gap-1.5 rounded-md border border-rule px-2.5 text-[0.8125rem] text-ink-soft transition-colors hover:border-ink hover:text-ink"
        >
            <svg viewBox="0 0 16 16" aria-hidden="true" class="size-3.5" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round">
                {move || if copied.get() {
                    view! { <path d="m3.5 8.5 3 3 6-7"/> }.into_any()
                } else {
                    view! {
                        <g>
                            <rect x="5.5" y="5.5" width="8" height="8" rx="1.5"/>
                            <path d="M10.5 5.5V3.75A1.25 1.25 0 0 0 9.25 2.5h-5.5A1.25 1.25 0 0 0 2.5 3.75v5.5A1.25 1.25 0 0 0 3.75 10.5H5.5"/>
                        </g>
                    }.into_any()
                }}
            </svg>
            <span aria-live="polite">{move || if copied.get() { "Copied" } else { caption }}</span>
        </button>
    }
}
