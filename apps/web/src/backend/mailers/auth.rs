//! Verification and password-reset mail.
//!
//! Mail is rendered from the templates beside this file and queued on Loco's
//! `mailer` queue, so a slow mail provider never holds up the request that asked for
//! the message.
//!
//! The templates end in `.t`, which Tera does not auto-escape, so every
//! user-supplied value in an HTML template is passed through `escape` explicitly.

use include_dir::{Dir, include_dir};
use loco_rs::{
    app::AppContext,
    environment::Environment,
    mailer::{Args, Mailer, MailerOpts},
};
use serde_json::json;

static VERIFICATION: Dir<'_> =
    include_dir!("$CARGO_MANIFEST_DIR/src/backend/mailers/auth/verification");
static RESET: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/src/backend/mailers/auth/reset");

pub(super) const FROM: &str = "Ryokai <no-reply@ryokai.app>";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthMailKind {
    Verification,
    PasswordReset,
}

impl AuthMailKind {
    const fn path(self) -> &'static str {
        match self {
            Self::Verification => "/verify-email",
            Self::PasswordReset => "/reset-password",
        }
    }

    const fn templates(self) -> &'static Dir<'static> {
        match self {
            Self::Verification => &VERIFICATION,
            Self::PasswordReset => &RESET,
        }
    }
}

pub struct AuthMail {
    pub kind: AuthMailKind,
    pub to: String,
    pub name: String,
    /// The plaintext token. It leaves the process only inside the message.
    pub token: String,
}

impl std::fmt::Debug for AuthMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthMail")
            .field("kind", &self.kind)
            .finish_non_exhaustive()
    }
}

struct AuthMailer;

impl Mailer for AuthMailer {
    fn opts() -> MailerOpts {
        MailerOpts {
            from: FROM.to_owned(),
            ..MailerOpts::default()
        }
    }
}

/// The link a recipient follows, on the application's public origin.
#[must_use]
pub fn link(origin: &str, kind: AuthMailKind, token: &str) -> String {
    format!(
        "{}{}?token={token}",
        origin.trim_end_matches('/'),
        kind.path()
    )
}

/// Sends, or queues, one message.
///
/// With `MAIL_TRANSPORT=log` outside production, the link is printed to standard
/// output instead, so local development needs no mail server. Production never
/// takes that path, so a misconfigured server cannot write live reset links into its
/// logs.
///
/// # Errors
///
/// Returns an error if rendering fails or the message cannot be queued.
pub async fn send(ctx: &AppContext, mail: AuthMail) -> loco_rs::Result<()> {
    let link = link(&ctx.config.server.host, mail.kind, &mail.token);

    if prints_to_log(&ctx.environment) {
        println!("[mail] {:?} for {}: {link}", mail.kind, mail.to);
        return Ok(());
    }

    AuthMailer::mail_template(
        ctx,
        mail.kind.templates(),
        Args {
            to: mail.to,
            locals: json!({ "name": mail.name, "link": link }),
            ..Args::default()
        },
    )
    .await
}

pub(super) fn prints_to_log(environment: &Environment) -> bool {
    *environment != Environment::Production
        && std::env::var("MAIL_TRANSPORT").is_ok_and(|transport| transport == "log")
}
