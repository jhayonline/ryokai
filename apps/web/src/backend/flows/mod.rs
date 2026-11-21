//! Flows shared by the JSON API and the page forms.
//!
//! Each flow applies its rate limit, calls the services, sends any mail, and returns
//! either a result or a refusal. Turning that into a response, and setting or
//! clearing cookies, is left to the caller: the API answers with JSON, the pages with
//! inline errors and redirects. Keeping the rules here means the two can never
//! disagree about them.

mod auth;
mod workspace;

pub use auth::*;
pub use workspace::*;
