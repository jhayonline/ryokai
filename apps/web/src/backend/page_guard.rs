//! Server-side access control for Leptos pages.
//!
//! Decided before the page renders, so a signed-out visitor never sees a flash of
//! the dashboard and a signed-in one never sees the sign-in form flicker past.

use axum::{
    extract::{Request, State},
    middleware::Next,
    response::{IntoResponse, Redirect, Response},
};
use loco_rs::app::AppContext;

use crate::backend::{
    auth::{
        extract::CurrentUser,
        redirect::{encode, safe_next},
    },
    services::{slug, workspaces},
};

/// Pages anyone may see, signed in or not.
const PUBLIC: [&str; 5] = [
    "/",
    "/forgot-password",
    "/reset-password",
    "/verify-email",
    "/accept-invitation",
];

/// Pages that only make sense signed out.
const SIGNED_OUT_ONLY: [&str; 2] = ["/sign-in", "/sign-up"];

#[derive(Debug, PartialEq, Eq)]
enum Page<'a> {
    Public,
    SignedOutOnly,
    Dashboard,
    /// Any signed-in person, whatever workspaces they have.
    SignedIn,
    Workspace(&'a str),
}

fn classify(path: &str) -> Page<'_> {
    if PUBLIC.contains(&path) {
        return Page::Public;
    }
    if SIGNED_OUT_ONLY.contains(&path) {
        return Page::SignedOutOnly;
    }
    match path {
        "/dashboard" => Page::Dashboard,
        // GitHub's Setup URL. Under /dashboard because a top-level /github would be
        // read as a workspace slug.
        "/dashboard/no-workspace" | "/dashboard/github/setup" => Page::SignedIn,
        _ => {
            let first = path.trim_start_matches('/').split('/').next().unwrap_or("");
            if first.is_empty() || slug::is_reserved(first) {
                Page::Public
            } else {
                Page::Workspace(first)
            }
        }
    }
}

/// Middleware for the Leptos page routes.
pub async fn guard(State(ctx): State<AppContext>, request: Request, next: Next) -> Response {
    let visit = Visit {
        path: request.uri().path().to_owned(),
        target: request.uri().path_and_query().map_or_else(
            || request.uri().path().to_owned(),
            |target| target.as_str().to_owned(),
        ),
        next: query_value(request.uri().query(), "next"),
        headers: request.headers().clone(),
    };
    match decide(&ctx, &visit).await {
        Ok(None) => next.run(request).await,
        Ok(Some(target)) => Redirect::to(&target).into_response(),
        Err(error) => {
            tracing::error!(%error, "page guard failed");
            (
                axum::http::StatusCode::INTERNAL_SERVER_ERROR,
                "Something went wrong.",
            )
                .into_response()
        }
    }
}

/// What the guard needs from a request, owned so it can be held across awaits.
struct Visit {
    path: String,
    /// Path and query, to return to after signing in.
    target: String,
    next: Option<String>,
    headers: axum::http::HeaderMap,
}

/// `None` to render the page, or where to send the browser instead.
async fn decide(ctx: &AppContext, visit: &Visit) -> loco_rs::Result<Option<String>> {
    let page = classify(&visit.path);
    if page == Page::Public {
        return Ok(None);
    }
    let user = CurrentUser::resolve(ctx, &visit.headers).await?;

    let Some(user) = user else {
        if page == Page::SignedOutOnly {
            return Ok(None);
        }
        return Ok(Some(format!(
            "/api/auth/resume?next={}",
            encode(&visit.target)
        )));
    };

    Ok(match page {
        Page::Public | Page::SignedIn => None,
        Page::SignedOutOnly => Some(safe_next(visit.next.as_deref())),
        Page::Dashboard => Some(
            workspaces::list_for(&ctx.db, user.user_id)
                .await?
                .first()
                .map_or_else(
                    || "/dashboard/no-workspace".to_owned(),
                    |workspace| format!("/{}", workspace.slug),
                ),
        ),
        Page::Workspace(slug) => workspaces::access(&ctx.db, user.user_id, slug)
            .await?
            .is_none()
            .then(|| "/dashboard".to_owned()),
    })
}

fn query_value(query: Option<&str>, name: &str) -> Option<String> {
    let query = query?;
    query.split('&').find_map(|pair| {
        let (key, value) = pair.split_once('=')?;
        (key == name).then(|| decode(value))
    })
}

/// Decodes `%XX` escapes and `+`. Invalid escapes are kept literally; the result is
/// validated by [`safe_next`] before it is used.
fn decode(value: &str) -> String {
    fn hex(byte: u8) -> Option<u8> {
        match byte {
            b'0'..=b'9' => Some(byte - b'0'),
            b'a'..=b'f' => Some(byte - b'a' + 10),
            b'A'..=b'F' => Some(byte - b'A' + 10),
            _ => None,
        }
    }
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => out.push(b' '),
            b'%' => match (
                bytes.get(i + 1).copied().and_then(hex),
                bytes.get(i + 2).copied().and_then(hex),
            ) {
                (Some(high), Some(low)) => {
                    out.push(high << 4 | low);
                    i += 2;
                }
                _ => out.push(b'%'),
            },
            byte => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_are_classified() {
        assert_eq!(classify("/"), Page::Public);
        assert_eq!(classify("/sign-in"), Page::SignedOutOnly);
        assert_eq!(classify("/dashboard"), Page::Dashboard);
        assert_eq!(classify("/dashboard/no-workspace"), Page::SignedIn);
        assert_eq!(classify("/dashboard/github/setup"), Page::SignedIn);
        assert_eq!(classify("/ama-studio"), Page::Workspace("ama-studio"));
        assert_eq!(classify("/ama-studio/usage"), Page::Workspace("ama-studio"));
        assert_eq!(classify("/pkg/app.js"), Page::Public);
    }

    #[test]
    fn query_values_are_decoded() {
        assert_eq!(decode("%2Fama-studio%2Fusage"), "/ama-studio/usage");
        assert_eq!(decode("a+b"), "a b");
        assert_eq!(decode("100%"), "100%");
        assert_eq!(decode("%zz"), "%zz");
        assert_eq!(decode("%é"), "%é");
    }
}
