//! Application services. Each owns its transactions and business rules; controllers
//! stay thin and call into these.

pub mod accounts;
pub mod audit;
pub mod avatars;
pub mod billing;
pub mod check_values;
pub mod datastores;
pub mod deployments;
pub mod domains;
pub mod environments;
pub mod github;
pub mod health;
pub mod log_streams;
pub mod memberships;
pub mod overview;
pub mod previews;
pub mod price_alerts;
pub mod prices;
pub mod projects;
pub mod secrets;
pub mod sessions;
pub mod slug;
pub mod usage;
pub mod verification;
pub mod workspaces;

/// Where a request came from. Recorded on sessions, shown in the user's session
/// list, and written to audit entries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RequestContext {
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
}

/// Why a workspace action was not carried out. Expected outcomes, not failures.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The actor's role does not hold the capability.
    Forbidden(crate::backend::auth::rbac::Capability),
    Invalid(Vec<accounts::FieldError>),
    /// Nobody grants a role above their own. Without this a maintainer could mint an
    /// owner and inherit billing control through them.
    CannotGrant(crate::backend::models::enums::MemberRole),
    /// The target member holds a role above the actor's.
    OutranksYou(crate::backend::models::enums::MemberRole),
    /// Changing your own role is either an escalation or a way to lock yourself out.
    /// Someone else with the authority does it.
    OwnRole,
    /// The change would leave the workspace without an accepted owner.
    LastOwner,
    /// The invited person already has a membership here, accepted or pending.
    AlreadyMember,
    /// That revision is already the one serving.
    AlreadyServing,
    /// That revision has been chosen and is being started.
    StillStarting,
    /// What was asked for depends on something that has since changed.
    OutOfDate,
    /// The environment is no longer set to the revision the person was shown.
    MovedOn,
    /// Something about GitHub stood in the way.
    Github(GithubProblem),
    /// The workspace, or the thing in it, does not exist or is not visible to the
    /// actor. The two are deliberately indistinguishable.
    NotFound,
}

/// Why a GitHub step was refused, in terms a person can act on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GithubProblem {
    /// This deployment of Ryokai has no GitHub App configured.
    NotConfigured,
    /// GitHub could not be reached or answered with an error.
    Unavailable,
    /// The installation link was not issued for this workspace, was altered, or has
    /// expired.
    BadState,
    /// GitHub refused the authorization code: used already, expired or forged.
    CodeRejected,
    /// GitHub says the signed-in GitHub user cannot see that installation, or the
    /// installation cannot see that repository.
    NotVisible,
}
