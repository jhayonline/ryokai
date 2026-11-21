//! Workspace and team flows: the steps around the services that the JSON API and
//! the console pages share, such as rate limits and mail.

use loco_rs::app::AppContext;
use sea_orm::prelude::Uuid;

use super::auth::{Refusal, limit};
use crate::backend::{
    auth::extract::CurrentUser,
    integrations::rate_limit::{Decision, Policy},
    mailers::team::{self as team_mail, TeamMail, TeamMailKind},
    models::enums::MemberRole,
    services::{Refused, RequestContext, memberships},
};

/// Why a workspace flow did not complete.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WorkspaceRefusal {
    RateLimited(Decision),
    Refused(Refused),
}

/// A just-sent invitation, without its token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InvitationSent {
    pub member_id: Uuid,
    pub email: String,
    pub role: MemberRole,
    /// The invitee must still set a password before they can get in.
    pub pending: bool,
}

/// Invites someone and mails them: a set-a-password link for someone who cannot
/// sign in yet, a short notice for an existing account.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn invite_member(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    email: &str,
    role: MemberRole,
    request: RequestContext,
) -> loco_rs::Result<Result<InvitationSent, WorkspaceRefusal>> {
    if let Err(Refusal::RateLimited(decision)) =
        limit(ctx, Policy::Invitation, &actor.user_id.to_string()).await
    {
        return Ok(Err(WorkspaceRefusal::RateLimited(decision)));
    }
    let invited = match memberships::invite(
        &ctx.db,
        workspace_id,
        actor.user_id,
        email,
        role,
        Some(request),
    )
    .await?
    {
        Ok(invited) => invited,
        Err(refused) => return Ok(Err(WorkspaceRefusal::Refused(refused))),
    };

    let sent = InvitationSent {
        member_id: invited.member_id,
        email: invited.email.clone(),
        role: invited.role,
        pending: invited.needs_setup,
    };
    let kind = match invited.setup_token {
        Some(token) => TeamMailKind::Invitation { token },
        None => TeamMailKind::Added,
    };
    let mail = TeamMail {
        kind,
        to: invited.email,
        name: invited.name,
        inviter: actor.name.clone(),
        workspace_name: invited.workspace_name,
        workspace_slug: invited.workspace_slug,
        role: invited.role.as_str(),
    };
    if let Err(error) = team_mail::send(ctx, mail).await {
        tracing::error!(%error, "could not send team mail");
    }
    Ok(Ok(sent))
}
