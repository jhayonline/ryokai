//! Session cookies.
//!
//! Both tokens are `HttpOnly`. An access token in script-readable storage is the most
//! common way a dashboard XSS becomes an account takeover, and the server renders
//! pages from cookies anyway.

use axum_extra::extract::cookie::{Cookie, CookieJar, SameSite};
use cookie::time::Duration;
use loco_rs::{app::AppContext, environment::Environment};

use super::tokens::{ACCESS_TOKEN_TTL_SECONDS, REFRESH_TOKEN_TTL_SECONDS};

pub const ACCESS: &str = "ryokai_access";
pub const REFRESH: &str = "ryokai_refresh";

/// The refresh cookie is only ever sent to the endpoints that rotate or revoke it,
/// never with ordinary requests.
pub const REFRESH_PATH: &str = "/api/auth";

/// `Secure` everywhere except local development and tests, which run on plain HTTP.
#[must_use]
pub fn secure(ctx: &AppContext) -> bool {
    !matches!(
        ctx.environment,
        Environment::Development | Environment::Test
    )
}

/// Adds both session cookies.
pub fn set_session(jar: CookieJar, access: &str, refresh: &str, secure: bool) -> CookieJar {
    jar.add(
        // Lax, not Strict: Strict drops the cookie when someone follows a link to the
        // dashboard from an email or a chat, which is most first visits.
        Cookie::build((ACCESS, access.to_owned()))
            .http_only(true)
            .secure(secure)
            .same_site(SameSite::Lax)
            .path("/")
            .max_age(seconds(ACCESS_TOKEN_TTL_SECONDS)),
    )
    .add(
        // Strict and path-scoped: no cross-site navigation and no ordinary request
        // ever carries it.
        Cookie::build((REFRESH, refresh.to_owned()))
            .http_only(true)
            .secure(secure)
            .same_site(SameSite::Strict)
            .path(REFRESH_PATH)
            .max_age(seconds(REFRESH_TOKEN_TTL_SECONDS)),
    )
}

/// Expires both session cookies.
pub fn clear(jar: CookieJar, secure: bool) -> CookieJar {
    jar.add(
        Cookie::build((ACCESS, ""))
            .http_only(true)
            .secure(secure)
            .same_site(SameSite::Lax)
            .path("/")
            .max_age(Duration::ZERO),
    )
    .add(
        Cookie::build((REFRESH, ""))
            .http_only(true)
            .secure(secure)
            .same_site(SameSite::Strict)
            .path(REFRESH_PATH)
            .max_age(Duration::ZERO),
    )
}

fn seconds(value: u64) -> Duration {
    Duration::seconds(i64::try_from(value).unwrap_or(i64::MAX))
}
