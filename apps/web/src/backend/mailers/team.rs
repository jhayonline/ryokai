//! Mail about workspace membership: invitations and "you were added" notices.
//!
//! Same delivery path as the auth mail: rendered from the templates beside this
//! file, queued on the `mailer` queue, and printed instead when `MAIL_TRANSPORT=log`
//! outside production. Templates end in `.t`, which Tera does not auto-escape, so
//! user-supplied values in HTML go through `escape` explicitly.

use include_dir::{Dir, include_dir};
use loco_rs::{
    app::AppContext,
    mailer::{Args, Mailer, MailerOpts},
};
use serde_json::json;

use super::auth::{FROM, prints_to_log};

static INVITATION: Dir<'_> =
    include_dir!("$CARGO_MANIFEST_DIR/src/backend/mailers/team/invitation");
static ADDED: Dir<'_> = include_dir!("$CARGO_MANIFEST_DIR/src/backend/mailers/team/added");

#[derive(Clone, PartialEq, Eq)]
pub enum TeamMailKind {
    /// For someone who cannot sign in yet. Carries their set-a-password token.
    Invitation { token: String },
    /// For an existing account, which was added immediately.
    Added,
}

pub struct TeamMail {
    pub kind: TeamMailKind,
    pub to: String,
    pub name: String,
    pub inviter: String,
    pub workspace_name: String,
    pub workspace_slug: String,
    pub role: &'static str,
}

impl std::fmt::Debug for TeamMail {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let kind = match self.kind {
            TeamMailKind::Invitation { .. } => "Invitation",
            TeamMailKind::Added => "Added",
        };
        f.debug_struct("TeamMail")
            .field("kind", &kind)
            .field("workspace_slug", &self.workspace_slug)
            .finish_non_exhaustive()
    }
}

struct TeamMailer;

impl Mailer for TeamMailer {
    fn opts() -> MailerOpts {
        MailerOpts {
            from: FROM.to_owned(),
            ..MailerOpts::default()
        }
    }
}

/// Where the message sends its reader, on the application's public origin.
#[must_use]
pub fn link(origin: &str, mail: &TeamMail) -> String {
    let origin = origin.trim_end_matches('/');
    match &mail.kind {
        TeamMailKind::Invitation { token } => format!("{origin}/accept-invitation?token={token}"),
        TeamMailKind::Added => format!("{origin}/{}", mail.workspace_slug),
    }
}

/// Sends, or queues, one message.
///
/// # Errors
///
/// Returns an error if rendering fails or the message cannot be queued.
pub async fn send(ctx: &AppContext, mail: TeamMail) -> loco_rs::Result<()> {
    let link = link(&ctx.config.server.host, &mail);

    if prints_to_log(&ctx.environment) {
        println!("[mail] {mail:?} for {}: {link}", mail.to);
        return Ok(());
    }

    let templates = match mail.kind {
        TeamMailKind::Invitation { .. } => &INVITATION,
        TeamMailKind::Added => &ADDED,
    };
    TeamMailer::mail_template(
        ctx,
        templates,
        Args {
            to: mail.to,
            locals: json!({
                "name": mail.name,
                "inviter": mail.inviter,
                "workspace": mail.workspace_name,
                "role": mail.role,
                "link": link,
            }),
            ..Args::default()
        },
    )
    .await
}
