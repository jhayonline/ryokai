//! Server functions behind the Team and Settings pages.
//!
//! Like the account forms, each one calls the same flow as the JSON API, so the rules
//! cannot drift between the two. The views only decide which controls to show; every
//! change is checked again on the server inside its own transaction.
//!
//! Without the WASM bundle a form post is answered with a redirect back to the page,
//! which then renders the new state. With it, refusals render inline.

use leptos::prelude::*;
use serde::{Deserialize, Serialize};

use crate::ui::auth::actions::FormState;

/// The Settings page's data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsView {
    pub name: String,
    pub slug: String,
    pub role: String,
    pub email: String,
    pub can_rename: bool,
}

/// The Team page's data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamView {
    pub members: Vec<TeamMember>,
    /// Roles this viewer may invite with, lowest first. Empty without `member.invite`.
    pub invitable_roles: Vec<String>,
    /// Roles this viewer may assign to someone else, lowest first.
    pub assignable_roles: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TeamMember {
    pub id: String,
    pub name: String,
    pub email: String,
    pub role: String,
    pub pending: bool,
    pub you: bool,
    pub can_change_role: bool,
    /// Remove, or for your own row, leave.
    pub can_remove: bool,
}

#[server(prefix = "/_fn", endpoint = "load-settings")]
pub async fn load_settings(workspace: String) -> Result<Option<SettingsView>, ServerFnError> {
    use crate::backend::auth::rbac::Capability;

    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    Ok(Some(SettingsView {
        name: access.workspace.name.clone(),
        slug: access.workspace.slug.clone(),
        role: access.workspace.role.as_str().to_owned(),
        email: user.email,
        can_rename: access.can(Capability::WorkspaceUpdate),
    }))
}

#[server(prefix = "/_fn", endpoint = "load-team")]
pub async fn load_team(workspace: String) -> Result<Option<TeamView>, ServerFnError> {
    use crate::backend::{
        auth::rbac::Capability, models::enums::MemberRole, services::memberships,
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Ok(members) = memberships::list(&ctx.db, access.workspace.id, user.user_id).await? else {
        return Ok(None);
    };

    let mine = access.workspace.role;
    let up_to_mine = || {
        MemberRole::ALL
            .into_iter()
            .filter(|role| *role <= mine)
            .map(|role| role.as_str().to_owned())
            .collect::<Vec<_>>()
    };
    let can_change = access.can(Capability::MemberChangeRole);
    let can_remove = access.can(Capability::MemberRemove);

    Ok(Some(TeamView {
        members: members
            .into_iter()
            .map(|member| {
                let you = member.user_id == user.user_id;
                TeamMember {
                    id: member.id.to_string(),
                    name: member.name,
                    email: member.email,
                    role: member.role.as_str().to_owned(),
                    pending: member.accepted_at.is_none(),
                    you,
                    can_change_role: can_change && !you && member.role <= mine,
                    can_remove: you || (can_remove && member.role <= mine),
                }
            })
            .collect(),
        invitable_roles: if access.can(Capability::MemberInvite) {
            up_to_mine()
        } else {
            Vec::new()
        },
        assignable_roles: if can_change { up_to_mine() } else { Vec::new() },
    }))
}

#[server(prefix = "/_fn", endpoint = "rename-workspace")]
pub async fn rename_workspace(workspace: String, name: String) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    Ok(
        match flows::rename_workspace(&ctx, access.workspace.id, &user, &name, request).await? {
            Ok(_) => FormState::notice("Saved."),
            Err(refusal) => server::refused(refusal),
        },
    )
}

#[server(prefix = "/_fn", endpoint = "invite-member")]
pub async fn invite_member(
    workspace: String,
    email: String,
    role: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(role) = server::role(&role) else {
        return Ok(server::bad_role());
    };
    Ok(
        match flows::invite_member(&ctx, access.workspace.id, &user, &email, role, request).await? {
            Ok(sent) if sent.pending => FormState::notice(format!(
                "Invitation sent to {}. They join once they set a password.",
                sent.email
            )),
            Ok(sent) => FormState::notice(format!(
                "{} already had an account and is now a member.",
                sent.email
            )),
            Err(refusal) => server::refused(refusal),
        },
    )
}

#[server(prefix = "/_fn", endpoint = "change-role")]
pub async fn change_role(
    workspace: String,
    member_id: String,
    role: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let (Some(role), Some(member_id)) = (server::role(&role), server::uuid(&member_id)) else {
        return Ok(server::bad_role());
    };
    Ok(
        match flows::change_member_role(&ctx, access.workspace.id, &user, member_id, role, request)
            .await?
        {
            Ok(()) => FormState::notice("Role changed."),
            Err(refusal) => server::refused(refusal),
        },
    )
}

#[server(prefix = "/_fn", endpoint = "remove-member")]
pub async fn remove_member(
    workspace: String,
    member_id: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(member_id) = server::uuid(&member_id) else {
        return Ok(server::gone());
    };
    Ok(
        match flows::remove_member(&ctx, access.workspace.id, &user, member_id, request).await? {
            Ok(removed) if removed.was_self => {
                leptos_axum::redirect("/dashboard");
                FormState::default()
            }
            Ok(_) => FormState::notice("Removed."),
            Err(refusal) => server::refused(refusal),
        },
    )
}

/// Ends every session this person has, this one included.
#[server(prefix = "/_fn", endpoint = "sign-out-everywhere")]
pub async fn sign_out_everywhere() -> Result<(), ServerFnError> {
    use crate::backend::{auth::extract::CurrentUser, flows};

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let parts = expect_context::<axum::http::request::Parts>();
    if let Some(user) = CurrentUser::resolve(&ctx, &parts.headers).await? {
        flows::sign_out_everywhere(&ctx, &user).await?;
    }
    crate::ui::auth::actions::server::end_session(&ctx);
    leptos_axum::redirect("/sign-in");
    Ok(())
}

#[cfg(feature = "ssr")]
mod server {
    use leptos::prelude::*;
    use sea_orm::prelude::Uuid;

    use crate::{
        backend::{
            auth::extract::CurrentUser,
            flows::WorkspaceRefusal,
            models::enums::MemberRole,
            services::{
                Refused,
                workspaces::{self, WorkspaceAccess},
            },
        },
        ui::auth::actions::FormState,
    };

    /// The signed-in user and their access to `slug`, or `None` for either missing.
    pub(super) async fn viewer_in(
        slug: &str,
    ) -> Result<Option<(CurrentUser, WorkspaceAccess)>, ServerFnError> {
        let (ctx, _) = crate::ui::auth::actions::server::context()?;
        let parts = expect_context::<axum::http::request::Parts>();
        let Some(user) = CurrentUser::resolve(&ctx, &parts.headers).await? else {
            return Ok(None);
        };
        Ok(workspaces::access(&ctx.db, user.user_id, slug)
            .await?
            .map(|access| (user, access)))
    }

    pub(super) fn role(value: &str) -> Option<MemberRole> {
        MemberRole::parse(value)
    }

    pub(super) fn uuid(value: &str) -> Option<Uuid> {
        Uuid::parse_str(value).ok()
    }

    pub(super) fn gone() -> FormState {
        FormState::form_problem("That is no longer here. Reload the page.")
    }

    pub(super) fn bad_role() -> FormState {
        FormState {
            problems: vec![(
                "role".to_owned(),
                "Choose observer, engineer, maintainer or owner.".to_owned(),
            )],
            notice: None,
        }
    }

    /// What a refused change looks like on the page.
    pub(super) fn refused(refusal: WorkspaceRefusal) -> FormState {
        let refused = match refusal {
            WorkspaceRefusal::RateLimited(decision) => {
                return FormState::form_problem(format!(
                    "Too many changes. Try again in {} minutes.",
                    decision.retry_after_seconds.div_ceil(60).max(1)
                ));
            }
            WorkspaceRefusal::Refused(refused) => refused,
        };
        match refused {
            Refused::Invalid(fields) => FormState {
                problems: fields
                    .into_iter()
                    .map(|problem| (problem.field.to_owned(), problem.message))
                    .collect(),
                notice: None,
            },
            Refused::AlreadyMember => FormState {
                problems: vec![(
                    "email".to_owned(),
                    "That person is already in this workspace.".to_owned(),
                )],
                notice: None,
            },
            Refused::Forbidden(_) => FormState::form_problem("Your role cannot do that here."),
            Refused::CannotGrant(role) => {
                FormState::form_problem(format!("You cannot grant the {} role.", role.as_str()))
            }
            Refused::OutranksYou(role) => FormState::form_problem(format!(
                "Only an owner can change another {}'s membership.",
                role.as_str()
            )),
            Refused::OwnRole => FormState::form_problem(
                "You cannot change your own role. Another maintainer or owner can.",
            ),
            Refused::LastOwner => FormState::form_problem(
                "A workspace must keep at least one owner. Make someone else an owner first.",
            ),
            Refused::NotFound => gone(),
        }
    }
}
