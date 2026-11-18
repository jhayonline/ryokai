use leptos::prelude::*;

use super::field::{Field, Submit};
use super::shell::AuthShell;

#[component]
pub fn SignInPage() -> impl IntoView {
    view! {
        <AuthShell title="Sign in">
            <form class="rx-auth__form" novalidate>
                <Field
                    label="Email"
                    name="email"
                    input_type="email"
                    autocomplete="email"
                    required=true
                />
                <Field
                    label="Password"
                    name="password"
                    input_type="password"
                    autocomplete="current-password"
                    required=true
                />

                <Submit label="Sign in"/>

                <p class="rx-auth__aside">
                    <a href="/forgot-password">"Forgotten your password?"</a>
                </p>
            </form>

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
    view! {
        <AuthShell
            title="Create an account"
            intro="One account, one workspace to start. You can add people to it afterwards."
        >
            <form class="rx-auth__form" novalidate>
                <Field label="Your name" name="name" autocomplete="name" required=true/>
                <Field
                    label="Email"
                    name="email"
                    input_type="email"
                    autocomplete="email"
                    required=true
                />
                <Field
                    label="Workspace name"
                    name="workspaceName"
                    hint="Your company or project. It becomes part of your app URLs."
                    required=true
                />
                <Field
                    label="Password"
                    name="password"
                    input_type="password"
                    autocomplete="new-password"
                    hint="At least 12 characters. A phrase you can remember beats a word with symbols in it."
                    required=true
                />

                <Submit label="Create account"/>
            </form>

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
    view! {
        <AuthShell
            title="Reset your password"
            intro="Give us the address on your account and we will send a link to set a new password."
        >
            <form class="rx-auth__form" novalidate>
                <Field
                    label="Email"
                    name="email"
                    input_type="email"
                    autocomplete="email"
                    required=true
                />
                <Submit label="Send the link"/>
            </form>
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
    view! {
        <AuthShell title="Verifying your email">
            <p class="rx-auth__intro">"One moment."</p>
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
    view! {
        <AuthShell
            title="You are not in a workspace"
            intro="owner@example.com has an account, but no workspace. Someone with an invitation can add you to theirs, or you can start a new one."
        >
            <div class="mt-7">
                <button
                    type="button"
                    class="text-base text-ink-soft underline decoration-rule hover:text-ink disabled:text-ink-faint"
                >
                    "Sign out"
                </button>
            </div>
        </AuthShell>
    }
}

#[component]
fn SetPasswordForm(submit_label: &'static str) -> impl IntoView {
    view! {
        <form class="rx-auth__form" novalidate>
            <Field
                label="New password"
                name="password"
                input_type="password"
                autocomplete="new-password"
                hint="At least 12 characters."
                required=true
            />
            <Field
                label="New password again"
                name="confirmation"
                input_type="password"
                autocomplete="new-password"
                required=true
            />

            <Submit label=submit_label/>
        </form>
    }
}
