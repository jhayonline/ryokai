use leptos::prelude::*;

mod answers;
mod argument;
mod brief;
mod footer;
mod frameworks;
mod marks;
mod nav;
mod rates;
mod reasons;
mod reel;

use answers::Answers;
use argument::Argument;
use brief::Brief;
use footer::Footer;
use frameworks::Frameworks;
use nav::Nav;
use rates::Rates;
use reasons::Reasons;
use reel::Reel;

#[component]
fn BackToTop() -> impl IntoView {
    let scroll = move |_| {
        #[cfg(feature = "hydrate")]
        {
            use leptos::leptos_dom::helpers::window;

            let reduced = window()
                .match_media("(prefers-reduced-motion: reduce)")
                .ok()
                .flatten()
                .is_some_and(|query| query.matches());
            let options = web_sys::ScrollToOptions::new();
            options.set_top(0.0);
            options.set_behavior(if reduced {
                web_sys::ScrollBehavior::Auto
            } else {
                web_sys::ScrollBehavior::Smooth
            });
            window().scroll_to_with_scroll_to_options(&options);
        }
    };

    view! {
        <button
            type="button"
            class="group fixed right-5 bottom-5 z-[79] grid size-11 cursor-pointer place-items-center overflow-hidden rounded-full border border-white/20 bg-[var(--rx-void-deep)] p-0 text-white shadow-[0_8px_24px_rgba(0,0,0,0.24)] transition-[transform,background-color,border-color,box-shadow] duration-300 ease-[cubic-bezier(.22,1,.36,1)] hover:-translate-y-1 hover:border-[var(--rx-coffee-lift)] hover:bg-[var(--rx-coffee)] hover:shadow-[0_14px_30px_rgba(81,55,38,0.38)] active:translate-y-0 motion-reduce:transition-none"
            aria-label="Back to top"
            title="Back to top"
            data-back-to-top
            on:click=scroll
        >
            <span class="relative block size-[18px]" aria-hidden="true">
                <svg
                    class="absolute inset-0 transition-transform duration-300 ease-[cubic-bezier(.22,1,.36,1)] group-hover:-translate-y-8 motion-reduce:group-hover:translate-y-0"
                    width="18"
                    height="18"
                    viewBox="0 0 18 18"
                    data-back-to-top-arrow
                >
                    <path d="M9 16V2M3.5 7.5 9 2l5.5 5.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="square" stroke-linejoin="miter"/>
                </svg>
                <svg
                    class="absolute inset-0 translate-y-8 transition-transform duration-300 ease-[cubic-bezier(.22,1,.36,1)] group-hover:translate-y-0 motion-reduce:hidden"
                    width="18"
                    height="18"
                    viewBox="0 0 18 18"
                    data-back-to-top-arrow
                >
                    <path d="M9 16V2M3.5 7.5 9 2l5.5 5.5" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="square" stroke-linejoin="miter"/>
                </svg>
            </span>
        </button>
    }
}

#[component]
pub fn LandingPage() -> AnyView {
    view! {
        <div class="rx-page">
            <Nav/>

            <main>
                <crate::hero::Hero/>
                <Frameworks/>
                <Argument/>
                <Reel/>
                <Rates/>
                <Reasons/>
                <Answers/>
                <Brief/>
            </main>

            <Footer/>
            <BackToTop/>
        </div>
    }
    .into_any()
}
