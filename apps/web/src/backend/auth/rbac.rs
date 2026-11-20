//! Authorization within a workspace.
//!
//! Roles are ordered, and every capability names the least privileged role that
//! holds it. A table of thresholds rather than a matrix of booleans means adding a
//! capability is one line and cannot accidentally hand it to `observer`.

use crate::backend::models::enums::MemberRole;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Capability {
    WorkspaceView,
    WorkspaceUpdate,
    WorkspaceDelete,
    MemberView,
    MemberInvite,
    MemberChangeRole,
    MemberRemove,
    ProjectView,
    ProjectCreate,
    ProjectDelete,
    EnvironmentView,
    EnvironmentCreate,
    EnvironmentDeploy,
    EnvironmentDelete,
    /// Secret names only. Values need [`Capability::SecretRead`].
    SecretList,
    SecretRead,
    SecretWrite,
    BillingView,
    BillingManage,
    AuditRead,
}

impl Capability {
    pub const ALL: [Self; 20] = [
        Self::WorkspaceView,
        Self::WorkspaceUpdate,
        Self::WorkspaceDelete,
        Self::MemberView,
        Self::MemberInvite,
        Self::MemberChangeRole,
        Self::MemberRemove,
        Self::ProjectView,
        Self::ProjectCreate,
        Self::ProjectDelete,
        Self::EnvironmentView,
        Self::EnvironmentCreate,
        Self::EnvironmentDeploy,
        Self::EnvironmentDelete,
        Self::SecretList,
        Self::SecretRead,
        Self::SecretWrite,
        Self::BillingView,
        Self::BillingManage,
        Self::AuditRead,
    ];

    /// The least privileged role that holds this capability.
    #[must_use]
    pub const fn minimum(self) -> MemberRole {
        match self {
            Self::WorkspaceView
            | Self::MemberView
            | Self::ProjectView
            | Self::EnvironmentView
            | Self::BillingView
            | Self::SecretList => MemberRole::Observer,

            Self::ProjectCreate
            | Self::EnvironmentCreate
            | Self::EnvironmentDeploy
            | Self::SecretRead => MemberRole::Engineer,

            Self::WorkspaceUpdate
            | Self::MemberInvite
            | Self::MemberChangeRole
            | Self::MemberRemove
            | Self::ProjectDelete
            | Self::EnvironmentDelete
            | Self::SecretWrite
            | Self::AuditRead => MemberRole::Maintainer,

            Self::BillingManage | Self::WorkspaceDelete => MemberRole::Owner,
        }
    }

    /// The dotted name used in API errors, so a 403 says what was refused.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::WorkspaceView => "workspace.view",
            Self::WorkspaceUpdate => "workspace.update",
            Self::WorkspaceDelete => "workspace.delete",
            Self::MemberView => "member.view",
            Self::MemberInvite => "member.invite",
            Self::MemberChangeRole => "member.change_role",
            Self::MemberRemove => "member.remove",
            Self::ProjectView => "project.view",
            Self::ProjectCreate => "project.create",
            Self::ProjectDelete => "project.delete",
            Self::EnvironmentView => "environment.view",
            Self::EnvironmentCreate => "environment.create",
            Self::EnvironmentDeploy => "environment.deploy",
            Self::EnvironmentDelete => "environment.delete",
            Self::SecretList => "secret.list",
            Self::SecretRead => "secret.read",
            Self::SecretWrite => "secret.write",
            Self::BillingView => "billing.view",
            Self::BillingManage => "billing.manage",
            Self::AuditRead => "audit.read",
        }
    }
}

#[must_use]
pub fn can(role: MemberRole, capability: Capability) -> bool {
    role >= capability.minimum()
}

/// Everything a role may do, so the dashboard can hide what it cannot.
#[must_use]
pub fn capabilities_of(role: MemberRole) -> Vec<Capability> {
    Capability::ALL
        .into_iter()
        .filter(|capability| can(role, *capability))
        .collect()
}

/// An authenticated request that is not permitted. Rendered as a 403 naming the
/// capability, so the dashboard's own bugs are diagnosable without server logs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Forbidden(pub Capability);

impl std::fmt::Display for Forbidden {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "this role cannot {}", self.0.as_str())
    }
}

impl std::error::Error for Forbidden {}

/// # Errors
///
/// Returns [`Forbidden`] when the role does not hold the capability.
pub fn require(role: MemberRole, capability: Capability) -> Result<(), Forbidden> {
    if can(role, capability) {
        Ok(())
    } else {
        Err(Forbidden(capability))
    }
}
