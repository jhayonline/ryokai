//! Server functions behind the account forms.
//!
//! Each one calls the same flow as the JSON API in `backend::flows`, so the rules
//! cannot drift between the two. Bodies compile only into the server; the browser
//! build receives request stubs.
//!
//! The forms work without the WASM bundle: a plain form post follows the redirect a
//! successful action sets. With the bundle loaded, failures render inline.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

/// What a form shows after a submission that did not redirect.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormState {
    /// Problems keyed by the form's input name. An empty name is about the whole form.
    pub problems: Vec<(String, String)>,
    /// A confirmation, such as "check your inbox".
    pub notice: Option<String>,
}

impl FormState {
    #[must_use]
    pub fn problem(&self, field: &str) -> Option<String> {
        self.problems
            .iter()
            .find(|(name, _)| name == field)
            .map(|(_, message)| message.clone())
    }

    #[cfg_attr(not(feature = "ssr"), allow(dead_code))]
    pub(crate) fn form_problem(message: impl Into<String>) -> Self {
        Self {
            problems: vec![(String::new(), message.into())],
            notice: None,
        }
    }

    #[cfg_attr(not(feature = "ssr"), allow(dead_code))]
    pub(crate) fn notice(message: impl Into<String>) -> Self {
        Self {
            problems: Vec::new(),
            notice: Some(message.into()),
        }
    }
}

#[server(prefix = "/_fn", endpoint = "sign-in")]
pub async fn sign_in(
    email: String,
    password: String,
    next: Option<String>,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{auth::redirect::safe_next, flows};

    let (ctx, request) = server::context()?;
    match flows::sign_in(&ctx, &email, &password, request).await? {
        Ok(started) => {
            server::start_session(&ctx, &started.tokens);
            leptos_axum::redirect(&safe_next(next.as_deref()));
            Ok(FormState::default())
        }
        Err(refusal) => Ok(server::refused(refusal)),
    }
}

#[server(prefix = "/_fn", endpoint = "sign-up")]
pub async fn sign_up(
    name: String,
    email: String,
    workspace_name: String,
    password: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::flows::{self, SignUpForm};

    let (ctx, request) = server::context()?;
    let form = SignUpForm {
        name,
        email,
        workspace_name,
        password,
    };
    match flows::sign_up(&ctx, form, request).await? {
        Ok(started) => {
            server::start_session(&ctx, &started.tokens);
            let target = started.workspace.map_or_else(
                || "/dashboard".to_owned(),
                |workspace| format!("/{}", workspace.slug),
            );
            leptos_axum::redirect(&target);
            Ok(FormState::default())
        }
        Err(refusal) => Ok(server::refused(refusal)),
    }
}

#[server(prefix = "/_fn", endpoint = "forgot-password")]
pub async fn forgot_password(email: String) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    let (ctx, _) = server::context()?;
    Ok(match flows::forgot_password(&ctx, &email).await? {
        Ok(()) => FormState::notice(
            "If that address has a Ryokai account, a link to set a new password is on its way. It works for an hour.",
        ),
        Err(refusal) => server::refused(refusal),
    })
}

#[server(prefix = "/_fn", endpoint = "reset-password")]
pub async fn reset_password(
    token: String,
    password: String,
    confirmation: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    if password != confirmation {
        return Ok(FormState {
            problems: vec![(
                "confirmation".to_owned(),
                "The two passwords are different.".to_owned(),
            )],
            notice: None,
        });
    }
    let (ctx, request) = server::context()?;
    match flows::reset_password(&ctx, &token, password, request).await? {
        Ok(()) => {
            server::end_session(&ctx);
            leptos_axum::redirect("/sign-in?reset=1");
            Ok(FormState::default())
        }
        Err(refusal) => Ok(server::refused(refusal)),
    }
}

#[server(prefix = "/_fn", endpoint = "verify-email")]
pub async fn verify_email(token: String) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    let (ctx, _) = server::context()?;
    Ok(match flows::verify_email(&ctx, &token).await? {
        Ok(_) => FormState::notice("Your email address is confirmed."),
        Err(refusal) => server::refused(refusal),
    })
}

#[server(prefix = "/_fn", endpoint = "sign-out")]
pub async fn sign_out() -> Result<(), ServerFnError> {
    use crate::backend::{
        auth::{cookies::REFRESH, extract::CurrentUser},
        flows,
    };

    let (ctx, _) = server::context()?;
    let parts = expect_context::<axum::http::request::Parts>();
    let user = CurrentUser::resolve(&ctx, &parts.headers).await?;
    let refresh = axum_extra::extract::cookie::CookieJar::from_headers(&parts.headers)
        .get(REFRESH)
        .map(|cookie| cookie.value().to_owned());
    flows::sign_out(&ctx, user.as_ref(), refresh.as_deref()).await?;
    server::end_session(&ctx);
    leptos_axum::redirect("/sign-in");
    Ok(())
}

/// The signed-in person, and their standing in the workspace being viewed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Viewer {
    pub name: String,
    pub email: String,
    pub email_verified: bool,
    /// Where their picture is, if they have one.
    pub avatar: Option<String>,
    pub workspace: Option<ViewedWorkspace>,
    /// Every workspace this person has joined, oldest first, for the switcher.
    pub workspaces: Vec<WorkspaceLink>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewedWorkspace {
    pub slug: String,
    pub name: String,
    /// Where its logo is, if it has one.
    pub logo: Option<String>,
    pub role: String,
    /// Dotted capability names (`audit.read`), so the console can hide what this
    /// role cannot do. The server checks again on every request regardless.
    pub capabilities: Vec<String>,
    /// With the viewer, so that the warning costs no request of its own.
    pub balance: crate::ui::console::balance::BalanceState,
}

impl ViewedWorkspace {
    #[must_use]
    pub fn can(&self, capability: &str) -> bool {
        self.capabilities.iter().any(|held| held == capability)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceLink {
    pub slug: String,
    pub name: String,
    pub logo: Option<String>,
}

/// Who is looking, for the console shell. `None` when nobody is signed in.
///
/// `workspace` is `None` both when no slug is given and when the user has no access
/// to it; the page guard has already redirected the second case away.
#[server(prefix = "/_fn", endpoint = "current-viewer")]
pub async fn current_viewer(workspace: Option<String>) -> Result<Option<Viewer>, ServerFnError> {
    use crate::backend::{
        auth::extract::CurrentUser,
        services::{avatars, workspaces},
    };
    use crate::ui::console::avatar::address;

    let (ctx, _) = server::context()?;
    let parts = expect_context::<axum::http::request::Parts>();
    let Some(user) = CurrentUser::resolve(&ctx, &parts.headers).await? else {
        return Ok(None);
    };
    let seen = avatars::seen(&ctx.db, user.user_id).await?;
    let workspace = match workspace {
        Some(slug) => match workspaces::access(&ctx.db, user.user_id, &slug).await? {
            Some(access) => Some(ViewedWorkspace {
                balance: crate::ui::console::actions::server::balance(&ctx, &user, &access).await?,
                capabilities: access
                    .capabilities
                    .iter()
                    .map(|capability| capability.as_str().to_owned())
                    .collect(),
                role: access.workspace.role.as_str().to_owned(),
                logo: seen
                    .logos
                    .get(&access.workspace.id)
                    .map(|version| address::logo(&access.workspace.slug, version)),
                slug: access.workspace.slug,
                name: access.workspace.name,
            }),
            None => None,
        },
        None => None,
    };
    let workspaces = workspaces::list_for(&ctx.db, user.user_id)
        .await?
        .into_iter()
        .map(|joined| WorkspaceLink {
            logo: seen
                .logos
                .get(&joined.id)
                .map(|version| address::logo(&joined.slug, version)),
            slug: joined.slug,
            name: joined.name,
        })
        .collect();
    // Read through a workspace, as everyone else's is.
    let avatar = workspace
        .as_ref()
        .zip(seen.mine)
        .map(|(workspace, version)| address::person(&workspace.slug, &user.user_id, &version));
    Ok(Some(Viewer {
        avatar,
        name: user.name,
        email: user.email,
        email_verified: user.email_verified,
        workspace,
        workspaces,
    }))
}

/// Server-only plumbing shared by the functions above.
#[cfg(feature = "ssr")]
pub(crate) mod server {
    use axum::http::{header, request::Parts};
    use axum_extra::extract::cookie::CookieJar;
    use leptos::prelude::*;
    use leptos_axum::ResponseOptions;
    use loco_rs::app::AppContext;

    use super::FormState;
    use crate::backend::{
        auth::{cookies, extract::request_context},
        flows::Refusal,
        services::{RequestContext, sessions::IssuedTokens},
    };

    pub(crate) fn context() -> Result<(AppContext, RequestContext), ServerFnError> {
        let ctx = use_context::<AppContext>()
            .ok_or_else(|| ServerFnError::new("application context missing"))?;
        let parts = use_context::<Parts>().ok_or_else(|| ServerFnError::new("request missing"))?;
        Ok((ctx, request_context(&parts.headers)))
    }

    pub(super) fn start_session(ctx: &AppContext, tokens: &IssuedTokens) {
        apply(cookies::set_session(
            CookieJar::new(),
            &tokens.access_token,
            &tokens.refresh_token,
            cookies::secure(ctx),
        ));
    }

    pub(crate) fn end_session(ctx: &AppContext) {
        apply(cookies::clear(CookieJar::new(), cookies::secure(ctx)));
    }

    /// Copies the jar's `Set-Cookie` headers onto the server function's response.
    fn apply(jar: CookieJar) {
        use axum::response::IntoResponse;

        let Some(response) = use_context::<ResponseOptions>() else {
            return;
        };
        let rendered = jar.into_response();
        for value in rendered.headers().get_all(header::SET_COOKIE) {
            response.append_header(header::SET_COOKIE, value.clone());
        }
    }

    /// Turns a refusal into what the form shows. Field names from the services use
    /// the API's camelCase; the forms use the server function's argument names.
    pub(super) fn refused(refusal: Refusal) -> FormState {
        match refusal {
            Refusal::Invalid(fields) => FormState {
                problems: fields
                    .into_iter()
                    .map(|problem| {
                        let field = match problem.field {
                            "workspaceName" => "workspace_name",
                            other => other,
                        };
                        (field.to_owned(), problem.message)
                    })
                    .collect(),
                notice: None,
            },
            Refusal::EmailTaken => FormState {
                problems: vec![(
                    "email".to_owned(),
                    "That address already has an account. Sign in instead, or reset its password."
                        .to_owned(),
                )],
                notice: None,
            },
            Refusal::InvalidCredentials => {
                FormState::form_problem("That email and password do not match an account.")
            }
            Refusal::InvalidToken => FormState::form_problem(
                "This link has expired or has already been used. Ask for a new one.",
            ),
            Refusal::SessionEnded => {
                FormState::form_problem("Your session has ended. Sign in again.")
            }
            Refusal::RateLimited(decision) => FormState::form_problem(format!(
                "Too many attempts. Try again in {} minutes.",
                decision.retry_after_seconds.div_ceil(60).max(1)
            )),
        }
    }
}
