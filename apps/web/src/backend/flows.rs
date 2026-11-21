//! Authentication flows shared by the JSON API and the page forms.
//!
//! Each flow applies its rate limit, calls the services, sends any mail, and returns
//! either a result or a [`Refusal`]. Turning that into a response, and setting or
//! clearing cookies, is left to the caller: the API answers with JSON, the pages with
//! inline errors and redirects. Keeping the rules here means the two can never
//! disagree about them.

use sea_orm::prelude::Uuid;

use crate::backend::{
    auth::extract::{CurrentUser, signer},
    db::{Scope, scope},
    integrations::rate_limit::{Decision, Policy, RateLimiter},
    mailers::{
        auth::{self as auth_mail, AuthMail, AuthMailKind},
        team::{self as team_mail, TeamMail, TeamMailKind},
    },
    models::enums::{MemberRole, SessionRevocationReason},
    services::{
        Refused, RequestContext,
        accounts::{self, FieldError, SignUp, SignUpInput, normalise_email},
        audit::{self, AuditAction, UserEvent},
        memberships,
        sessions::{self, IssuedTokens, Rotation},
        verification::{self, EmailVerification, PasswordReset},
    },
};
use loco_rs::app::AppContext;

/// Why a flow did not complete. Expected outcomes, not failures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    RateLimited(Decision),
    Invalid(Vec<FieldError>),
    EmailTaken,
    InvalidCredentials,
    InvalidToken,
    SessionEnded,
}

pub type Outcome<T> = loco_rs::Result<Result<T, Refusal>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UserView {
    pub id: Uuid,
    pub name: String,
    pub email: String,
    pub email_verified: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewWorkspace {
    pub id: Uuid,
    pub slug: String,
}

/// A session that has just begun. The caller sets its cookies.
#[derive(Debug)]
pub struct Started {
    pub tokens: IssuedTokens,
    pub user: UserView,
    /// Present after sign-up, which creates the first workspace.
    pub workspace: Option<NewWorkspace>,
}

pub struct SignUpForm {
    pub name: String,
    pub email: String,
    pub workspace_name: String,
    pub password: String,
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn sign_up(
    ctx: &AppContext,
    form: SignUpForm,
    request: RequestContext,
) -> Outcome<Started> {
    if let Err(refusal) = limit(
        ctx,
        Policy::SignUp,
        request.ip_address.as_deref().unwrap_or_default(),
    )
    .await
    {
        return Ok(Err(refusal));
    }

    let email = normalise_email(&form.email);
    let name = form.name.trim().to_owned();
    let created = match accounts::sign_up(
        &ctx.db,
        SignUpInput {
            email: form.email,
            name: form.name,
            password: form.password,
            workspace_name: form.workspace_name,
            request: request.clone(),
        },
    )
    .await?
    {
        SignUp::Created(created) => created,
        SignUp::EmailTaken => return Ok(Err(Refusal::EmailTaken)),
        SignUp::Invalid(fields) => return Ok(Err(Refusal::Invalid(fields))),
    };

    let tokens = sessions::create(&ctx.db, &signer(ctx)?, created.user_id, &request).await?;
    send_mail(
        ctx,
        AuthMail {
            kind: AuthMailKind::Verification,
            to: email.clone(),
            name: name.clone(),
            token: created.verification_token,
        },
    )
    .await;

    Ok(Ok(Started {
        tokens,
        user: UserView {
            id: created.user_id,
            name,
            email,
            email_verified: false,
        },
        workspace: Some(NewWorkspace {
            id: created.workspace_id,
            slug: created.workspace_slug,
        }),
    }))
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn sign_in(
    ctx: &AppContext,
    email: &str,
    password: &str,
    request: RequestContext,
) -> Outcome<Started> {
    let email = normalise_email(email);
    if let Err(refusal) = limit(ctx, Policy::SignIn, &email).await {
        return Ok(Err(refusal));
    }
    let Some(signed_in) = accounts::verify_credentials(&ctx.db, &email, password).await? else {
        return Ok(Err(Refusal::InvalidCredentials));
    };
    RateLimiter::from_context(ctx)
        .reset(Policy::SignIn, &email)
        .await;
    let tokens = sessions::create(&ctx.db, &signer(ctx)?, signed_in.user_id, &request).await?;
    Ok(Ok(Started {
        tokens,
        user: UserView {
            id: signed_in.user_id,
            name: signed_in.name,
            email,
            email_verified: signed_in.email_verified,
        },
        workspace: None,
    }))
}

/// Rotates a refresh token. A reused token ends the session and is audited.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn refresh(
    ctx: &AppContext,
    presented: Option<&str>,
    request: RequestContext,
) -> Outcome<IssuedTokens> {
    if let Err(refusal) = limit(
        ctx,
        Policy::Refresh,
        request.ip_address.as_deref().unwrap_or_default(),
    )
    .await
    {
        return Ok(Err(refusal));
    }
    let Some(presented) = presented else {
        return Ok(Err(Refusal::SessionEnded));
    };
    match sessions::rotate(&ctx.db, &signer(ctx)?, presented).await? {
        Rotation::Rotated(tokens) => Ok(Ok(tokens)),
        Rotation::Rejected => Ok(Err(Refusal::SessionEnded)),
        Rotation::ReuseDetected { user_id, .. } => {
            // Two parties hold the same refresh token. The session is already
            // revoked; make the event visible in every workspace the user belongs to.
            let tx = scope::begin(&ctx.db, Scope::none()).await?;
            audit::record_across_user_workspaces(
                &tx,
                user_id,
                UserEvent {
                    action: AuditAction::SessionRevoked,
                    request: Some(request),
                },
            )
            .await?;
            tx.commit().await?;
            Ok(Err(Refusal::SessionEnded))
        }
    }
}

/// Ends the request's session, found from the access token or, when that has
/// expired, from the refresh token.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn sign_out(
    ctx: &AppContext,
    user: Option<&CurrentUser>,
    refresh_token: Option<&str>,
) -> loco_rs::Result<()> {
    if let Some(user) = user {
        sessions::revoke(&ctx.db, user.session_id, SessionRevocationReason::SignedOut).await?;
    } else if let Some(refresh_token) = refresh_token {
        sessions::revoke_by_refresh_token(
            &ctx.db,
            refresh_token,
            SessionRevocationReason::SignedOut,
        )
        .await?;
    }
    Ok(())
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn sign_out_everywhere(ctx: &AppContext, user: &CurrentUser) -> loco_rs::Result<()> {
    sessions::revoke_all(
        &ctx.db,
        user.user_id,
        SessionRevocationReason::SignedOut,
        None,
    )
    .await?;
    Ok(())
}

/// Returns `"verified"` or `"already_verified"`.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn verify_email(ctx: &AppContext, token: &str) -> Outcome<&'static str> {
    Ok(match verification::verify_email(&ctx.db, token).await? {
        EmailVerification::Verified { .. } => Ok("verified"),
        EmailVerification::AlreadyVerified { .. } => Ok("already_verified"),
        EmailVerification::Invalid => Err(Refusal::InvalidToken),
    })
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn resend_verification(ctx: &AppContext, user: &CurrentUser) -> Outcome<()> {
    if let Err(refusal) = limit(ctx, Policy::EmailVerification, &user.user_id.to_string()).await {
        return Ok(Err(refusal));
    }
    if let Some(token) = verification::issue_email_verification(&ctx.db, user.user_id).await? {
        send_mail(
            ctx,
            AuthMail {
                kind: AuthMailKind::Verification,
                to: user.email.clone(),
                name: user.name.clone(),
                token,
            },
        )
        .await;
    }
    Ok(Ok(()))
}

/// Succeeds identically for known and unknown addresses: the form must not reveal
/// who has an account.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn forgot_password(ctx: &AppContext, email: &str) -> Outcome<()> {
    let email = normalise_email(email);
    if let Err(refusal) = limit(ctx, Policy::PasswordReset, &email).await {
        return Ok(Err(refusal));
    }
    if let Some(reset) = verification::request_password_reset(&ctx.db, &email).await? {
        send_mail(
            ctx,
            AuthMail {
                kind: AuthMailKind::PasswordReset,
                to: email,
                name: reset.name.clone(),
                token: reset.token,
            },
        )
        .await;
    }
    Ok(Ok(()))
}

/// On success every session has been revoked; the caller clears the cookies.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn reset_password(
    ctx: &AppContext,
    token: &str,
    password: String,
    request: RequestContext,
) -> Outcome<()> {
    Ok(
        match verification::reset_password(&ctx.db, token, password, request).await? {
            PasswordReset::Reset { .. } => Ok(()),
            PasswordReset::WeakPassword(message) => Err(Refusal::Invalid(vec![FieldError {
                field: "password",
                message,
            }])),
            PasswordReset::Invalid => Err(Refusal::InvalidToken),
        },
    )
}

async fn limit(ctx: &AppContext, policy: Policy, identity: &str) -> Result<(), Refusal> {
    let decision = RateLimiter::from_context(ctx)
        .consume(policy, identity)
        .await;
    if decision.allowed {
        Ok(())
    } else {
        Err(Refusal::RateLimited(decision))
    }
}

/// Mail is sent after the change it reports has committed. A failure to queue it is
/// logged rather than failing the request: the change stands, and the person can ask
/// for the message again.
async fn send_mail(ctx: &AppContext, mail: AuthMail) {
    let kind = mail.kind;
    if let Err(error) = auth_mail::send(ctx, mail).await {
        tracing::error!(?kind, %error, "could not send auth mail");
    }
}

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
