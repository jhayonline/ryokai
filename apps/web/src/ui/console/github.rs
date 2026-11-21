use leptos::prelude::*;
use leptos_router::{components::Redirect, hooks::use_query_map};

use super::actions::{SetupOutcome, complete_github_setup};
use crate::ui::auth::AuthShell;

/// Where GitHub sends a person back after installing the app.
///
/// The connection is completed once, during the server render, and the page then
/// moves on to the workspace's New project page. A refusal is shown in plain words.
#[component]
pub fn GithubSetupPage() -> impl IntoView {
    let query = use_query_map();
    let outcome = Resource::new_blocking(
        move || {
            let query = query.read();
            (
                query.get("installation_id"),
                query.get("code"),
                query.get("state"),
                query.get("setup_action"),
            )
        },
        |(installation_id, code, state, setup_action)| {
            complete_github_setup(installation_id, code, state, setup_action)
        },
    );

    view! {
        <AuthShell title="Connecting GitHub">
            <Suspense>
                {move || Suspend::new(async move {
                    match outcome.await {
                        Ok(SetupOutcome::Connected(path)) => view! { <Redirect path=path/> }.into_any(),
                        Ok(SetupOutcome::Problem(message)) => view! {
                            <p class="rx-alert" role="alert">{message}</p>
                            <p class="rx-auth__aside"><a href="/dashboard">"Back to your workspace"</a></p>
                        }.into_any(),
                        Err(_) => view! {
                            <p class="rx-alert" role="alert">
                                "Something went wrong on our side. Start again from the New project page."
                            </p>
                        }.into_any(),
                    }
                })}
            </Suspense>
        </AuthShell>
    }
}
