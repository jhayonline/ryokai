//! Application services. Each owns its transactions and business rules; controllers
//! stay thin and call into these.

pub mod accounts;
pub mod audit;
pub mod memberships;
pub mod sessions;
pub mod slug;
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
    /// The workspace, or the thing in it, does not exist or is not visible to the
    /// actor. The two are deliberately indistinguishable.
    NotFound,
}
