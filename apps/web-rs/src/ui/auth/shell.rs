use leptos::prelude::*;

/// The shared two-room frame used by every account page.
#[component]
pub fn AuthShell(
    title: &'static str,
    #[prop(optional)] intro: Option<&'static str>,
    children: Children,
) -> impl IntoView {
    let intro = intro.map(|copy| view! { <p class="rx-auth__intro">{copy}</p> });

    view! {
        <div class="rx-auth">
            <div class="rx-auth__pane rx-screen">
                <a class="rx-auth__brand" href="/" aria-label="Ryokai home">
                    "Ryo"<b>"kai"</b>
                </a>

                <p class="rx-auth__claim">
                    "Your code finds its "<em>"region."</em>
                </p>

                <div class="rx-auth__foot">
                    <span>"Accra, Ghana"</span>
                    <a href="/">"Back to ryokai"</a>
                </div>
            </div>

            <div class="rx-auth__work">
                <main class="rx-auth__card">
                    <h1 class="rx-auth__title">{title}</h1>
                    {intro}
                    {children()}
                </main>
            </div>
        </div>
    }
}
