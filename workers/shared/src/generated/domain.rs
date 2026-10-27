// Generated from packages/contracts/src/domain.ts. Do not edit by hand.
// Run `bun run generate` at the repository root after changing the contract.
// Source: packages/contracts/src/domain.ts

#![allow(clippy::module_name_repetitions)]

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Lifecycle of a tenant.
/// - `suspended`: Compute stopped; all data retained.
/// - `closed`: Closed by the owner; awaiting data reclamation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkspaceStatus {
    Active,
    Suspended,
    Closed,
}

impl WorkspaceStatus {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Suspended => "suspended",
            Self::Closed => "closed",
        }
    }
}

impl std::fmt::Display for WorkspaceStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A member's authority within a workspace. Ordered least to most privileged.
/// - `observer`: Read-only. Never sees secret values.
/// - `engineer`: Deploy, roll back, read secrets.
/// - `maintainer`: Settings, secrets, domains, members.
/// - `owner`: Billing and workspace deletion. At least one per workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MemberRole {
    Observer,
    Engineer,
    Maintainer,
    Owner,
}

impl MemberRole {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Observer => "observer",
            Self::Engineer => "engineer",
            Self::Maintainer => "maintainer",
            Self::Owner => "owner",
        }
    }
}

impl std::fmt::Display for MemberRole {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Source control host backing a project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GitProvider {
    Github,
}

impl GitProvider {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Github => "github",
        }
    }
}

impl std::fmt::Display for GitProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What an environment is for. Determines URL shape and lifecycle.
/// - `preview`: Created per pull request, torn down on merge or close.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentKind {
    Production,
    Preview,
}

impl EnvironmentKind {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Production => "production",
            Self::Preview => "preview",
        }
    }
}

impl std::fmt::Display for EnvironmentKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Observed runtime state, written by the workers and read by the dashboard.
/// - `created`: Exists, never deployed.
/// - `sleeping`: Scaled to zero on idle. No compute charge accruing.
/// - `suspended`: Stopped for zero balance or a spending limit. Data retained.
/// - `failed`: Last deployment failed; the previous revision may still serve.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EnvironmentStatus {
    Created,
    Deploying,
    Running,
    Sleeping,
    Suspended,
    Failed,
    Archived,
}

impl EnvironmentStatus {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Created => "created",
            Self::Deploying => "deploying",
            Self::Running => "running",
            Self::Sleeping => "sleeping",
            Self::Suspended => "suspended",
            Self::Failed => "failed",
            Self::Archived => "archived",
        }
    }
}

impl std::fmt::Display for EnvironmentStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The tenant. Owns the wallet, the team and the projects. Every tenant-scoped query is bounded by a workspace.
///
/// Table: `workspaces`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Workspace {
    pub id: Uuid,
    pub name: String,
    /// Lowercase, used in default hostnames. Globally unique.
    pub slug: String,
    pub status: WorkspaceStatus,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Set when soft-deleted; excluded from every default query.
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Workspace {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "workspaces";
}

/// An identity. A user belongs to zero or more workspaces through members. Credentials deliberately do not appear in this contract: the password hash lives in the database and never crosses the API boundary.
///
/// Table: `users`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct User {
    pub id: Uuid,
    /// Lowercased on write. Globally unique.
    pub email: String,
    pub name: String,
    pub email_verified_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Set when soft-deleted; excluded from every default query.
    pub deleted_at: Option<DateTime<Utc>>,
}

impl User {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "users";
}

/// A user's place in a workspace. One row per user per workspace.
///
/// Table: `members`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub user_id: Uuid,
    pub role: MemberRole,
    /// Null for the workspace creator.
    pub invited_by_user_id: Option<Uuid>,
    /// Null while an invitation is outstanding.
    pub accepted_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Member {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "members";
}

/// A workspace's prepaid balance. Amounts are integer pesewas; there is no floating point anywhere in the money path. The balance is a cached rollup of the ledger and is reconciled against it on a schedule.
///
/// Table: `wallets`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Wallet {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// ISO 4217. 'GHS' today; present so a second currency is not a migration.
    pub currency: String,
    #[serde(with = "crate::wire::bigint")]
    pub balance_pesewas: i64,
    /// Notify at or below this balance. Customer-configurable.
    #[serde(with = "crate::wire::bigint")]
    pub low_balance_threshold_pesewas: i64,
    /// Last time the balance was verified against the ledger.
    pub balance_reconciled_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Wallet {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "wallets";
}

/// A connected repository. Holds what every environment of it shares; the deployable unit is the environment, not the project.
///
/// Table: `projects`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub name: String,
    /// Lowercase, used in default hostnames. Unique within a workspace.
    pub slug: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Set when soft-deleted; excluded from every default query.
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Project {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "projects";
}

/// Where a project's code comes from. One per project.
///
/// Table: `git_sources`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GitSource {
    pub id: Uuid,
    pub project_id: Uuid,
    /// Denormalised from the project so tenant isolation never needs a join.
    pub workspace_id: Uuid,
    pub provider: GitProvider,
    /// Provider's installation identifier, not a user token.
    pub installation_id: String,
    /// Provider's stable numeric repository id. Survives a rename.
    pub repository_id: String,
    /// owner/name, for display. May go stale after a rename.
    pub repository_full_name: String,
    pub default_branch: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl GitSource {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "git_sources";
}

/// A running copy of a project, and the unit that has a URL, secrets, a database and a bill.
///
/// Table: `environments`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Environment {
    pub id: Uuid,
    pub project_id: Uuid,
    /// Denormalised from the project so tenant isolation and billing never need a join.
    pub workspace_id: Uuid,
    /// 'production', or the branch slug for a preview.
    pub name: String,
    pub kind: EnvironmentKind,
    pub status: EnvironmentStatus,
    /// The branch that deploys here.
    pub branch: String,
    /// Subdirectory to build from; empty string for the repository root.
    pub root_directory: String,
    /// Where this environment runs. Set at creation, immutable.
    pub region: String,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Set when soft-deleted; excluded from every default query.
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Environment {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "environments";
}

/// An immutable record of a privileged action. Append-only: no updated_at, no deletion. Written for every secret, domain, member, billing and deletion change, and relied on for support disputes.
///
/// Table: `audit_log_entries`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditLogEntry {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// Null when the actor is the platform itself.
    pub actor_user_id: Option<Uuid>,
    /// Dotted and past tense: 'member.invited', 'secret.updated'.
    pub action: String,
    /// The entity kind acted on.
    pub subject_type: String,
    pub subject_id: Option<Uuid>,
    /// Secret values are redacted before they reach this column.
    pub before: Option<serde_json::Value>,
    pub after: Option<serde_json::Value>,
    pub ip_address: Option<String>,
    pub user_agent: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl AuditLogEntry {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "audit_log_entries";
}
