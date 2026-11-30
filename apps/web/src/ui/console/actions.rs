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
    /// The person's, for the letter shown when they have no picture.
    pub person: String,
    pub email: String,
    pub avatar: Option<String>,
    pub logo: Option<String>,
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
    pub avatar: Option<String>,
    pub role: String,
    pub pending: bool,
    pub you: bool,
    pub can_change_role: bool,
    /// Remove, or for your own row, leave.
    pub can_remove: bool,
}

#[server(prefix = "/_fn", endpoint = "load-settings")]
pub async fn load_settings(workspace: String) -> Result<Option<SettingsView>, ServerFnError> {
    use super::avatar::address;
    use crate::backend::{auth::rbac::Capability, services::avatars};

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let seen = avatars::seen(&ctx.db, user.user_id).await?;
    let slug = &access.workspace.slug;
    Ok(Some(SettingsView {
        avatar: seen
            .mine
            .map(|version| address::person(slug, &user.user_id, &version)),
        logo: seen
            .logos
            .get(&access.workspace.id)
            .map(|version| address::logo(slug, version)),
        person: user.name,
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
        auth::rbac::Capability,
        models::enums::MemberRole,
        services::{avatars, memberships},
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Ok(members) = memberships::list(&ctx.db, access.workspace.id, user.user_id).await? else {
        return Ok(None);
    };
    let pictures = avatars::people(&ctx.db, access.workspace.id, user.user_id).await?;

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
                    avatar: pictures.get(&member.user_id).map(|version| {
                        super::avatar::address::person(
                            &access.workspace.slug,
                            &member.user_id,
                            version,
                        )
                    }),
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

/// A picture that was changed: what to say, and where the new one is. `None` in both
/// places means that it was removed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PictureChanged {
    pub problem: Option<String>,
    pub address: Option<String>,
}

/// Changes the viewer's own picture, or the workspace's logo. `image` is a PNG in
/// base64, or empty to remove the one there is.
#[server(prefix = "/_fn", endpoint = "change-picture")]
pub async fn change_picture(
    workspace: String,
    logo: bool,
    image: String,
) -> Result<PictureChanged, ServerFnError> {
    use base64::{Engine as _, engine::general_purpose::STANDARD};

    use super::avatar::address;
    use crate::backend::{flows, services::avatars};

    let problem = |text: String| PictureChanged {
        problem: Some(text),
        address: None,
    };
    let refusal = |state: FormState| {
        problem(
            state
                .problem("")
                .unwrap_or_else(|| "That picture could not be changed.".to_owned()),
        )
    };
    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(refusal(server::gone()));
    };
    let image = if image.is_empty() {
        None
    } else {
        let clean = STANDARD
            .decode(&image)
            .ok()
            .and_then(|bytes| avatars::clean(&bytes));
        if clean.is_none() {
            return Ok(problem(
                "That picture could not be used. Try a different one.".to_owned(),
            ));
        }
        clean
    };
    let slug = &access.workspace.slug;
    let changed = if logo {
        flows::set_logo(&ctx, access.workspace.id, &user, image, request)
            .await?
            .map(|version| version.map(|version| address::logo(slug, &version)))
    } else {
        flows::set_avatar(&ctx, &user, image)
            .await?
            .map(|version| version.map(|version| address::person(slug, &user.user_id, &version)))
    };
    Ok(match changed {
        Ok(address) => PictureChanged {
            problem: None,
            address,
        },
        Err(refused) => refusal(server::refused(refused)),
    })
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

/// Where `/dashboard` leads for the signed-in viewer: their first workspace, the page
/// for someone with none, or sign-in.
#[server(prefix = "/_fn", endpoint = "home-path")]
pub async fn home_path() -> Result<String, ServerFnError> {
    use crate::backend::{auth::extract::CurrentUser, services::workspaces};

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let parts = expect_context::<axum::http::request::Parts>();
    let Some(user) = CurrentUser::resolve(&ctx, &parts.headers).await? else {
        return Ok("/sign-in?next=%2Fdashboard".to_owned());
    };
    Ok(workspaces::list_for(&ctx.db, user.user_id)
        .await?
        .first()
        .map_or_else(
            || "/dashboard/no-workspace".to_owned(),
            |workspace| format!("/{}", workspace.slug),
        ))
}

/// One project row on the overview.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectLine {
    pub name: String,
    pub slug: String,
    /// Where its picture is served, when it has one.
    pub picture: Option<String>,
    /// Nothing, if it has no production environment.
    pub state: Option<super::app_state::AppState>,
    /// `latest-react-portfolio.ryokai.app`, once it has one.
    pub address: Option<String>,
    pub repository: Option<String>,
    pub branch: Option<String>,
}

#[server(prefix = "/_fn", endpoint = "load-projects")]
pub async fn load_projects(workspace: String) -> Result<Option<Vec<ProjectLine>>, ServerFnError> {
    use crate::backend::services::projects;

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let states = server::app_states(&workspace)
        .await?
        .map(|states| states.apps)
        .unwrap_or_default();
    Ok(projects::list(&ctx.db, access.workspace.id, user.user_id)
        .await?
        .ok()
        .map(|projects| {
            let storage =
                crate::backend::integrations::storage::Storage::from_context(&ctx).is_some();
            projects
                .into_iter()
                .map(|project| {
                    let state = states
                        .iter()
                        .find(|state| state.project == project.slug)
                        .cloned();
                    server::project_line(&access.workspace.slug, project, state, storage)
                })
                .collect()
        }))
}

/// The audit log page's data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditView {
    /// The viewer's role cannot read the log. Carries their role, so the page can say
    /// what changed rather than silently sending them elsewhere.
    Refused { role: String },
    Page {
        entries: Vec<AuditLine>,
        /// The `before` value for the next, older page.
        next: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditLine {
    /// UTC, minute precision: `2026-11-21 14:03`.
    pub when: String,
    pub actor: String,
    pub action: String,
    pub subject: String,
    /// `before → after`, as compact `key: value` text. Empty when nothing was recorded.
    pub change: String,
}

#[server(prefix = "/_fn", endpoint = "load-audit")]
pub async fn load_audit(
    workspace: String,
    before: Option<String>,
) -> Result<Option<AuditView>, ServerFnError> {
    use crate::backend::services::{Refused, audit};

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let before = before.as_deref().and_then(server::uuid);
    Ok(
        match audit::page(&ctx.db, access.workspace.id, user.user_id, before).await? {
            Ok(page) => Some(AuditView::Page {
                entries: page.entries.iter().map(server::audit_line).collect(),
                next: page.next.map(|next| next.to_string()),
            }),
            Err(Refused::Forbidden(_)) => Some(AuditView::Refused {
                role: access.workspace.role.as_str().to_owned(),
            }),
            Err(_) => None,
        },
    )
}

/// Creates a workspace owned by the signed-in person and opens it.
#[server(prefix = "/_fn", endpoint = "create-workspace")]
pub async fn create_workspace(name: String) -> Result<FormState, ServerFnError> {
    use crate::backend::{auth::extract::CurrentUser, flows};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let parts = expect_context::<axum::http::request::Parts>();
    let Some(user) = CurrentUser::resolve(&ctx, &parts.headers).await? else {
        leptos_axum::redirect("/sign-in");
        return Ok(FormState::default());
    };
    Ok(
        match flows::create_workspace(&ctx, &user, &name, request).await? {
            Ok(created) => {
                leptos_axum::redirect(&format!("/{}", created.slug));
                FormState::default()
            }
            Err(refusal) => server::refused(refusal),
        },
    )
}

/// The New project page's data.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewProjectView {
    /// The viewer's role can create projects. Without it the page explains rather
    /// than offering buttons the server would refuse.
    pub can_create: bool,
    pub github: GithubState,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum GithubState {
    /// No GitHub App is configured for this Ryokai.
    NotConfigured,
    /// Nothing is connected yet.
    Disconnected { install_url: Option<String> },
    /// GitHub could not be reached just now.
    Unavailable,
    Ready {
        repositories: Vec<RepositoryLine>,
        /// Repositories before the filter was applied, so "no match" and "none at
        /// all" read differently.
        total: usize,
        install_url: Option<String>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RepositoryLine {
    pub installation_id: String,
    pub id: String,
    pub full_name: String,
    pub default_branch: String,
    pub private: bool,
}

#[server(prefix = "/_fn", endpoint = "load-new-project")]
pub async fn load_new_project(
    workspace: String,
    filter: Option<String>,
) -> Result<Option<NewProjectView>, ServerFnError> {
    use crate::backend::{
        auth::rbac::Capability,
        flows,
        integrations::github::Github,
        services::{GithubProblem, Refused, github},
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let can_create = access.can(Capability::ProjectCreate);
    let client = Github::from_context(&ctx);
    if !client.is_configured() {
        return Ok(Some(NewProjectView {
            can_create,
            github: GithubState::NotConfigured,
        }));
    }
    let secret = flows::github_state_secret(&ctx)?;
    let install_url = match github::install_url(
        &client,
        &secret,
        access.workspace.id,
        chrono::Utc::now(),
    )
    .await
    {
        Ok(url) => Some(url),
        // The app's settings contradict GitHub; the log says how.
        Err(GithubProblem::NotConfigured) => {
            return Ok(Some(NewProjectView {
                can_create,
                github: GithubState::NotConfigured,
            }));
        }
        Err(_) => None,
    };
    if !can_create {
        return Ok(Some(NewProjectView {
            can_create,
            github: GithubState::Disconnected { install_url: None },
        }));
    }
    let connected = github::installations(&ctx.db, access.workspace.id, user.user_id)
        .await?
        .unwrap_or_default();
    if connected.is_empty() {
        return Ok(Some(NewProjectView {
            can_create,
            github: GithubState::Disconnected { install_url },
        }));
    }
    let github_state =
        match github::repositories(&ctx.db, &client, access.workspace.id, user.user_id).await? {
            Ok(found) => {
                let total = found.len();
                let needle = filter.unwrap_or_default().trim().to_lowercase();
                let repositories = found
                    .into_iter()
                    .filter(|repository| {
                        needle.is_empty() || repository.full_name.to_lowercase().contains(&needle)
                    })
                    .map(|repository| RepositoryLine {
                        installation_id: repository.installation_id,
                        id: repository.id,
                        full_name: repository.full_name,
                        default_branch: repository.default_branch,
                        private: repository.private,
                    })
                    .collect();
                GithubState::Ready {
                    repositories,
                    total,
                    install_url,
                }
            }
            Err(Refused::Github(GithubProblem::NotConfigured)) => GithubState::NotConfigured,
            Err(_) => GithubState::Unavailable,
        };
    Ok(Some(NewProjectView {
        can_create,
        github: github_state,
    }))
}

/// Creates a project from a repository, with any variables pasted for it, and opens
/// its first deployment so the build can be watched.
#[server(prefix = "/_fn", endpoint = "connect-repository")]
pub async fn connect_repository(
    workspace: String,
    installation_id: String,
    repository_id: String,
    branch: Option<String>,
    root_directory: Option<String>,
    variables: Option<String>,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{
        auth::rbac::Capability,
        flows,
        services::{projects::ConnectInput, secrets},
    };

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    // Checked before anything is created, so a typo in a variable never leaves a
    // project behind without the variables it needs.
    let variables = match secrets::parse_env(variables.as_deref().unwrap_or_default()) {
        Ok(values) => values,
        Err(problems) => {
            return Ok(FormState {
                problems: vec![("variables".to_owned(), problems.join(" "))],
                notice: None,
            });
        }
    };
    if !variables.is_empty() && !access.can(Capability::SecretWrite) {
        return Ok(FormState {
            problems: vec![(
                "variables".to_owned(),
                "Setting variables needs the maintainer role. Leave them out and ask a maintainer to add them.".to_owned(),
            )],
            notice: None,
        });
    }
    let input = ConnectInput {
        installation_id,
        repository_id,
        branch: branch.unwrap_or_default(),
        root_directory: root_directory.unwrap_or_default(),
    };
    let connected =
        match flows::connect_project(&ctx, access.workspace.id, &user, input, request.clone())
            .await?
        {
            Ok(connected) => connected,
            Err(refusal) => return Ok(server::refused(refusal)),
        };
    if !variables.is_empty() {
        // The releaser attaches the newest variables when the build is released, so
        // writing them just after the build was queued still reaches the first deploy.
        let key = flows::secret_key(&ctx)?;
        if let Err(refused) = secrets::set_many(
            &ctx.db,
            &key,
            access.workspace.id,
            user.user_id,
            connected.environment_id,
            variables,
            Some(request),
        )
        .await?
        {
            return Ok(server::refused(flows::WorkspaceRefusal::Refused(refused)));
        }
    }
    leptos_axum::redirect(&format!(
        "/{}/deployments/{}",
        access.workspace.slug, connected.deployment_id
    ));
    Ok(FormState::default())
}

/// What GitHub's return to Ryokai came to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SetupOutcome {
    /// Connected: carry on at this path.
    Connected(String),
    /// Not connected, and why, in words.
    Problem(String),
}

/// GitHub's Setup URL lands here with the installation id, the one-time code and the
/// state. It runs once, during the page's server render.
#[server(prefix = "/_fn", endpoint = "complete-github-setup")]
pub async fn complete_github_setup(
    installation_id: Option<String>,
    code: Option<String>,
    state: Option<String>,
    setup_action: Option<String>,
) -> Result<SetupOutcome, ServerFnError> {
    use crate::backend::{auth::extract::CurrentUser, flows, services::github::Setup};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let parts = expect_context::<axum::http::request::Parts>();
    let Some(user) = CurrentUser::resolve(&ctx, &parts.headers).await? else {
        return Ok(SetupOutcome::Problem(
            "Sign in, then start again from the New project page.".to_owned(),
        ));
    };
    if setup_action.as_deref() == Some("request") {
        return Ok(SetupOutcome::Problem(
            "GitHub sent your request to the organization's owners. Once one of them approves it, start again from the New project page."
                .to_owned(),
        ));
    }
    let (Some(installation_id), Some(code), Some(state)) = (installation_id, code, state) else {
        return Ok(SetupOutcome::Problem(
            "GitHub did not send back everything needed to finish connecting. Start again from the New project page."
                .to_owned(),
        ));
    };
    let setup = Setup {
        installation_id,
        code,
        state,
    };
    Ok(
        match flows::complete_github_setup(&ctx, &user, &setup, request).await? {
            Ok(connected) => {
                SetupOutcome::Connected(format!("/{}/new?source=github", connected.workspace_slug))
            }
            Err(refusal) => {
                SetupOutcome::Problem(server::refused(refusal).problem("").unwrap_or_else(|| {
                    "That did not work. Start again from the New project page.".to_owned()
                }))
            }
        },
    )
}

/// Everything the project page shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectPage {
    pub name: String,
    pub slug: String,
    pub repository: Option<String>,
    pub branch: String,
    pub region: String,
    pub environment_id: String,
    /// Its state, and when that is from.
    pub state: (super::app_state::AppState, String),
    pub url: Option<String>,
    pub active_version: Option<i32>,
    /// "3 minutes ago", "Nov 22".
    pub published: Option<String>,
    pub picture: Picture,
    pub versions: Vec<super::versions::Version>,
    pub builds: Vec<BuildLine>,
    pub can_deploy: bool,
    /// One per open pull request.
    pub previews: Vec<PreviewLine>,
}

/// A pull request's preview of the project.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PreviewLine {
    /// "#12".
    pub pull_request: String,
    pub branch: String,
    pub url: Option<String>,
    /// As the status badge names it.
    pub status: String,
    /// "a1b2c3d · Fix the checkout total", and when.
    pub last: Option<(String, String)>,
    /// The pull request on GitHub, when the repository is known.
    pub pull_request_url: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Picture {
    /// The newest picture, at an address that changes when the picture does.
    Captured { src: String, newer_on_its_way: bool },
    /// The first picture is being taken.
    Pending,
    /// The last attempt failed, and why.
    Failed { reason: String },
    /// No picture, and none expected yet.
    None,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BuildLine {
    pub id: String,
    pub happened: super::app_state::HappenedLine,
    pub framework: String,
    /// `Pushed · 4b1df28`, `Deployed by hand · main`.
    pub source: String,
    pub message: String,
    pub when: String,
}

#[server(prefix = "/_fn", endpoint = "load-project")]
pub async fn load_project(
    workspace: String,
    project: String,
) -> Result<Option<ProjectPage>, ServerFnError> {
    use crate::backend::{
        auth::rbac::Capability,
        integrations::storage::Storage,
        services::{deployments, previews, projects},
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let ws = access.workspace.id;
    let Ok(found) = projects::detail(&ctx.db, ws, user.user_id, &project).await? else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    let revisions = deployments::revisions(&ctx.db, ws, user.user_id, found.environment_id)
        .await?
        .unwrap_or_default();
    let builds = deployments::list(&ctx.db, ws, user.user_id, Some(&found.slug), None)
        .await?
        .map(|page| page.rows)
        .unwrap_or_default();
    let preview = previews::state(&ctx.db, ws, user.user_id, found.environment_id)
        .await?
        .unwrap_or_default();
    let previews = projects::previews(&ctx.db, ws, user.user_id, found.id)
        .await?
        .into_iter()
        .map(|preview| {
            let in_flight = preview.last.as_ref().is_some_and(|(status, ..)| {
                matches!(
                    status.as_str(),
                    "queued" | "detecting" | "building" | "publishing" | "releasing"
                )
            });
            let status = match &preview.last {
                Some((status, ..)) if in_flight || status == "failed" => status.clone(),
                _ => server::environment_status(&preview.status, !preview.hostname.is_empty()),
            };
            PreviewLine {
                pull_request: format!("#{}", preview.pull_request),
                pull_request_url: found.repository.as_ref().map(|repository| {
                    format!(
                        "https://github.com/{repository}/pull/{}",
                        preview.pull_request
                    )
                }),
                branch: preview.branch,
                url: (!preview.hostname.is_empty())
                    .then(|| projects::public_url(&preview.hostname)),
                status,
                last: preview.last.map(|(_, commit, message, at)| {
                    let short: String = commit.chars().take(7).collect();
                    (
                        if message.is_empty() {
                            short.clone()
                        } else {
                            format!("{short} · {message}")
                        },
                        server::when(at, now),
                    )
                }),
            }
        })
        .collect();
    let storage = Storage::from_context(&ctx).is_some();
    let picture = match (preview.latest, storage) {
        (Some(latest), true) => Picture::Captured {
            src: format!(
                "/{}/projects/{}/preview.webp?v={}",
                access.workspace.slug, found.slug, latest.id
            ),
            newer_on_its_way: preview.pending,
        },
        _ if preview.pending => Picture::Pending,
        _ => preview
            .failure
            .map_or(Picture::None, |reason| Picture::Failed { reason }),
    };

    let Some(state) = server::app_state(&workspace, &found.slug).await? else {
        return Ok(None);
    };
    Ok(Some(ProjectPage {
        state,
        name: found.name,
        slug: found.slug,
        repository: found.repository,
        branch: found.branch,
        region: found.region,
        environment_id: found.environment_id.to_string(),
        url: found.public_url,
        active_version: found.active_version,
        published: found.published_at.map(|at| server::when(at, now)),
        picture,
        versions: super::versions::words::versions(
            &revisions,
            &access.workspace.slug,
            access.can(Capability::EnvironmentDeploy),
            now,
        ),
        builds: builds
            .into_iter()
            .take(5)
            .map(|row| BuildLine {
                id: row.id.to_string(),
                source: format!(
                    "{} · {}",
                    server::started_by(&row.trigger),
                    if row.commit.is_empty() {
                        row.branch.clone()
                    } else {
                        row.commit.chars().take(7).collect()
                    }
                ),
                happened: super::app_state::words::happened_line(
                    &row.status,
                    row.failure_kind.as_deref(),
                ),
                framework: row.framework,
                message: row.message,
                when: server::when(row.queued_at, now),
            })
            .collect(),
        can_deploy: access.can(Capability::EnvironmentDeploy),
        previews,
    }))
}

/// Queues a deployment of the environment's branch.
#[server(prefix = "/_fn", endpoint = "deploy-environment")]
pub async fn deploy_environment(
    workspace: String,
    environment_id: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(server::gone());
    };
    Ok(
        match flows::deploy(&ctx, access.workspace.id, &user, environment, request).await? {
            Ok(queued) if queued.superseded > 0 => FormState::notice(
                "Deploying. An earlier build that had not finished was stopped in its favour.",
            ),
            Ok(_) => FormState::notice("Deploying. It appears under Recent builds."),
            Err(refusal) => server::refused(refusal),
        },
    )
}

/// Puts an earlier revision back into service, without a build. `variables` is
/// `original` for the ones it was released with; left out, it is the current ones.
/// `shown` is the revision the person was told is the current one, or empty for none.
/// It is required: without it, what they confirmed could be done to something else.
#[server(prefix = "/_fn", endpoint = "roll-back")]
pub async fn roll_back_to(
    workspace: String,
    environment_id: String,
    revision_id: String,
    shown: String,
    #[server(default)] variables: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{
        flows,
        services::deployments::{Replacing, Rollback, Variables},
    };

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let (Some(environment), Some(revision)) =
        (server::uuid(&environment_id), server::uuid(&revision_id))
    else {
        return Ok(server::gone());
    };
    let variables = match variables.as_str() {
        "" | "current" => Variables::Current,
        "original" => Variables::Original,
        // Never guessed: the wrong one could bring back a leaked key.
        _ => return Ok(server::gone()),
    };
    let shown = match shown.as_str() {
        "" => None,
        id => match server::uuid(id) {
            Some(id) => Some(id),
            None => return Ok(server::gone()),
        },
    };
    Ok(
        match flows::roll_back(
            &ctx,
            access.workspace.id,
            &user,
            environment,
            Rollback {
                revision_id: revision,
                variables,
                replacing: Replacing::Shown(shown),
            },
            request,
        )
        .await?
        {
            Ok(queued) => FormState::notice(match queued.revision {
                Some(version) if queued.at_once => format!("Revision {version} is starting."),
                Some(version) => format!(
                    "Revision {version} is being checked. Your site switches to it if it passes."
                ),
                None => "It is being checked.".to_owned(),
            }),
            Err(refusal) => server::refused(refusal),
        },
    )
}

/// Releases a build that was stopped because what is live did not work on the data it
/// changed.
#[server(prefix = "/_fn", endpoint = "release-anyway")]
pub async fn release_anyway(workspace: String, id: String) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(deployment) = server::uuid(&id) else {
        return Ok(server::gone());
    };
    Ok(
        match flows::release_anyway(&ctx, access.workspace.id, &user, deployment, request).await? {
            Ok(_) => FormState::notice(
                "Releasing. The new version is checked again first. It appears under Deployments.",
            ),
            Err(refusal) => server::refused(refusal),
        },
    )
}

/// Asks for a new picture of the site.
#[server(prefix = "/_fn", endpoint = "retake-picture")]
pub async fn retake_picture(
    workspace: String,
    environment_id: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::services::previews;

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(server::gone());
    };
    Ok(
        match previews::request(&ctx.db, access.workspace.id, user.user_id, environment).await? {
            Ok(true) => FormState::notice("Taking a new picture. It takes a few seconds."),
            Ok(false) => {
                FormState::notice("A picture was asked for a moment ago; it is on its way.")
            }
            Err(refused) => {
                server::refused(crate::backend::flows::WorkspaceRefusal::Refused(refused))
            }
        },
    )
}

/// A signed address for the environment's live runtime logs on `relay`.
#[server(prefix = "/_fn", endpoint = "watch-logs")]
pub async fn watch_logs(
    workspace: String,
    environment_id: String,
) -> Result<Option<String>, ServerFnError> {
    use crate::backend::{
        flows,
        services::log_streams::{self, StreamScope},
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(None);
    };
    let key =
        log_streams::key_from_secret(&String::from_utf8_lossy(&flows::github_state_secret(&ctx)?))?;
    Ok(log_streams::open(
        &ctx.db,
        &key,
        &log_streams::relay_origin(),
        access.workspace.id,
        user.user_id,
        StreamScope::Environment,
        environment,
        chrono::Utc::now(),
    )
    .await?
    .ok()
    .map(|stream| stream.url))
}

/// The deployment list.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentsView {
    pub rows: Vec<DeploymentListRow>,
    /// The `before` value for older deployments, when there are more.
    pub next: Option<String>,
    /// Every project, for the filter: `(slug, name)`.
    pub projects: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentListRow {
    pub id: String,
    pub project: String,
    pub environment: String,
    pub happened: super::app_state::HappenedLine,
    /// `main · 4b1df28`.
    pub source: String,
    pub message: String,
    /// "Pushed", "Deployed by hand".
    pub started_by: String,
    pub when: String,
    /// "Today", "Yesterday" or "Fri 20 Nov", for grouping a list by day.
    pub day: String,
    /// "14:03", Accra time.
    pub time: String,
    pub failure: Option<String>,
}

#[server(prefix = "/_fn", endpoint = "load-deployments")]
pub async fn load_deployments(
    workspace: String,
    project: Option<String>,
    before: Option<String>,
) -> Result<Option<DeploymentsView>, ServerFnError> {
    use crate::backend::services::{deployments, projects};

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let ws = access.workspace.id;
    let project = project.filter(|slug| !slug.is_empty());
    let Ok(page) = deployments::list(
        &ctx.db,
        ws,
        user.user_id,
        project.as_deref(),
        before.as_deref().and_then(server::uuid),
    )
    .await?
    else {
        return Ok(None);
    };
    let projects = projects::list(&ctx.db, ws, user.user_id)
        .await?
        .unwrap_or_default()
        .into_iter()
        .map(|project| (project.slug, project.name))
        .collect();
    let now = chrono::Utc::now();
    Ok(Some(DeploymentsView {
        rows: page
            .rows
            .into_iter()
            .map(|row| server::deployment_line(row, now))
            .collect(),
        next: page.next.map(|id| id.to_string()),
        projects,
    }))
}

/// One deployment's page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentView {
    pub id: String,
    pub project_name: String,
    pub project_slug: String,
    pub environment: String,
    pub status: String,
    pub happened: super::app_state::HappenedLine,
    pub started_by: String,
    pub repository: Option<String>,
    pub branch: String,
    pub commit: String,
    pub message: String,
    pub framework: String,
    pub image_digest: Option<String>,
    pub revision: Option<i32>,
    pub failure: Option<String>,
    /// What a failure means and what to do about it.
    pub outcome: Option<super::app_state::Outcome>,
    /// When `outcome` is from.
    pub updated: String,
    /// Whether the viewer may release it although it breaks what is live.
    pub can_release_anyway: bool,
    pub stages: Vec<Stage>,
    /// Still on its way to live or failed: the page follows the log live.
    pub in_flight: bool,
    /// `(sequence, stream, message)`.
    pub lines: Vec<(i32, String, String)>,
}

/// One step of the way from queued to live.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stage {
    pub name: String,
    /// `done`, `current`, `failed` or `waiting`.
    pub state: String,
    /// When it began or finished, as "3 minutes ago", when known.
    pub at: Option<String>,
}

#[server(prefix = "/_fn", endpoint = "load-deployment")]
pub async fn load_deployment(
    workspace: String,
    id: String,
) -> Result<Option<DeploymentView>, ServerFnError> {
    use super::app_state::words;
    use crate::backend::services::deployments;

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Some(id) = server::uuid(&id) else {
        return Ok(None);
    };
    let ws = access.workspace.id;
    let Ok(found) = deployments::detail(&ctx.db, ws, user.user_id, id).await? else {
        return Ok(None);
    };
    let lines = deployments::log(&ctx.db, ws, user.user_id, id, None)
        .await?
        .unwrap_or_default()
        .into_iter()
        .map(|line| (line.sequence, line.stream, line.message))
        .collect();
    let now = chrono::Utc::now();
    let row = &found.row;
    let in_flight = matches!(
        row.status.as_str(),
        "queued" | "detecting" | "building" | "publishing" | "releasing"
    );
    let outcome = server::outcome(&ctx, &user, &access, &found, now).await?;
    Ok(Some(DeploymentView {
        outcome,
        updated: words::clock(now, now),
        stages: server::stages(&found, now),
        id: row.id.to_string(),
        project_name: row.project_name.clone(),
        project_slug: row.project_slug.clone(),
        environment: row.environment_name.clone(),
        status: row.status.clone(),
        happened: words::happened_line(&row.status, row.failure_kind.as_deref()),
        started_by: server::started_by(&row.trigger).to_owned(),
        repository: found.repository.clone(),
        branch: row.branch.clone(),
        commit: row.commit.clone(),
        message: row.message.clone(),
        framework: row.framework.clone(),
        image_digest: found.image_digest.clone(),
        revision: found.revision_version,
        failure: row
            .failure_reason
            .as_deref()
            .filter(|_| row.status == "failed")
            .and_then(|reason| words::short_cause(row.failure_kind.as_deref(), reason)),
        can_release_anyway: found.can_release_anyway
            && access.can(crate::backend::auth::rbac::Capability::EnvironmentDeploy),
        in_flight,
        lines,
    }))
}

/// A signed address for a build's live log on `relay`.
#[server(prefix = "/_fn", endpoint = "watch-build")]
pub async fn watch_build(workspace: String, id: String) -> Result<Option<String>, ServerFnError> {
    use crate::backend::{
        flows,
        services::log_streams::{self, StreamScope},
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Some(id) = server::uuid(&id) else {
        return Ok(None);
    };
    let key =
        log_streams::key_from_secret(&String::from_utf8_lossy(&flows::github_state_secret(&ctx)?))?;
    Ok(log_streams::open(
        &ctx.db,
        &key,
        &log_streams::relay_origin(),
        access.workspace.id,
        user.user_id,
        StreamScope::Build,
        id,
        chrono::Utc::now(),
    )
    .await?
    .ok()
    .map(|stream| stream.url))
}

/// A project's settings page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectSettingsView {
    pub name: String,
    pub slug: String,
    pub repository: Option<String>,
    pub environment_id: String,
    pub branch: String,
    pub root_directory: String,
    /// Empty when only starting is checked.
    pub release_check_path: String,
    pub can_change_build: bool,
    /// `None` when the viewer's role cannot see variable names.
    pub variables: Option<VariablesView>,
}

/// An environment's variables, as names: values are only ever revealed one at a time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct VariablesView {
    pub names: Vec<String>,
    /// "3 minutes ago", when anything has been set.
    pub updated: Option<String>,
    pub can_reveal: bool,
    pub can_write: bool,
    /// Those with another value that only release checks use.
    pub check_names: Vec<String>,
}

#[server(prefix = "/_fn", endpoint = "load-project-settings")]
pub async fn load_project_settings(
    workspace: String,
    project: String,
) -> Result<Option<ProjectSettingsView>, ServerFnError> {
    use crate::backend::{
        auth::rbac::Capability,
        flows,
        services::{check_values, projects, secrets},
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let ws = access.workspace.id;
    let Ok(found) = projects::detail(&ctx.db, ws, user.user_id, &project).await? else {
        return Ok(None);
    };
    let key = flows::secret_key(&ctx)?;
    let check_names = check_values::list(&ctx.db, &key, ws, user.user_id, found.environment_id)
        .await?
        .unwrap_or_default();
    let variables = secrets::list(&ctx.db, &key, ws, user.user_id, found.environment_id)
        .await?
        .ok()
        .map(|listing| VariablesView {
            names: listing.names,
            updated: listing
                .updated_at
                .map(|at| server::when(at, chrono::Utc::now())),
            can_reveal: access.can(Capability::SecretRead),
            can_write: access.can(Capability::SecretWrite),
            check_names,
        });
    Ok(Some(ProjectSettingsView {
        name: found.name,
        slug: found.slug,
        repository: found.repository,
        environment_id: found.environment_id.to_string(),
        branch: found.branch,
        root_directory: found.root_directory,
        release_check_path: found.release_check_path,
        can_change_build: access.can(Capability::EnvironmentDeploy),
        variables,
    }))
}

/// Saves the branch, folder and release check page the next deploy uses.
#[server(prefix = "/_fn", endpoint = "save-build-settings")]
pub async fn save_build_settings(
    workspace: String,
    environment_id: String,
    branch: String,
    root_directory: String,
    release_check_path: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{flows, services::environments::BuildSettings};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(server::gone());
    };
    let settings = BuildSettings::normalized(&branch, &root_directory, &release_check_path);
    Ok(
        match flows::update_build_settings(
            &ctx,
            access.workspace.id,
            &user,
            environment,
            settings,
            request,
        )
        .await?
        {
            Ok(true) => FormState::notice("Saved. It takes effect on the next deploy."),
            Ok(false) => FormState::notice("Nothing changed."),
            Err(refusal) => server::refused(refusal),
        },
    )
}

/// Adds a variable, or replaces the value of one that exists.
#[server(prefix = "/_fn", endpoint = "set-variable")]
pub async fn set_variable(
    workspace: String,
    environment_id: String,
    name: String,
    value: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::flows::{self, VariableChange};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(server::gone());
    };
    let name = name.trim().to_owned();
    let change = VariableChange::Set {
        name: name.clone(),
        value,
    };
    Ok(
        match flows::change_variable(
            &ctx,
            access.workspace.id,
            &user,
            environment,
            change,
            request,
        )
        .await?
        {
            Ok(_) => {
                FormState::notice(format!("Saved {name}. It takes effect on the next deploy."))
            }
            Err(refusal) => server::refused(refusal),
        },
    )
}

#[server(prefix = "/_fn", endpoint = "remove-variable")]
pub async fn remove_variable(
    workspace: String,
    environment_id: String,
    name: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::flows::{self, VariableChange};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(server::gone());
    };
    let change = VariableChange::Remove { name: name.clone() };
    Ok(
        match flows::change_variable(
            &ctx,
            access.workspace.id,
            &user,
            environment,
            change,
            request,
        )
        .await?
        {
            Ok(_) => FormState::notice(format!(
                "Removed {name}. It takes effect on the next deploy."
            )),
            Err(refusal) => server::refused(refusal),
        },
    )
}

/// Sets a value that only release checks use, or with `removing`, removes it.
#[server(prefix = "/_fn", endpoint = "change-check-value")]
pub async fn change_check_value(
    workspace: String,
    environment_id: String,
    name: String,
    value: String,
    removing: bool,
) -> Result<FormState, ServerFnError> {
    use crate::backend::flows;

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(server::gone());
    };
    let name = name.trim();
    let value = (!removing).then_some(value.as_str());
    Ok(
        match flows::change_check_value(
            &ctx,
            access.workspace.id,
            &user,
            environment,
            name,
            value,
            request,
        )
        .await?
        {
            Ok(()) if removing => FormState::notice(format!(
                "Removed. Release checks use the normal value of {name}, if it has one."
            )),
            Ok(()) => FormState::notice(format!("Saved. Release checks use this value of {name}.")),
            Err(refusal) => server::refused(refusal),
        },
    )
}

/// One variable's value, for someone allowed to read it. Audited by name.
#[server(prefix = "/_fn", endpoint = "reveal-variable")]
pub async fn reveal_variable(
    workspace: String,
    environment_id: String,
    name: String,
) -> Result<Option<String>, ServerFnError> {
    use crate::backend::{flows, services::secrets};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(None);
    };
    let key = flows::secret_key(&ctx)?;
    Ok(secrets::reveal(
        &ctx.db,
        &key,
        access.workspace.id,
        user.user_id,
        environment,
        &name,
        Some(request),
    )
    .await?
    .ok())
}

/// What to warn about the balance, again. The first time, it comes with the viewer.
#[server(prefix = "/_fn", endpoint = "load-balance")]
pub async fn load_balance(
    workspace: String,
) -> Result<Option<super::balance::BalanceState>, ServerFnError> {
    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    Ok(Some(server::balance(&ctx, &user, &access).await?))
}

/// The Billing page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BillingView {
    /// "₵12.40".
    pub balance: String,
    pub warning: super::balance::BalanceState,
    /// Nothing to spend, so nothing can run.
    pub empty: bool,
    /// Only owners top up.
    pub can_top_up: bool,
    /// No provider is configured at all.
    pub payments_off: bool,
    /// The sandbox provider: no money moves.
    pub sandbox: bool,
    /// `(value, label)`.
    pub channels: Vec<(String, String)>,
    /// `(when, what, amount with its sign, balance after)`.
    pub statement: Vec<(String, String, String, String)>,
    pub top_ups: Vec<TopUpLine>,
    /// The newest top-up, if it failed.
    pub failed: Option<super::balance::FailedTopUp>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopUpLine {
    pub reference: String,
    pub when: String,
    pub amount: String,
    pub channel: String,
    /// "waiting for payment", "added", "failed".
    pub status: String,
    pub pending: bool,
    pub failed: bool,
}

#[server(prefix = "/_fn", endpoint = "load-billing")]
pub async fn load_billing(workspace: String) -> Result<Option<BillingView>, ServerFnError> {
    use super::balance::words;
    use crate::backend::{
        auth::rbac::Capability,
        integrations::payments::{CHANNELS, Provider},
        services::billing,
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Ok(Some(wallet)) = billing::wallet(&ctx.db, access.workspace.id, user.user_id).await?
    else {
        return Ok(None);
    };
    let provider = Provider::from_env();
    let now = chrono::Utc::now();
    let channel_label = |value: &str| {
        CHANNELS
            .iter()
            .find(|(channel, _)| *channel == value)
            .map_or(value.to_owned(), |(_, label)| (*label).to_owned())
    };
    let signed = |pesewas: i64| {
        let amount = server::cedis(pesewas.abs() * 1_000_000);
        if pesewas < 0 {
            format!("−{amount}")
        } else {
            format!("+{amount}")
        }
    };
    Ok(Some(BillingView {
        balance: words::pesewas(wallet.balance.pesewas),
        warning: words::state(
            wallet.balance,
            &access.workspace.slug,
            access.can(Capability::BillingManage) && provider.is_some(),
        ),
        empty: wallet.balance.pesewas <= 0,
        can_top_up: access.can(Capability::BillingManage),
        payments_off: provider.is_none(),
        sandbox: provider.as_ref().is_some_and(Provider::is_sandbox),
        channels: CHANNELS
            .iter()
            .map(|(value, label)| ((*value).to_owned(), (*label).to_owned()))
            .collect(),
        statement: wallet
            .entries
            .iter()
            .map(|entry| {
                let what = match entry.kind.as_str() {
                    "topup" => "Top-up".to_owned(),
                    "usage_debit" => match (entry.period_start, entry.period_end) {
                        (Some(start), Some(end)) => format!(
                            "Usage, {} to {}",
                            start.format("%b %-d %H:%M"),
                            end.format("%H:%M")
                        ),
                        _ => "Usage".to_owned(),
                    },
                    "refund" => "Refund".to_owned(),
                    "reversal" => "Reversal".to_owned(),
                    _ => "Adjustment".to_owned(),
                };
                (
                    server::when(entry.created_at, now),
                    what,
                    signed(entry.amount_pesewas),
                    server::cedis(entry.balance_after_pesewas * 1_000_000),
                )
            })
            .collect(),
        top_ups: wallet
            .top_ups
            .iter()
            .map(|top_up| TopUpLine {
                reference: top_up.reference.clone(),
                when: server::when(top_up.created_at, now),
                amount: server::cedis(top_up.amount_pesewas * 1_000_000),
                channel: match &top_up.account_hint {
                    Some(hint) => format!("{} ending {hint}", channel_label(&top_up.channel)),
                    None => channel_label(&top_up.channel),
                },
                status: match top_up.status.as_str() {
                    "pending" => "waiting for payment".to_owned(),
                    "succeeded" => "added".to_owned(),
                    "failed" => words::failed_status(top_up.failure_reason.as_deref()).to_owned(),
                    other => other.to_owned(),
                },
                pending: top_up.status == "pending",
                failed: top_up.status == "failed",
            })
            .collect(),
        failed: wallet
            .top_ups
            .first()
            .filter(|newest| newest.status == "failed")
            .map(|newest| {
                words::failed(
                    newest.amount_pesewas,
                    (&channel_label(&newest.channel), &newest.channel),
                    newest.failure_reason.as_deref(),
                )
            }),
    }))
}

/// What starting a top-up came to: where to send the browser, or what is wrong.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopUpStart {
    pub go_to: Option<String>,
    pub state: FormState,
}

#[server(prefix = "/_fn", endpoint = "start-top-up")]
pub async fn start_top_up(
    workspace: String,
    amount: String,
    channel: String,
) -> Result<TopUpStart, ServerFnError> {
    use crate::backend::{
        flows::WorkspaceRefusal,
        integrations::payments::{Charge, Provider},
        services::billing,
    };

    let refused = |state: FormState| TopUpStart { go_to: None, state };
    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(refused(server::gone()));
    };
    let Some(provider) = Provider::from_env() else {
        return Ok(refused(FormState::form_problem(
            "Payments are not set up on this Ryokai yet.",
        )));
    };
    let amount = match billing::pesewas(&amount) {
        Ok(amount) => amount,
        Err(message) => {
            return Ok(refused(FormState {
                problems: vec![("amount".to_owned(), message.to_owned())],
                notice: None,
            }));
        }
    };
    let reference = match billing::begin_top_up(
        &ctx.db,
        access.workspace.id,
        user.user_id,
        provider.name(),
        amount,
        &channel,
        Some(request),
    )
    .await?
    {
        Ok(reference) => reference,
        Err(refusal) => return Ok(refused(server::refused(WorkspaceRefusal::Refused(refusal)))),
    };
    let return_url = format!(
        "{}/{}/billing",
        ctx.config.server.host.trim_end_matches('/'),
        access.workspace.slug
    );
    let charge = Charge {
        reference: &reference,
        amount_pesewas: amount,
        channel: &channel,
        email: &user.email,
        return_url: &return_url,
    };
    match provider.start(&charge).await {
        Ok(started) => Ok(TopUpStart {
            go_to: Some(started.authorization_url),
            state: FormState::default(),
        }),
        Err(message) => {
            billing::abandon_unstarted(&ctx.db, access.workspace.id, user.user_id, &reference)
                .await?;
            Ok(refused(FormState::form_problem(message)))
        }
    }
}

/// The sandbox's stand-in for paying on a phone: sends the delivery the provider
/// would, signed, through the real webhook, so the same checks and the same treasury
/// path run as for a real payment. Refused unless the sandbox is the provider.
#[server(prefix = "/_fn", endpoint = "settle-sandbox-top-up")]
pub async fn settle_sandbox_top_up(
    workspace: String,
    reference: String,
    approve: bool,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{integrations::payments::Provider, services::billing};

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(provider) = Provider::from_env().filter(Provider::is_sandbox) else {
        return Ok(FormState::form_problem(
            "Only the sandbox can be settled from here.",
        ));
    };
    let Ok(Some(wallet)) = billing::wallet(&ctx.db, access.workspace.id, user.user_id).await?
    else {
        return Ok(server::gone());
    };
    let Some(top_up) = wallet
        .top_ups
        .iter()
        .find(|top_up| top_up.reference == reference && top_up.status == "pending")
    else {
        return Ok(FormState::form_problem(
            "That payment is no longer waiting.",
        ));
    };
    let body = serde_json::to_vec(&serde_json::json!({
        "id": format!("sandbox-{}", sea_orm::prelude::Uuid::new_v4().simple()),
        "event": if approve { "charge.success" } else { "charge.failed" },
        "data": {
            "reference": reference,
            "status": if approve { "success" } else { "failed" },
            "amount": top_up.amount_pesewas,
            "fees": top_up.amount_pesewas * 195 / 10_000,
            "channel": top_up.channel,
            "account": "0240000000",
        }
    }))?;
    let Some(signature) = provider.sandbox_sign(&body) else {
        return Ok(FormState::form_problem(
            "The sandbox could not sign the payment.",
        ));
    };
    let webhook = format!(
        "{}/api/webhooks/payments",
        ctx.config.server.host.trim_end_matches('/')
    );
    let response = reqwest::Client::new()
        .post(webhook)
        .header("content-type", "application/json")
        .header(provider.signature_header(), signature)
        .body(body)
        .send()
        .await;
    Ok(match response {
        Ok(answer) if answer.status().is_success() => FormState::notice(if approve {
            "Payment approved. Your balance updates within seconds."
        } else {
            "Payment declined."
        }),
        _ => FormState::form_problem("The payment webhook did not accept the delivery."),
    })
}

/// The Usage page.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageView {
    /// "November 2026".
    pub month: String,
    /// "₵0.12".
    pub so_far: String,
    pub projected: String,
    /// Whether anything at all has been used this month.
    pub any: bool,
    pub resources: Vec<UsageLine>,
    pub projects: Vec<ProjectUsageLine>,
    /// "Nov 24", when the first usage this month was not at its start.
    pub first_used: Option<String>,
    /// What is charged for, as its name and the rule with its price.
    pub rates: Vec<(String, String)>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageLine {
    /// "Builds".
    pub label: String,
    /// "4 minutes".
    pub quantity: String,
    pub amount: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProjectUsageLine {
    pub slug: String,
    pub name: String,
    pub so_far: String,
    pub projected: String,
}

#[server(prefix = "/_fn", endpoint = "load-usage")]
pub async fn load_usage(workspace: String) -> Result<Option<UsageView>, ServerFnError> {
    use crate::backend::services::usage;

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    let Ok(month) = usage::this_month(&ctx.db, access.workspace.id, user.user_id, now).await?
    else {
        return Ok(None);
    };
    Ok(Some(UsageView {
        month: month.month_start.format("%B %Y").to_string(),
        so_far: server::cedis(month.so_far),
        projected: server::cedis(month.projected),
        any: !month.resources.is_empty(),
        resources: month
            .resources
            .iter()
            .map(|total| {
                let (label, unit) = server::resource_words(&total.resource);
                UsageLine {
                    label: label.to_owned(),
                    quantity: server::quantity(total.quantity, unit),
                    amount: server::cedis(total.micropesewas),
                }
            })
            .collect(),
        projects: month
            .projects
            .into_iter()
            .map(|project| ProjectUsageLine {
                slug: project.slug,
                name: project.name,
                so_far: server::cedis(project.so_far),
                projected: server::cedis(project.projected),
            })
            .collect(),
        first_used: month.first_used.map(|at| at.format("%b %-d").to_string()),
        rates: server::rates(),
    }))
}

/// One domain, with the records its owner adds at their registrar.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainLine {
    pub id: String,
    pub hostname: String,
    /// "verified", "checking DNS", "not found", plus the certificate: what a person
    /// reads in the badge.
    pub status: String,
    pub certificate: String,
    pub primary: bool,
    pub verified: bool,
    pub failure: Option<String>,
    /// "checked 2 minutes ago".
    pub checked: Option<String>,
    /// The records to add, as `(type, name, value)`.
    pub records: Vec<(String, String, String)>,
    /// Set on the workspace list: `(slug, name)`.
    pub project: Option<(String, String)>,
}

impl DomainLine {
    /// Still waiting on DNS or a certificate, so the page keeps checking.
    #[must_use]
    pub fn settling(&self) -> bool {
        !self.verified || self.certificate == "issuing" || self.certificate == "none"
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DomainsView {
    pub environment_id: String,
    /// The platform address the domain points at.
    pub target: Option<String>,
    pub domains: Vec<DomainLine>,
    pub can_change: bool,
}

#[server(prefix = "/_fn", endpoint = "load-domains")]
pub async fn load_domains(
    workspace: String,
    project: String,
) -> Result<Option<DomainsView>, ServerFnError> {
    use crate::backend::{
        auth::rbac::Capability,
        services::{domains, projects},
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let ws = access.workspace.id;
    let Ok(found) = projects::detail(&ctx.db, ws, user.user_id, &project).await? else {
        return Ok(None);
    };
    let Ok(rows) = domains::list(&ctx.db, ws, user.user_id, found.environment_id).await? else {
        return Ok(None);
    };
    let target = found.public_url.as_deref().map(|url| {
        url.trim_start_matches("https://")
            .split(':')
            .next()
            .unwrap_or_default()
            .to_owned()
    });
    let now = chrono::Utc::now();
    Ok(Some(DomainsView {
        environment_id: found.environment_id.to_string(),
        domains: rows
            .iter()
            .map(|row| server::domain_line(row, target.as_deref(), None, now))
            .collect(),
        target,
        can_change: access.can(Capability::EnvironmentCreate),
    }))
}

#[server(prefix = "/_fn", endpoint = "load-workspace-domains")]
pub async fn load_workspace_domains(
    workspace: String,
) -> Result<Option<Vec<DomainLine>>, ServerFnError> {
    use crate::backend::services::domains;

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Ok(rows) = domains::list_workspace(&ctx.db, access.workspace.id, user.user_id).await?
    else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    Ok(Some(
        rows.iter()
            .map(|(slug, name, row)| {
                server::domain_line(row, None, Some((slug.clone(), name.clone())), now)
            })
            .collect(),
    ))
}

#[server(prefix = "/_fn", endpoint = "add-domain")]
pub async fn add_domain(
    workspace: String,
    environment_id: String,
    hostname: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{flows::WorkspaceRefusal, services::domains};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(server::gone());
    };
    Ok(
        match domains::add(
            &ctx.db,
            access.workspace.id,
            user.user_id,
            environment,
            &hostname,
            Some(request),
        )
        .await?
        {
            Ok(hostname) => FormState::notice(format!(
                "Added {hostname}. Add the records below at your registrar; it is served once the TXT record is found."
            )),
            Err(refused) => server::refused(WorkspaceRefusal::Refused(refused)),
        },
    )
}

#[server(prefix = "/_fn", endpoint = "remove-domain")]
pub async fn remove_domain(
    workspace: String,
    environment_id: String,
    domain_id: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{flows::WorkspaceRefusal, services::domains};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let (Some(environment), Some(domain)) =
        (server::uuid(&environment_id), server::uuid(&domain_id))
    else {
        return Ok(server::gone());
    };
    Ok(
        match domains::remove(
            &ctx.db,
            access.workspace.id,
            user.user_id,
            environment,
            domain,
            Some(request),
        )
        .await?
        {
            Ok(hostname) => FormState::notice(format!(
                "Removed {hostname}. It stops being served within a minute."
            )),
            Err(refused) => server::refused(WorkspaceRefusal::Refused(refused)),
        },
    )
}

#[server(prefix = "/_fn", endpoint = "make-domain-primary")]
pub async fn make_domain_primary(
    workspace: String,
    environment_id: String,
    domain_id: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{flows::WorkspaceRefusal, services::domains};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let (Some(environment), Some(domain)) =
        (server::uuid(&environment_id), server::uuid(&domain_id))
    else {
        return Ok(server::gone());
    };
    Ok(
        match domains::make_primary(
            &ctx.db,
            access.workspace.id,
            user.user_id,
            environment,
            domain,
            Some(request),
        )
        .await?
        {
            Ok(hostname) => FormState::notice(format!(
                "{hostname} is now the primary domain. This project's other domains redirect to it; its Ryokai address keeps working."
            )),
            Err(refused) => server::refused(WorkspaceRefusal::Refused(refused)),
        },
    )
}

/// One managed database or cache, as the console shows it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseLine {
    pub id: String,
    pub name: String,
    /// "PostgreSQL" or "Valkey".
    pub engine: String,
    /// `requested`, `provisioning`, `available`, `failed`, …
    pub status: String,
    /// The variable the app reads its connection string from.
    pub variable: String,
    /// For a cache, the variable holding its key prefix.
    pub prefix_variable: Option<String>,
    pub failure: Option<String>,
    /// "3 minutes ago".
    pub added: String,
    /// Set on the workspace list: the project it belongs to, as `(slug, name)`.
    pub project: Option<(String, String)>,
}

impl DatabaseLine {
    /// Still being set up, so the page keeps checking.
    #[must_use]
    pub fn settling(&self) -> bool {
        matches!(self.status.as_str(), "requested" | "provisioning")
    }
}

/// A project's Databases tab.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabasesView {
    pub environment_id: String,
    pub databases: Vec<DatabaseLine>,
    pub can_add: bool,
    pub can_remove: bool,
    /// What a new one of each costs: "₵1.00 a day, about ₵30.00 for 30 days".
    pub postgres_price: String,
    pub valkey_price: String,
}

#[server(prefix = "/_fn", endpoint = "load-databases")]
pub async fn load_databases(
    workspace: String,
    project: String,
) -> Result<Option<DatabasesView>, ServerFnError> {
    use crate::backend::{
        auth::rbac::Capability,
        services::{datastores, projects},
    };

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let ws = access.workspace.id;
    let Ok(found) = projects::detail(&ctx.db, ws, user.user_id, &project).await? else {
        return Ok(None);
    };
    let Ok(rows) = datastores::list(&ctx.db, ws, user.user_id, found.environment_id).await? else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    Ok(Some(DatabasesView {
        environment_id: found.environment_id.to_string(),
        databases: rows
            .iter()
            .map(|row| server::database_line(row, None, now))
            .collect(),
        can_add: access.can(Capability::EnvironmentCreate),
        can_remove: access.can(Capability::EnvironmentDelete),
        postgres_price: server::datastore_price("postgres"),
        valkey_price: server::datastore_price("valkey"),
    }))
}

#[server(prefix = "/_fn", endpoint = "load-workspace-databases")]
pub async fn load_workspace_databases(
    workspace: String,
) -> Result<Option<Vec<DatabaseLine>>, ServerFnError> {
    use crate::backend::services::datastores;

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Ok(rows) = datastores::list_workspace(&ctx.db, access.workspace.id, user.user_id).await?
    else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    Ok(Some(
        rows.iter()
            .map(|(slug, name, row)| {
                server::database_line(row, Some((slug.clone(), name.clone())), now)
            })
            .collect(),
    ))
}

/// A database's backups and restores, loaded when its panel is opened.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecoveryView {
    /// "Nov 24, 14:05 GMT", or `None` before the first backup.
    pub earliest: Option<String>,
    /// For the time picker: `YYYY-MM-DDTHH:MM`, in UTC (Accra's time).
    pub earliest_input: Option<String>,
    pub now_input: String,
    /// `(completed, size)`.
    pub backups: Vec<(String, String)>,
    /// `(restored into, to the moment, status)`.
    pub restores: Vec<(String, String, String)>,
    /// What the new database a restore adds would cost.
    pub price: String,
}

#[server(prefix = "/_fn", endpoint = "load-recovery")]
pub async fn load_recovery(
    workspace: String,
    database_id: String,
) -> Result<Option<RecoveryView>, ServerFnError> {
    use crate::backend::services::datastores;

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Some(database) = server::uuid(&database_id) else {
        return Ok(None);
    };
    let Ok(found) =
        datastores::recovery(&ctx.db, access.workspace.id, user.user_id, database).await?
    else {
        return Ok(None);
    };
    let moment =
        |at: chrono::DateTime<chrono::FixedOffset>| at.format("%b %-d, %H:%M GMT").to_string();
    let input = |at: chrono::DateTime<chrono::Utc>| at.format("%Y-%m-%dT%H:%M").to_string();
    Ok(Some(RecoveryView {
        earliest: found.earliest.map(moment),
        earliest_input: found
            .earliest
            // The picker is to the minute; the first whole minute after the backup.
            .map(|at| input(at.to_utc() + chrono::Duration::minutes(1))),
        now_input: input(chrono::Utc::now()),
        backups: found
            .backups
            .iter()
            .map(|backup| {
                (
                    moment(backup.completed_at),
                    server::bytes(backup.size_bytes),
                )
            })
            .collect(),
        restores: found
            .restores
            .iter()
            .map(|restore| {
                let status = match (&restore.completed_at, &restore.failure_reason) {
                    (Some(_), _) => "restored".to_owned(),
                    (None, Some(reason)) => format!("failed: {reason}"),
                    (None, None) => "restoring".to_owned(),
                };
                (
                    restore.target_name.clone(),
                    moment(restore.recovery_target),
                    status,
                )
            })
            .collect(),
        price: server::datastore_price("postgres"),
    }))
}

#[server(prefix = "/_fn", endpoint = "restore-database")]
pub async fn restore_database(
    workspace: String,
    environment_id: String,
    database_id: String,
    at: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{flows::WorkspaceRefusal, services::datastores};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let (Some(environment), Some(database)) =
        (server::uuid(&environment_id), server::uuid(&database_id))
    else {
        return Ok(server::gone());
    };
    // The picker sends local time without a zone; the page says it is GMT, which is
    // Accra's time and UTC.
    let Ok(moment) = chrono::NaiveDateTime::parse_from_str(at.trim(), "%Y-%m-%dT%H:%M") else {
        return Ok(FormState {
            problems: vec![("at".to_owned(), "Choose a date and time.".to_owned())],
            notice: None,
        });
    };
    let moment = moment.and_utc();
    Ok(
        match datastores::restore(
            &ctx.db,
            access.workspace.id,
            user.user_id,
            environment,
            database,
            moment,
            Some(request),
        )
        .await?
        {
            Ok(name) => FormState::notice(format!(
                "Restoring into a new database, {name}. Your current database is not touched. This takes a few minutes; it appears below when ready."
            )),
            Err(refused) => server::refused(WorkspaceRefusal::Refused(refused)),
        },
    )
}

#[server(prefix = "/_fn", endpoint = "add-database")]
pub async fn add_database(
    workspace: String,
    environment_id: String,
    name: String,
    engine: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{flows::WorkspaceRefusal, services::datastores};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let Some(environment) = server::uuid(&environment_id) else {
        return Ok(server::gone());
    };
    let name = name.trim().to_owned();
    Ok(
        match datastores::create(
            &ctx.db,
            access.workspace.id,
            user.user_id,
            environment,
            &name,
            &engine,
            Some(request),
        )
        .await?
        {
            Ok(_) => FormState::notice(format!(
                "Setting up {name}. It is ready in a few seconds, and your site restarts with {} set.",
                datastores::variable_name(&name, &engine)
            )),
            Err(refused) => server::refused(WorkspaceRefusal::Refused(refused)),
        },
    )
}

#[server(prefix = "/_fn", endpoint = "remove-database")]
pub async fn remove_database(
    workspace: String,
    environment_id: String,
    database_id: String,
) -> Result<FormState, ServerFnError> {
    use crate::backend::{flows::WorkspaceRefusal, services::datastores};

    let (ctx, request) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(server::gone());
    };
    let (Some(environment), Some(database)) =
        (server::uuid(&environment_id), server::uuid(&database_id))
    else {
        return Ok(server::gone());
    };
    Ok(
        match datastores::remove(
            &ctx.db,
            access.workspace.id,
            user.user_id,
            environment,
            database,
            Some(request),
        )
        .await?
        {
            Ok(()) => FormState::notice(
                "Removed. Its data is deleted, and your site restarts without it.",
            ),
            Err(refused) => server::refused(WorkspaceRefusal::Refused(refused)),
        },
    )
}

/// The workspace's home.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OverviewView {
    /// "Good morning, Jhay", in Accra time.
    pub greeting: String,
    pub states: super::app_state::AppStates,
    /// The getting-started steps, each with whether it is done. Empty once all are.
    pub checklist: Vec<ChecklistStep>,
    pub recent: Vec<DeploymentListRow>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChecklistStep {
    pub label: String,
    pub done: bool,
    /// Not everyone needs it, so it does not count and does not keep the list open.
    pub optional: bool,
    pub href: String,
}

#[server(prefix = "/_fn", endpoint = "load-overview")]
pub async fn load_overview(workspace: String) -> Result<Option<OverviewView>, ServerFnError> {
    use chrono::Timelike as _;

    use crate::backend::services::{deployments, overview};

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Some(states) = server::app_states(&workspace).await? else {
        return Ok(None);
    };
    let ws = access.workspace.id;
    let Ok(summary) = overview::summary(&ctx.db, ws, user.user_id).await? else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    let recent = deployments::list(&ctx.db, ws, user.user_id, None, None)
        .await?
        .map(|page| page.rows)
        .unwrap_or_default()
        .into_iter()
        .take(5)
        .map(|row| server::deployment_line(row, now))
        .collect();
    let slug = access.workspace.slug.clone();

    // Ghana keeps UTC all year, so the server's clock is Accra's.
    let part = match now.hour() {
        5..=11 => "Good morning",
        12..=16 => "Good afternoon",
        _ => "Good evening",
    };
    let first_name = user
        .name
        .split_whitespace()
        .next()
        .unwrap_or_default()
        .to_owned();
    let greeting = if first_name.is_empty() {
        format!("{part}.")
    } else {
        format!("{part}, {first_name}.")
    };

    let steps = [
        (
            "Connect GitHub",
            summary.github_connected,
            false,
            format!("/{slug}/new?source=github"),
        ),
        (
            "Put a project online",
            summary.has_gone_live,
            false,
            format!("/{slug}/new"),
        ),
        (
            "Add an environment variable",
            summary.has_variable,
            true,
            format!("/{slug}/projects"),
        ),
        (
            "Invite a teammate",
            summary.has_teammate,
            true,
            format!("/{slug}/team"),
        ),
    ];
    let checklist = if steps
        .iter()
        .all(|(_, done, optional, _)| *done || *optional)
    {
        Vec::new()
    } else {
        steps
            .into_iter()
            .map(|(label, done, optional, href)| ChecklistStep {
                label: label.to_owned(),
                done,
                optional,
                href,
            })
            .collect()
    };

    Ok(Some(OverviewView {
        greeting,
        states,
        checklist,
        recent,
    }))
}

/// Every app's state, for a page that is already open.
#[server(prefix = "/_fn", endpoint = "load-app-states")]
pub async fn load_app_states(
    workspace: String,
) -> Result<Option<super::app_state::AppStates>, ServerFnError> {
    server::app_states(&workspace).await
}

/// One app's state, and when it is from, for a page that is already open.
#[server(prefix = "/_fn", endpoint = "load-app-state")]
pub async fn load_one_app_state(
    workspace: String,
    project: String,
) -> Result<Option<(super::app_state::AppState, String)>, ServerFnError> {
    server::app_state(&workspace, &project).await
}

/// What a failed deployment means now, and when that is from, for a page that is already
/// open. Apart from the rest of the deployment, whose log can be long.
#[server(prefix = "/_fn", endpoint = "load-outcome")]
pub async fn load_outcome(
    workspace: String,
    id: String,
) -> Result<Option<(super::app_state::Outcome, String)>, ServerFnError> {
    use super::app_state::words;
    use crate::backend::services::deployments;

    let (ctx, _) = crate::ui::auth::actions::server::context()?;
    let Some((user, access)) = server::viewer_in(&workspace).await? else {
        return Ok(None);
    };
    let Some(id) = server::uuid(&id) else {
        return Ok(None);
    };
    let Ok(found) = deployments::detail(&ctx.db, access.workspace.id, user.user_id, id).await?
    else {
        return Ok(None);
    };
    let now = chrono::Utc::now();
    Ok(server::outcome(&ctx, &user, &access, &found, now)
        .await?
        .map(|outcome| (outcome, words::clock(now, now))))
}

#[cfg(feature = "ssr")]
pub(crate) mod server {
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

    /// Micropesewas as cedis for a person: "₵12.40", "₵0.03", or "under ₵0.01" for
    /// an amount that is real but rounds to nothing.
    pub(in crate::ui::console) fn cedis(micropesewas: i64) -> String {
        if micropesewas < 0 {
            return format!("−{}", cedis(micropesewas.saturating_neg()));
        }
        // 100 pesewas to the cedi, a million micropesewas to the pesewa.
        let hundredths = (micropesewas + 500_000) / 1_000_000;
        if micropesewas > 0 && hundredths == 0 {
            return "under ₵0.01".to_owned();
        }
        let whole = hundredths / 100;
        let part = hundredths % 100;
        let mut grouped = String::new();
        for (index, digit) in whole.to_string().chars().rev().enumerate() {
            if index > 0 && index % 3 == 0 {
                grouped.push(',');
            }
            grouped.push(digit);
        }
        let grouped: String = grouped.chars().rev().collect();
        format!("₵{grouped}.{part:02}")
    }

    /// What is charged for and what it costs, from the price list the meter charges by.
    /// Anything the meter does not charge for is left out.
    pub(super) fn rates() -> Vec<(String, String)> {
        use crate::backend::services::prices;

        const MONTH: i64 = 60 * 24 * 30;
        let compute = prices::compute_minute().map(|(least, most)| {
            (
                "Compute",
                format!(
                    "From about {} to {} for 30 days, depending on size. Charged while your apps and previews run. Not charged for the copies that check a release, or while an app is asleep or paused. Static sites use none.",
                    cedis(least * MONTH),
                    cedis(most * MONTH),
                ),
            )
        });
        let builds = prices::build_minute().map(|minute| {
            (
                "Builds",
                format!("{} a minute, including builds that fail.", cedis(minute)),
            )
        });
        let databases = prices::datastore_minute("postgres").map(|_| {
            (
                "Databases",
                format!(
                    "PostgreSQL: {}. Valkey: {}. Each is charged from when it is ready until you remove it, even while your app is asleep or paused.",
                    datastore_price("postgres"),
                    datastore_price("valkey"),
                ),
            )
        });
        [compute, builds, databases]
            .into_iter()
            .flatten()
            .map(|(name, rule)| (name.to_owned(), rule))
            .collect()
    }

    /// What a new database or cache costs, from the price list the meter charges by.
    pub(super) fn datastore_price(engine: &str) -> String {
        crate::backend::services::prices::datastore_minute(engine).map_or_else(
            || "Price not available".to_owned(),
            |minute| {
                let day = minute * 60 * 24;
                format!(
                    "{} a day, about {} for 30 days",
                    cedis(day),
                    cedis(day * 30)
                )
            },
        )
    }

    /// "4.2 MB".
    pub(super) fn bytes(count: i64) -> String {
        let count = count.max(0) as f64;
        match count {
            n if n >= 1e9 => format!("{:.1} GB", n / 1e9),
            n if n >= 1e6 => format!("{:.1} MB", n / 1e6),
            n if n >= 1e3 => format!("{:.0} KB", n / 1e3),
            n => format!("{n:.0} bytes"),
        }
    }

    /// A resource's name on the page, and the unit its quantity is counted in.
    pub(super) fn resource_words(resource: &str) -> (&'static str, &'static str) {
        match resource {
            "process_compute" => ("Compute", "minute"),
            "reserved_capacity" => ("Always-on capacity", "minute"),
            "build_minutes" => ("Builds", "minute"),
            "managed_database" => ("Databases", "minute"),
            "managed_cache" => ("Caches", "minute"),
            "persistent_volume" => ("Storage", "GB-minute"),
            _ => ("Other", "unit"),
        }
    }

    /// "1 minute", "4 minutes", "2.5 hours", "3 days".
    pub(super) fn quantity(count: i64, unit: &str) -> String {
        if unit != "minute" {
            return format!("{count} {unit}s");
        }
        match count {
            1 => "1 minute".to_owned(),
            0..120 => format!("{count} minutes"),
            120..2880 => format!("{:.1} hours", count as f64 / 60.0).replace(".0 ", " "),
            _ => format!("{:.1} days", count as f64 / 1440.0).replace(".0 ", " "),
        }
    }

    pub(super) fn domain_line(
        row: &crate::backend::services::domains::Domain,
        target: Option<&str>,
        project: Option<(String, String)>,
        now: chrono::DateTime<chrono::Utc>,
    ) -> super::DomainLine {
        use crate::backend::services::domains::{CHALLENGE_LABEL, is_apex};

        let verified = row.verification == "verified";
        let status = match (row.verification.as_str(), row.certificate.as_str()) {
            ("verified", "issued") => "live",
            ("verified", "failed") => "certificate failed",
            ("verified", _) => "issuing certificate",
            ("failed", _) => "not found",
            _ => "checking DNS",
        };
        let mut records = vec![(
            "TXT".to_owned(),
            format!("{CHALLENGE_LABEL}.{}", row.hostname),
            row.token.clone(),
        )];
        if let Some(target) = target {
            let address = std::env::var("RYOKAI_INGRESS_ADDRESS")
                .ok()
                .filter(|value| !value.trim().is_empty());
            if is_apex(&row.hostname) {
                // An apex cannot be a CNAME. ALIAS and ANAME do the same job where
                // the registrar offers them; an A record works everywhere.
                records.push((
                    "ALIAS or ANAME".to_owned(),
                    row.hostname.clone(),
                    target.to_owned(),
                ));
                if let Some(address) = address {
                    records.push((
                        "A (if there is no ALIAS)".to_owned(),
                        row.hostname.clone(),
                        address,
                    ));
                }
            } else {
                records.push(("CNAME".to_owned(), row.hostname.clone(), target.to_owned()));
            }
        }
        super::DomainLine {
            id: row.id.to_string(),
            hostname: row.hostname.clone(),
            status: status.to_owned(),
            certificate: row.certificate.clone(),
            primary: row.primary,
            verified,
            failure: row.failure_reason.clone(),
            checked: row
                .last_checked_at
                .map(|at| format!("checked {}", when(at, now))),
            records,
            project,
        }
    }

    pub(super) fn database_line(
        row: &crate::backend::services::datastores::Datastore,
        project: Option<(String, String)>,
        now: chrono::DateTime<chrono::Utc>,
    ) -> super::DatabaseLine {
        super::DatabaseLine {
            id: row.id.to_string(),
            name: row.name.clone(),
            engine: if row.engine == "valkey" {
                "Valkey".to_owned()
            } else {
                "PostgreSQL".to_owned()
            },
            status: row.status.clone(),
            variable: row.variable(),
            prefix_variable: row.prefix_variable(),
            failure: row.failure_reason.clone(),
            added: when(row.created_at, now),
            project,
        }
    }

    /// One audit entry, phrased for the page.
    pub(super) fn audit_line(
        entry: &crate::backend::services::audit::AuditRow,
    ) -> super::AuditLine {
        super::AuditLine {
            when: entry
                .created_at
                .naive_utc()
                .format("%Y-%m-%d %H:%M")
                .to_string(),
            actor: match (&entry.actor_name, &entry.actor_email) {
                (Some(name), Some(email)) => format!("{name} ({email})"),
                (_, Some(email)) => email.clone(),
                _ => "Ryokai".to_owned(),
            },
            action: entry.action.clone(),
            subject: entry.subject_type.clone(),
            change: change(entry.before.as_ref(), entry.after.as_ref()),
        }
    }

    /// `name: Mine → Northstar, role: engineer`, from an entry's before and after.
    fn change(before: Option<&serde_json::Value>, after: Option<&serde_json::Value>) -> String {
        use serde_json::Value;

        let empty = serde_json::Map::new();
        let as_map = |value: Option<&Value>| match value {
            Some(Value::Object(map)) => map.clone(),
            _ => empty.clone(),
        };
        let (before, after) = (as_map(before), as_map(after));
        let show = |value: &Value| match value {
            Value::String(text) => text.clone(),
            other => other.to_string(),
        };

        let mut keys: Vec<&String> = before.keys().chain(after.keys()).collect();
        keys.sort();
        keys.dedup();
        keys.into_iter()
            .filter_map(|key| match (before.get(key), after.get(key)) {
                (Some(was), Some(now)) if was == now => None,
                (Some(was), Some(now)) => Some(format!("{key}: {} → {}", show(was), show(now))),
                (None, Some(now)) => Some(format!("{key}: {}", show(now))),
                (Some(was), None) => Some(format!("{key}: {}", show(was))),
                (None, None) => None,
            })
            .collect::<Vec<_>>()
            .join(", ")
    }

    /// What a GitHub refusal means for the person looking at the page.
    pub(super) fn github_message(problem: crate::backend::services::GithubProblem) -> &'static str {
        use crate::backend::services::GithubProblem;

        match problem {
            GithubProblem::NotConfigured => {
                "GitHub is not set up for this Ryokai yet, so repositories cannot be connected."
            }
            GithubProblem::Unavailable => "GitHub could not be reached. Try again in a moment.",
            GithubProblem::BadState => {
                "That installation link was not issued for this workspace, or it has expired. Start again from the New project page."
            }
            GithubProblem::CodeRejected => {
                "GitHub did not accept that sign-in. Start again from the New project page."
            }
            GithubProblem::NotVisible => {
                "Your GitHub account cannot see that installation or repository, so it was not connected."
            }
        }
    }

    /// A deployment as a list shows it.
    pub(super) fn deployment_line(
        row: crate::backend::services::deployments::DeploymentRow,
        now: chrono::DateTime<chrono::Utc>,
    ) -> super::DeploymentListRow {
        use crate::ui::console::app_state::words;

        super::DeploymentListRow {
            id: row.id.to_string(),
            project: row.project_name,
            environment: row.environment_name,
            source: source(&row.branch, &row.commit),
            happened: words::happened_line(&row.status, row.failure_kind.as_deref()),
            message: row.message,
            started_by: started_by(&row.trigger).to_owned(),
            when: when(row.queued_at, now),
            day: day(row.queued_at, now),
            time: row
                .queued_at
                .with_timezone(&chrono::Utc)
                .format("%H:%M")
                .to_string(),
            failure: row
                .failure_reason
                .filter(|_| row.status == "failed")
                .and_then(|reason| words::short_cause(row.failure_kind.as_deref(), &reason)),
        }
    }

    /// What started a deployment. A rollback is not always a person's: Ryokai can return
    /// to earlier code. Nor does it always go back.
    pub(super) fn started_by(trigger: &str) -> &'static str {
        match trigger {
            "push" => "Pushed",
            "rollback" => "Version change",
            _ => "Deployed by hand",
        }
    }

    /// "Today", "Yesterday", or the date, in Accra (which keeps UTC).
    pub(super) fn day(
        at: chrono::DateTime<chrono::FixedOffset>,
        now: chrono::DateTime<chrono::Utc>,
    ) -> String {
        let date = at.with_timezone(&chrono::Utc).date_naive();
        let today = now.date_naive();
        if date == today {
            "Today".to_owned()
        } else if Some(date) == today.pred_opt() {
            "Yesterday".to_owned()
        } else if date.format("%Y").to_string() == today.format("%Y").to_string() {
            date.format("%a %-d %b").to_string()
        } else {
            date.format("%a %-d %b %Y").to_string()
        }
    }

    /// A project as a card shows it.
    pub(super) fn project_line(
        workspace: &str,
        project: crate::backend::services::projects::ProjectSummary,
        state: Option<crate::ui::console::app_state::AppState>,
        storage: bool,
    ) -> super::ProjectLine {
        super::ProjectLine {
            picture: project
                .preview_id
                .filter(|_| storage)
                .map(|id| format!("/{workspace}/projects/{}/preview.webp?v={id}", project.slug)),
            state,
            address: project
                .hostname
                .map(|host| crate::backend::services::projects::site_address(&host)),
            repository: project.repository,
            branch: project.branch,
            name: project.name,
            slug: project.slug,
        }
    }

    pub(super) fn environment_status(status: &str, has_address: bool) -> String {
        match status {
            "running" => "live",
            "sleeping" => "sleeping",
            "failed" => "failed",
            "deploying" => "releasing",
            "suspended" => "suspended",
            _ if !has_address => "not deployed yet",
            other => other,
        }
        .to_owned()
    }

    /// "just now", "5 minutes ago", "3 hours ago", "yesterday", "Nov 22",
    /// "Nov 22, 2025".
    /// What the viewer may use of what a page offers to do about an app.
    pub(super) fn can(access: &WorkspaceAccess) -> crate::ui::console::app_state::words::Can {
        use crate::backend::auth::rbac::Capability;
        crate::ui::console::app_state::words::Can {
            deploy: access.can(Capability::EnvironmentDeploy),
            see_billing: access.can(Capability::BillingView),
        }
    }

    /// What a deployment means, if it failed and is of a project's production
    /// environment.
    pub(super) async fn outcome(
        ctx: &loco_rs::app::AppContext,
        user: &CurrentUser,
        access: &WorkspaceAccess,
        found: &crate::backend::services::deployments::DeploymentDetail,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Result<Option<crate::ui::console::app_state::Outcome>, ServerFnError> {
        use crate::{backend::services::health, ui::console::app_state::words};

        let row = &found.row;
        if row.status != "failed" {
            return Ok(None);
        }
        let ws = &access.workspace;
        let failed = words::Failed {
            id: row.id.to_string(),
            kind: row.failure_kind.as_deref(),
            reason: row.failure_reason.as_deref().unwrap_or_default(),
            is_rollback: row.trigger == "rollback",
            can_release_anyway: found.can_release_anyway,
        };
        if found.is_preview {
            return Ok(Some(words::preview_outcome(
                &failed,
                &row.project_slug,
                &ws.slug,
                can(access),
            )));
        }
        Ok(
            health::list(&ctx.db, ws.id, user.user_id, Some(&row.project_slug))
                .await?
                .unwrap_or_default()
                .into_iter()
                .find(|app| app.environment_id == row.environment_id)
                .map(|app| words::outcome(&failed, &app, &ws.slug, can(access), now)),
        )
    }

    /// What to warn the viewer about their balance.
    pub(crate) async fn balance(
        ctx: &loco_rs::app::AppContext,
        user: &CurrentUser,
        access: &WorkspaceAccess,
    ) -> Result<crate::ui::console::balance::BalanceState, ServerFnError> {
        use crate::{
            backend::{
                auth::rbac::Capability, integrations::payments::Provider, services::billing,
            },
            ui::console::balance::words,
        };

        let workspace = &access.workspace;
        let can_top_up = access.can(Capability::BillingManage) && Provider::from_env().is_some();
        Ok(billing::balance(&ctx.db, workspace.id, user.user_id)
            .await?
            .map(|balance| words::state(balance, &workspace.slug, can_top_up))
            .unwrap_or_default())
    }

    pub(super) async fn app_states(
        workspace: &str,
    ) -> Result<Option<crate::ui::console::app_state::AppStates>, ServerFnError> {
        use crate::{backend::services::health, ui::console::app_state::words};

        let (ctx, _) = crate::ui::auth::actions::server::context()?;
        let Some((user, access)) = viewer_in(workspace).await? else {
            return Ok(None);
        };
        let ws = &access.workspace;
        Ok(health::list(&ctx.db, ws.id, user.user_id, None)
            .await?
            .ok()
            .map(|all| words::apps(&all, &ws.slug, can(&access), chrono::Utc::now())))
    }

    pub(super) async fn app_state(
        workspace: &str,
        project: &str,
    ) -> Result<Option<(crate::ui::console::app_state::AppState, String)>, ServerFnError> {
        use crate::{backend::services::health, ui::console::app_state::words};

        let (ctx, _) = crate::ui::auth::actions::server::context()?;
        let Some((user, access)) = viewer_in(workspace).await? else {
            return Ok(None);
        };
        let ws = &access.workspace;
        let now = chrono::Utc::now();
        Ok(health::list(&ctx.db, ws.id, user.user_id, Some(project))
            .await?
            .ok()
            .and_then(|all| all.into_iter().next())
            .map(|app| {
                (
                    words::app(&app, &ws.slug, can(&access), now),
                    words::clock(now, now),
                )
            }))
    }

    pub(in crate::ui::console) fn when(
        at: chrono::DateTime<chrono::FixedOffset>,
        now: chrono::DateTime<chrono::Utc>,
    ) -> String {
        let seconds = (now - at.with_timezone(&chrono::Utc)).num_seconds().max(0);
        let plural = |n: i64, unit: &str| {
            if n == 1 {
                format!("1 {unit} ago")
            } else {
                format!("{n} {unit}s ago")
            }
        };
        match seconds {
            0..60 => "just now".to_owned(),
            60..3600 => plural(seconds / 60, "minute"),
            3600..86_400 => plural(seconds / 3600, "hour"),
            86_400..172_800 => "yesterday".to_owned(),
            _ if at.format("%Y").to_string() == now.format("%Y").to_string() => {
                at.format("%b %-d").to_string()
            }
            _ => at.format("%b %-d, %Y").to_string(),
        }
    }

    /// `main · 4b1df28`, or just the branch before the commit is known.
    pub(super) fn source(branch: &str, commit: &str) -> String {
        if commit.is_empty() {
            branch.to_owned()
        } else {
            format!("{branch} · {}", &commit[..commit.len().min(7)])
        }
    }

    /// The way from queued to live, with where this deployment is on it.
    pub(super) fn stages(
        found: &crate::backend::services::deployments::DeploymentDetail,
        now: chrono::DateTime<chrono::Utc>,
    ) -> Vec<super::Stage> {
        const ORDER: [&str; 6] = [
            "queued",
            "detecting",
            "building",
            "publishing",
            "releasing",
            "live",
        ];
        let row = &found.row;
        // A superseded deployment went all the way; its timeline is a live one's.
        let status = if row.status == "superseded" {
            "live"
        } else {
            row.status.as_str()
        };
        let at = |time: Option<chrono::DateTime<chrono::FixedOffset>>| time.map(|t| when(t, now));
        let times = [
            Some(row.queued_at),
            found.started_at,
            found.build_started_at,
            found.build_finished_at,
            None,
            if status == "live" {
                row.finished_at
            } else {
                None
            },
        ];
        // How far it got. A failure's is recorded, never worked out from the times:
        // those cannot tell them apart. One whose is not known is not shown at all.
        let reached = match status {
            "failed" => match found.row.failure_kind.as_deref() {
                Some("detecting") => 1,
                Some("building") => 2,
                Some("publishing") => 3,
                Some("copying" | "copy_refused" | "checking" | "previous" | "starting") => 4,
                _ => return Vec::new(),
            },
            "cancelled" => return Vec::new(),
            status => ORDER.iter().position(|stage| *stage == status).unwrap_or(0),
        };
        let stopped = status == "failed";
        ORDER
            .iter()
            .enumerate()
            .map(|(index, name)| super::Stage {
                name: (*name).to_owned(),
                state: if index < reached || (index == reached && status == "live") {
                    "done"
                } else if index == reached && stopped {
                    "failed"
                } else if index == reached {
                    "current"
                } else {
                    "waiting"
                }
                .to_owned(),
                at: at(times[index]),
            })
            .collect()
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
            Refused::AlreadyServing => FormState::form_problem("That revision is already serving."),
            Refused::StillStarting => FormState::form_problem(
                "That revision is still starting. You can try again if it does not start.",
            ),
            Refused::OutOfDate => FormState::form_problem(
                "Something has changed since this was stopped, so it can no longer be released. Deploy again instead.",
            ),
            Refused::MovedOn => FormState::form_problem(
                "Nothing was changed. Your app's current version has changed since you opened this page. Check the versions below, then choose again.",
            ),
            Refused::Github(problem) => FormState::form_problem(github_message(problem)),
        }
    }
}

#[cfg(all(test, feature = "ssr"))]
mod money_words {
    use super::server::{cedis, datastore_price, quantity, rates};

    #[test]
    fn what_is_charged_for_says_its_price_and_what_is_not_charged() {
        let rates = rates();
        let names: Vec<_> = rates.iter().map(|(name, _)| name.as_str()).collect();
        // Not storage or traffic: they have a price, but the meter does not charge it.
        assert_eq!(names, ["Compute", "Builds", "Databases"]);
        assert!(rates[0].1.contains("₵30.00 to ₵480.00"));
        assert!(
            rates[0]
                .1
                .contains("Not charged for the copies that check a release")
        );
        assert!(rates[0].1.contains("or while an app is asleep or paused"));
        assert!(
            rates[1]
                .1
                .contains("₵0.03 a minute, including builds that fail")
        );
        assert!(
            rates[2]
                .1
                .contains("even while your app is asleep or paused")
        );
    }

    #[test]
    fn a_database_price_is_for_a_day_and_for_a_month() {
        for engine in ["postgres", "valkey"] {
            assert_eq!(
                datastore_price(engine),
                "₵1.00 a day, about ₵30.00 for 30 days"
            );
        }
    }

    #[test]
    fn cedis_read_as_a_person_writes_them() {
        assert_eq!(cedis(0), "₵0.00");
        assert_eq!(cedis(12_000_000), "₵0.12");
        // A real amount too small to show is not shown as nothing.
        assert_eq!(cedis(138_888), "under ₵0.01");
        // A nano process for a 30-day month.
        assert_eq!(cedis(69_444 * 43_200), "₵30.00");
        assert_eq!(cedis(123_456_700_000_000), "₵1,234,567.00");
        // Below zero, as a balance can be.
        assert_eq!(cedis(-1_050_000_000), "−₵10.50");
    }

    #[test]
    fn minutes_grow_into_hours_and_days() {
        assert_eq!(quantity(1, "minute"), "1 minute");
        assert_eq!(quantity(4, "minute"), "4 minutes");
        assert_eq!(quantity(150, "minute"), "2.5 hours");
        assert_eq!(quantity(43_200, "minute"), "30 days");
    }
}
