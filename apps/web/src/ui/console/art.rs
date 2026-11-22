//! The console's illustrations: line work in coffee, drawn for Ryokai.
//!
//! Inline SVG so they inherit the room's colours and cost nothing to load. Each one is
//! decorative and hidden from assistive technology; the words next to it carry the
//! meaning.

use leptos::prelude::*;

/// Which drawing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Art {
    /// Sites stacked as isometric plates, the top one lit.
    Projects,
    /// A commit becoming a running box.
    Deploy,
    /// The dotted globe, Accra lit, as on the landing page. Opens the overview.
    Globe,
    /// An open crate, for things that have nothing in them yet.
    Empty,
    /// Three people around a lit one: the team.
    Team,
    /// Three sliders, one set in coffee: settings.
    Settings,
}

#[component]
pub fn Illustration(art: Art, #[prop(optional, into)] class: String) -> impl IntoView {
    let class = format!("console-art {class}");
    match art {
        Art::Projects => view! {
            <svg viewBox="0 0 160 112" aria-hidden="true" class=class fill="none" stroke-linejoin="round" stroke-linecap="round">
                // Three plates, back to front; the front one carries a page.
                <path d="M80 70 136 46 80 22 24 46z" class="art-line-faint"/>
                <path d="M24 46v8l56 24 56-24v-8" class="art-line-faint"/>
                <path d="M80 58 136 34 80 10 24 34z" class="art-line"/>
                <path d="M24 34v8l56 24 56-24v-8" class="art-line"/>
                <path d="M80 50 136 26 80 2 24 26z" class="art-fill art-line-lit"/>
                <path d="M62 30 92 17M68 34l20-9M74 38l10-4" class="art-line-lit"/>
                <circle cx="104" cy="30" r="2.2" class="art-dot"/>
            </svg>
        }.into_any(),
        Art::Deploy => view! {
            <svg viewBox="0 0 160 112" aria-hidden="true" class=class fill="none" stroke-linejoin="round" stroke-linecap="round">
                // A commit on a branch line, an arrow of dots, a box that is running.
                <path d="M14 56h34" class="art-line-faint"/>
                <circle cx="30" cy="56" r="7" class="art-line"/>
                <circle cx="30" cy="56" r="2.4" class="art-dot"/>
                <path d="M52 56h2M60 56h2M68 56h2M76 56h2" class="art-line-lit"/>
                <path d="M118 28 146 42v30l-28 14-28-14V42z" class="art-fill art-line-lit"/>
                <path d="M90 42l28 14 28-14M118 56v30" class="art-line-lit"/>
                <circle cx="132" cy="44" r="2.4" class="art-live"/>
            </svg>
        }.into_any(),
        Art::Globe => view! {
            <svg viewBox="0 0 160 160" aria-hidden="true" class=class fill="none">
                <circle cx="80" cy="80" r="62" class="art-line-faint"/>
                <ellipse cx="80" cy="80" rx="26" ry="62" class="art-line-faint"/>
                <path d="M18 80h124M26 50h108M26 110h108" class="art-line-faint"/>
                // A coarse dot field for the land, Africa's west coast towards the middle.
                <g class="art-dots">
                    <circle cx="70" cy="62" r="1.6"/><circle cx="76" cy="62" r="1.6"/><circle cx="82" cy="62" r="1.6"/>
                    <circle cx="64" cy="68" r="1.6"/><circle cx="70" cy="68" r="1.6"/><circle cx="76" cy="68" r="1.6"/><circle cx="82" cy="68" r="1.6"/><circle cx="88" cy="68" r="1.6"/>
                    <circle cx="64" cy="74" r="1.6"/><circle cx="70" cy="74" r="1.6"/><circle cx="76" cy="74" r="1.6"/><circle cx="82" cy="74" r="1.6"/><circle cx="88" cy="74" r="1.6"/><circle cx="94" cy="74" r="1.6"/>
                    <circle cx="76" cy="80" r="1.6"/><circle cx="82" cy="80" r="1.6"/><circle cx="88" cy="80" r="1.6"/><circle cx="94" cy="80" r="1.6"/>
                    <circle cx="82" cy="86" r="1.6"/><circle cx="88" cy="86" r="1.6"/><circle cx="94" cy="86" r="1.6"/>
                    <circle cx="86" cy="92" r="1.6"/><circle cx="92" cy="92" r="1.6"/>
                    <circle cx="88" cy="98" r="1.6"/>
                    <circle cx="104" cy="54" r="1.6"/><circle cx="110" cy="54" r="1.6"/><circle cx="110" cy="60" r="1.6"/>
                    <circle cx="44" cy="58" r="1.6"/><circle cx="50" cy="58" r="1.6"/><circle cx="50" cy="64" r="1.6"/>
                </g>
                // Accra, lit, with a ring around it.
                <circle cx="76" cy="80" r="3" class="art-live"/>
                <circle cx="76" cy="80" r="8" class="art-ring"/>
            </svg>
        }.into_any(),
        Art::Empty => view! {
            <svg viewBox="0 0 96 80" aria-hidden="true" class=class fill="none" stroke-linejoin="round" stroke-linecap="round">
                <path d="M16 34 48 20l32 14-32 14z" class="art-line-faint"/>
                <path d="M16 34v24l32 14 32-14V34" class="art-line"/>
                <path d="M48 48v24" class="art-line"/>
                <path d="M16 34 6 22l32-14 10 12M80 34l10-12-32-14-10 12" class="art-line-lit"/>
            </svg>
        }.into_any(),
        Art::Team => view! {
            <svg viewBox="0 0 160 112" aria-hidden="true" class=class fill="none" stroke-linecap="round">
                <circle cx="48" cy="44" r="11" class="art-line"/>
                <path d="M28 84c2-13 10-20 20-20s18 7 20 20" class="art-line"/>
                <circle cx="112" cy="44" r="11" class="art-line"/>
                <path d="M92 84c2-13 10-20 20-20s18 7 20 20" class="art-line"/>
                <circle cx="80" cy="36" r="13" class="art-fill art-line-lit"/>
                <path d="M56 86c2-16 12-24 24-24s22 8 24 24" class="art-fill art-line-lit"/>
                <circle cx="80" cy="36" r="2.4" class="art-live"/>
            </svg>
        }.into_any(),
        Art::Settings => view! {
            <svg viewBox="0 0 160 112" aria-hidden="true" class=class fill="none" stroke-linecap="round">
                <path d="M30 32h100M30 56h100M30 80h100" class="art-line-faint"/>
                <path d="M30 32h44" class="art-line"/>
                <circle cx="78" cy="32" r="7" class="art-line"/>
                <path d="M30 56h76" class="art-line-lit"/>
                <circle cx="110" cy="56" r="8" class="art-fill art-line-lit"/>
                <circle cx="110" cy="56" r="2.4" class="art-live"/>
                <path d="M30 80h20" class="art-line"/>
                <circle cx="54" cy="80" r="7" class="art-line"/>
            </svg>
        }.into_any(),
    }
}
