use leptos::prelude::*;
use leptos_router::hooks::use_query_map;

use super::actions::{
    ForgotPassword, FormState, ResetPassword, SignIn, SignOut, SignUp, VerifyEmail, current_viewer,
};
use super::field::{Field, Submit};
use super::shell::AuthShell;
use crate::ui::console::actions::CreateWorkspace;

/// The state a form shows for its last submission.
fn state_of(result: Option<Result<FormState, ServerFnError>>) -> FormState {
    match result {
        None => FormState::default(),
        Some(Ok(state)) => state,
        Some(Err(_)) => FormState {
            problems: vec![(
                String::new(),
                "Something went wrong on our side. Try again in a moment.".to_owned(),
            )],
            notice: None,
        },
    }
}

/// A problem about the whole form rather than one field.
#[component]
fn FormProblem(state: Signal<FormState>) -> impl IntoView {
    move || {
        state
            .get()
            .problem("")
            .map(|message| view! { <p class="rx-alert" role="alert">{message}</p> })
    }
}

fn field_problem(state: Signal<FormState>, field: &'static str) -> Signal<Option<String>> {
    Signal::derive(move || state.get().problem(field))
}

/// A query-string value from the current URL.
fn query(name: &'static str) -> Signal<Option<String>> {
    let query = use_query_map();
    Signal::derive(move || query.read().get(name))
}

#[component]
pub fn SignInPage() -> impl IntoView {
    let action = ServerAction::<SignIn>::new();
    let state = Signal::derive(move || state_of(action.value().get()));
    let next = query("next");
    let reset = query("reset");

    view! {
        <AuthShell title="Sign in">
            {move || {
                reset
                    .get()
                    .map(|_| {
                        view! {
                            <p class="rx-auth__said" role="status">
                                "Your password is changed and every other device is signed out. Sign in with the new one."
                            </p>
                        }
                    })
            }}
            <ActionForm action=action attr:class="rx-auth__form" attr:novalidate=true>
                {move || {
                    next.get()
                        .map(|next| view! { <input type="hidden" name="next" value=next/> })
                }}
                <Field
                    label="Email"
                    name="email"
                    input_type="email"
                    autocomplete="email"
                    problem=field_problem(state, "email")
                    required=true
                />
                <Field
                    label="Password"
                    name="password"
                    input_type="password"
                    autocomplete="current-password"
                    problem=field_problem(state, "password")
                    required=true
                />

                <FormProblem state/>
                <Submit label="Sign in" pending=action.pending()/>

                <p class="rx-auth__aside">
                    <a href="/forgot-password">"Forgotten your password?"</a>
                </p>
            </ActionForm>

            <div class="rx-auth__aside">
                <p>
                    "No account yet? "
                    <a href="/sign-up">"Create one"</a>
                </p>
            </div>
        </AuthShell>
    }
}

#[component]
pub fn SignUpPage() -> impl IntoView {
    let action = ServerAction::<SignUp>::new();
    let state = Signal::derive(move || state_of(action.value().get()));

    view! {
        <AuthShell
            title="Create an account"
            intro="One account, one workspace to start. You can add people to it afterwards."
        >
            <ActionForm action=action attr:class="rx-auth__form" attr:novalidate=true>
                <Field
                    label="Your name"
                    name="name"
                    autocomplete="name"
                    problem=field_problem(state, "name")
                    required=true
                />
                <Field
                    label="Email"
                    name="email"
                    input_type="email"
                    autocomplete="email"
                    problem=field_problem(state, "email")
                    required=true
                />
                <Field
                    label="Workspace name"
                    name="workspace_name"
                    hint="Your company or project. It becomes part of your app URLs."
                    problem=field_problem(state, "workspace_name")
                    required=true
                />
                <Field
                    label="Password"
                    name="password"
                    input_type="password"
                    autocomplete="new-password"
                    hint="At least 12 characters. A phrase you can remember beats a word with symbols in it."
                    problem=field_problem(state, "password")
                    required=true
                />

                <FormProblem state/>
                <Submit label="Create account" pending=action.pending()/>
            </ActionForm>

            <div class="rx-auth__aside">
                <p>
                    "Already have an account? "
                    <a href="/sign-in">"Sign in"</a>
                </p>
            </div>
        </AuthShell>
    }
}

#[component]
pub fn ForgotPasswordPage() -> impl IntoView {
    let action = ServerAction::<ForgotPassword>::new();
    let state = Signal::derive(move || state_of(action.value().get()));

    view! {
        <AuthShell
            title="Reset your password"
            intro="Give us the address on your account and we will send a link to set a new password."
        >
            {move || {
                state
                    .get()
                    .notice
                    .map(|notice| view! { <p class="rx-auth__said" role="status">{notice}</p> })
            }}
            <ActionForm action=action attr:class="rx-auth__form" attr:novalidate=true>
                <Field
                    label="Email"
                    name="email"
                    input_type="email"
                    autocomplete="email"
                    problem=field_problem(state, "email")
                    required=true
                />
                <FormProblem state/>
                <Submit label="Send the link" pending=action.pending()/>
            </ActionForm>
        </AuthShell>
    }
}

#[component]
pub fn ResetPasswordPage() -> impl IntoView {
    view! {
        <AuthShell
            title="Set a new password"
            intro="This also signs out every other device, which is the point if you are here because something looked wrong."
        >
            <SetPasswordForm submit_label="Set password"/>
        </AuthShell>
    }
}

#[component]
pub fn VerifyEmailPage() -> impl IntoView {
    let action = ServerAction::<VerifyEmail>::new();
    let state = Signal::derive(move || state_of(action.value().get()));
    let token = query("token");

    // Confirmed from the browser after the page loads, never by the GET itself: mail
    // scanners fetch links in advance and would otherwise spend the token before the
    // person clicks it.
    Effect::new(move |already: Option<()>| {
        if already.is_none()
            && let Some(token) = token.get_untracked()
        {
            action.dispatch(VerifyEmail { token });
        }
    });

    view! {
        <AuthShell title="Verifying your email">
            {move || {
                let state = state.get();
                if let Some(notice) = state.notice {
                    view! { <p class="rx-auth__said" role="status">{notice}</p> }.into_any()
                } else if let Some(problem) = state.problem("") {
                    view! { <p class="rx-alert" role="alert">{problem}</p> }.into_any()
                } else {
                    view! { <p class="rx-auth__intro">"One moment."</p> }.into_any()
                }
            }}
            <noscript>
                <ActionForm action=action attr:class="rx-auth__form">
                    <input type="hidden" name="token" value=move || token.get().unwrap_or_default()/>
                    <Submit label="Confirm my email"/>
                </ActionForm>
            </noscript>
        </AuthShell>
    }
}

#[component]
pub fn AcceptInvitationPage() -> impl IntoView {
    view! {
        <AuthShell
            title="Accept your invitation"
            intro="Choose a password and the workspace you were invited to will be waiting."
        >
            <SetPasswordForm submit_label="Accept and sign in"/>
        </AuthShell>
    }
}

#[component]
pub fn NoWorkspacePage() -> impl IntoView {
    let action = ServerAction::<SignOut>::new();
    let create = ServerAction::<CreateWorkspace>::new();
    let create_state = Signal::derive(move || state_of(create.value().get()));
    let viewer = Resource::new_blocking(|| (), |()| current_viewer(None));

    view! {
        <AuthShell title="You are not in a workspace">
            <Suspense>
                {move || Suspend::new(async move {
                    let email = viewer
                        .await
                        .ok()
                        .flatten()
                        .map_or_else(|| "This address".to_owned(), |viewer| viewer.email);
                    view! {
                        <p class="rx-auth__intro">
                            {email}
                            " has an account, but no workspace. Someone with an invitation can add you to theirs, or you can start a new one."
                        </p>
                    }
                })}
            </Suspense>
            <ActionForm action=create attr:class="rx-auth__form" attr:novalidate=true>
                <Field
                    label="Workspace name"
                    name="name"
                    hint="Your team or company. You can rename it later."
                    problem=Signal::derive(move || {
                        let state = create_state.get();
                        state.problem("name").or_else(|| state.problem(""))
                    })
                    required=true
                />
                <Submit label="Start a workspace" pending=create.pending()/>
            </ActionForm>
            <ActionForm action=action attr:class="mt-7">
                <button
                    type="submit"
                    class="text-base text-ink-soft underline decoration-rule hover:text-ink disabled:text-ink-faint"
                    disabled=move || action.pending().get()
                >
                    "Sign out"
                </button>
            </ActionForm>
        </AuthShell>
    }
}

#[component]
fn SetPasswordForm(submit_label: &'static str) -> impl IntoView {
    let action = ServerAction::<ResetPassword>::new();
    let state = Signal::derive(move || state_of(action.value().get()));
    let token = query("token");

    view! {
        <ActionForm action=action attr:class="rx-auth__form" attr:novalidate=true>
            <input type="hidden" name="token" value=move || token.get().unwrap_or_default()/>
            <Field
                label="New password"
                name="password"
                input_type="password"
                autocomplete="new-password"
                hint="At least 12 characters."
                problem=field_problem(state, "password")
                required=true
            />
            <Field
                label="New password again"
                name="confirmation"
                input_type="password"
                autocomplete="new-password"
                problem=field_problem(state, "confirmation")
                required=true
            />

            <FormProblem state/>
            <Submit label=submit_label pending=action.pending()/>
        </ActionForm>
    }
}
