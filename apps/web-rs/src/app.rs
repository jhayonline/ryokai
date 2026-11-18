use leptos::prelude::*;
use leptos_meta::{Meta, Stylesheet, Title, provide_meta_context};

use crate::hero::Hero;

#[component]
pub fn App() -> impl IntoView {
    provide_meta_context();

    view! {
        <Title text="Ryokai — where your code finds its region"/>
        <Meta
            name="description"
            content="Ryokai builds your repository, runs it close to your users in Accra, and stops charging for compute the moment it goes idle. Paid in cedis, from mobile money or your bank."
        />
        <Stylesheet id="ryokai-tailwind" href="/pkg/ryokai-web-ui.css"/>
        <main class="rx-page">
            <Nav/>
            <Hero/>
        </main>
    }
}

#[component]
fn Arrow() -> impl IntoView {
    view! {
        <svg width="16" height="12" viewBox="0 0 16 12" aria-hidden="true">
            <path d="M0 6h13.4M9.4 1.4 14 6l-4.6 4.6" fill="none" stroke="currentColor" stroke-width="1.5"/>
        </svg>
    }
}

#[component]
fn Nav() -> impl IntoView {
    view! {
        <header class="rx-nav" data-room="dark" data-open="false">
            <a class="rx-nav__brand" href="/" aria-label="Ryokai home">"Ryo"<b>"kai"</b></a>
            <nav class="rx-nav__links" aria-label="Sections">
                <a href="#stacks">"Frameworks"</a>
                <a href="#work">"How it goes"</a>
                <a href="#rates">"Rates"</a>
                <a href="#why">"Why Ryokai"</a>
            </nav>
            <div class="rx-nav__actions">
                <a class="rx-nav__plain" href="/sign-in">"Sign in"</a>
                <a class="rx-nav__cta" href="/sign-up">"Start deploying" <Arrow/></a>
            </div>
            <span class="rx-nav__menu" aria-hidden="true">"Menu"</span>
            <span class="rx-nav__rule" aria-hidden="true"></span>
        </header>
    }
}
