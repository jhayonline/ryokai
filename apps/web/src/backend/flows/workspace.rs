//! Workspace and team flows: the steps around the services that the JSON API and
//! the console pages share, such as rate limits and mail.

use loco_rs::app::AppContext;
use sea_orm::prelude::Uuid;

use super::auth::{Refusal, limit};
use crate::backend::{
    auth::extract::CurrentUser,
    integrations::github::Github,
    integrations::rate_limit::{Decision, Policy},
    mailers::team::{self as team_mail, TeamMail, TeamMailKind},
    models::enums::MemberRole,
    services::{
        Refused, RequestContext, avatars, check_values, deployments, environments,
        github as github_service, memberships, projects, secrets, workspaces,
    },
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

/// Applies the general mutation limit for one user. It fails open: losing Valkey
/// must not stop a team from managing itself.
async fn mutation_allowed(ctx: &AppContext, actor: Uuid) -> Result<(), WorkspaceRefusal> {
    match limit(ctx, Policy::Mutation, &actor.to_string()).await {
        Err(Refusal::RateLimited(decision)) => Err(WorkspaceRefusal::RateLimited(decision)),
        _ => Ok(()),
    }
}

fn refused<T>(outcome: Result<T, Refused>) -> Result<T, WorkspaceRefusal> {
    outcome.map_err(WorkspaceRefusal::Refused)
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn create_workspace(
    ctx: &AppContext,
    actor: &CurrentUser,
    name: &str,
    request: RequestContext,
) -> loco_rs::Result<Result<workspaces::NewWorkspace, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    Ok(refused(
        workspaces::create_for(&ctx.db, actor.user_id, name, Some(request)).await?,
    ))
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn rename_workspace(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    name: &str,
    request: RequestContext,
) -> loco_rs::Result<Result<workspaces::WorkspaceSummary, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    Ok(refused(
        workspaces::rename(&ctx.db, workspace_id, actor.user_id, name, Some(request)).await?,
    ))
}

/// Changes the actor's own picture, or with `None`, removes it.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn set_avatar(
    ctx: &AppContext,
    actor: &CurrentUser,
    image: Option<Vec<u8>>,
) -> loco_rs::Result<Result<Option<Uuid>, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    Ok(Ok(avatars::set_person(&ctx.db, actor.user_id, image).await?))
}

/// Changes a workspace's logo, or with `None`, removes it.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn set_logo(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    image: Option<Vec<u8>>,
    request: RequestContext,
) -> loco_rs::Result<Result<Option<Uuid>, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    Ok(refused(
        avatars::set_logo(&ctx.db, workspace_id, actor.user_id, image, Some(request)).await?,
    ))
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn change_member_role(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    member_id: Uuid,
    role: MemberRole,
    request: RequestContext,
) -> loco_rs::Result<Result<(), WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    Ok(refused(
        memberships::change_role(
            &ctx.db,
            workspace_id,
            actor.user_id,
            member_id,
            role,
            Some(request),
        )
        .await?,
    ))
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn remove_member(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    member_id: Uuid,
    request: RequestContext,
) -> loco_rs::Result<Result<memberships::Removed, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    Ok(refused(
        memberships::remove(
            &ctx.db,
            workspace_id,
            actor.user_id,
            member_id,
            Some(request),
        )
        .await?,
    ))
}

/// The key the GitHub installation `state` is derived from: the token signing key,
/// so there is no extra secret to manage.
///
/// # Errors
///
/// Returns an error when `auth.jwt` is missing, which boot already requires.
pub fn github_state_secret(ctx: &AppContext) -> loco_rs::Result<Vec<u8>> {
    ctx.config
        .auth
        .as_ref()
        .and_then(|auth| auth.jwt.as_ref())
        .map(|jwt| jwt.secret.as_bytes().to_vec())
        .ok_or_else(|| loco_rs::Error::string("auth.jwt is not configured"))
}

/// The region new environments are created in. Set at creation and never changed.
#[must_use]
pub fn region() -> String {
    std::env::var("RYOKAI_REGION")
        .ok()
        .filter(|region| !region.trim().is_empty())
        .unwrap_or_else(|| "accra-1".to_owned())
}

/// Finishes a GitHub installation, from the redirect GitHub sends back.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn complete_github_setup(
    ctx: &AppContext,
    actor: &CurrentUser,
    setup: &github_service::Setup,
    request: RequestContext,
) -> loco_rs::Result<Result<github_service::Connected, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    let github = Github::from_context(ctx);
    let secret = github_state_secret(ctx)?;
    Ok(refused(
        github_service::connect(
            &ctx.db,
            &github,
            &secret,
            actor.user_id,
            setup,
            Some(request),
        )
        .await?,
    ))
}

/// Creates a project from a repository the workspace's GitHub can see.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn connect_project(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    input: projects::ConnectInput,
    request: RequestContext,
) -> loco_rs::Result<Result<projects::ConnectedProject, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    let github = Github::from_context(ctx);
    Ok(refused(
        projects::connect(
            &ctx.db,
            &github,
            workspace_id,
            actor.user_id,
            input,
            &region(),
            Some(request),
        )
        .await?,
    ))
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn deploy(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    environment_id: Uuid,
    request: RequestContext,
) -> loco_rs::Result<Result<deployments::Queued, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    // The head commit is read before the deploy is queued, and outside its
    // transaction. If GitHub is slow or unavailable the deploy still goes ahead, and
    // the builder resolves the branch when it clones.
    let head =
        match deployments::source(&ctx.db, workspace_id, actor.user_id, environment_id).await? {
            Some(source) => Github::from_context(ctx)
                .head_commit(
                    &source.installation_id,
                    &source.repository_full_name,
                    &source.branch,
                )
                .await
                .ok()
                .and_then(|commit| deployments::Head::new(commit.sha, commit.message)),
            None => None,
        };
    Ok(refused(
        deployments::deploy(
            &ctx.db,
            workspace_id,
            actor.user_id,
            environment_id,
            head,
            Some(request),
        )
        .await?,
    ))
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn roll_back(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    environment_id: Uuid,
    rollback: deployments::Rollback,
    request: RequestContext,
) -> loco_rs::Result<Result<deployments::Queued, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    Ok(refused(
        deployments::roll_back(
            &ctx.db,
            workspace_id,
            actor.user_id,
            environment_id,
            rollback,
            Some(request),
        )
        .await?,
    ))
}

/// Releases a build that was stopped for breaking what is live.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn release_anyway(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    deployment_id: Uuid,
    request: RequestContext,
) -> loco_rs::Result<Result<deployments::Queued, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    Ok(refused(
        deployments::release_anyway(
            &ctx.db,
            workspace_id,
            actor.user_id,
            deployment_id,
            Some(request),
        )
        .await?,
    ))
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn update_build_settings(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    environment_id: Uuid,
    settings: environments::BuildSettings,
    request: RequestContext,
) -> loco_rs::Result<Result<bool, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    Ok(refused(
        environments::update_build(
            &ctx.db,
            &Github::from_context(ctx),
            workspace_id,
            actor.user_id,
            environment_id,
            settings,
            Some(request),
        )
        .await?,
    ))
}

/// The key environment variables are sealed with: `RYOKAI_SECRET_KEY`, required in
/// production, with a development default elsewhere.
///
/// # Errors
///
/// When the key is missing in production or malformed.
pub fn secret_key(ctx: &AppContext) -> loco_rs::Result<[u8; 32]> {
    secrets::key_from_env(matches!(
        ctx.environment,
        loco_rs::environment::Environment::Production
    ))
}

/// Sets one of the values used only in release checks, or removes it if there is none.
///
/// # Errors
///
/// Returns an error for infrastructure failures only.
#[allow(clippy::too_many_arguments)]
pub async fn change_check_value(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    environment_id: Uuid,
    name: &str,
    value: Option<&str>,
    request: RequestContext,
) -> loco_rs::Result<Result<(), WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    let key = secret_key(ctx)?;
    Ok(refused(
        check_values::change(
            &ctx.db,
            &key,
            workspace_id,
            actor.user_id,
            environment_id,
            name,
            value,
            Some(request),
        )
        .await?,
    ))
}

/// What a change to one variable does.
pub enum VariableChange {
    Set { name: String, value: String },
    Remove { name: String },
}

/// # Errors
///
/// Returns an error for infrastructure failures only.
pub async fn change_variable(
    ctx: &AppContext,
    workspace_id: Uuid,
    actor: &CurrentUser,
    environment_id: Uuid,
    change: VariableChange,
    request: RequestContext,
) -> loco_rs::Result<Result<secrets::Saved, WorkspaceRefusal>> {
    if let Err(refusal) = mutation_allowed(ctx, actor.user_id).await {
        return Ok(Err(refusal));
    }
    let key = secret_key(ctx)?;
    let outcome = match change {
        VariableChange::Set { name, value } => {
            secrets::set(
                &ctx.db,
                &key,
                workspace_id,
                actor.user_id,
                environment_id,
                &name,
                &value,
                Some(request),
            )
            .await?
        }
        VariableChange::Remove { name } => {
            secrets::remove(
                &ctx.db,
                &key,
                workspace_id,
                actor.user_id,
                environment_id,
                &name,
                Some(request),
            )
            .await?
        }
    };
    Ok(refused(outcome))
}
