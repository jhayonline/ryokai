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

/// What a process in a runtime profile is for. Only a web process can be woken by a request, which is why only a web process is ever eligible to sleep.
/// - `web`: Serves HTTP through the platform edge.
/// - `worker`: Background work. No request exists to wake it, so it never sleeps.
/// - `scheduler`: Periodic work. Never sleeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessType {
    Web,
    Worker,
    Scheduler,
}

impl ProcessType {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Web => "web",
            Self::Worker => "worker",
            Self::Scheduler => "scheduler",
        }
    }
}

impl std::fmt::Display for ProcessType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A named compute size. Named rather than numeric so pricing is a table in cedis per hour, and so changing what a size means is one migration rather than a reprice of every environment.
/// - `nano`: 256 MB, 0.1 vCPU.
/// - `micro`: 512 MB, 0.25 vCPU.
/// - `small`: 1 GB, 0.5 vCPU.
/// - `medium`: 2 GB, 1 vCPU.
/// - `large`: 4 GB, 2 vCPU.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProcessSize {
    Nano,
    Micro,
    Small,
    Medium,
    Large,
}

impl ProcessSize {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nano => "nano",
            Self::Micro => "micro",
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }
}

impl std::fmt::Display for ProcessSize {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Observed state of one pod, as the controller last saw it. Named for the platform rather than mirroring Kubernetes verbatim, so a change upstream does not become a change to the API.
/// - `pending`: Scheduled, not yet running.
/// - `starting`: Running but not yet passing its readiness probe.
/// - `ready`: Serving.
/// - `unhealthy`: Running and failing its probe.
/// - `stopped`: Gone. Kept for the usage it accrued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplicaPhase {
    Pending,
    Starting,
    Ready,
    Unhealthy,
    Stopped,
}

impl ReplicaPhase {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Starting => "starting",
            Self::Ready => "ready",
            Self::Unhealthy => "unhealthy",
            Self::Stopped => "stopped",
        }
    }
}

impl std::fmt::Display for ReplicaPhase {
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
    /// The revision currently meant to be serving. Null before the first deploy. Set by a deploy or a rollback; the controller makes the cluster match it.
    pub active_revision_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Set when soft-deleted; excluded from every default query.
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Environment {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "environments";
}

/// A built container image. Referenced by digest, never by tag: a tag can be moved, and a revision that cannot be reproduced byte for byte is not a revision.
///
/// Table: `artifacts`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artifact {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub project_id: Uuid,
    /// Fully qualified and digest-pinned: registry/namespace/name@sha256:…
    pub image_ref: String,
    /// The sha256:… digest on its own, for comparing two artifacts.
    pub image_digest: String,
    /// The commit built, once builds exist. Null for an image supplied directly.
    pub source_commit: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl Artifact {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "artifacts";
}

/// The shape of a running application: its processes, how many, how big, and whether it may sleep. Immutable, so changing a size creates a new profile and a new revision — which is why resizing needs no rebuild.
///
/// Table: `runtime_profiles`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RuntimeProfile {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// Path the readiness probe requests. Empty string means no HTTP probe.
    pub health_check_path: String,
    /// Whether the web process may be scaled to zero when idle.
    pub sleep_eligible: bool,
    /// How long without a request before sleeping.
    pub idle_threshold_seconds: i32,
    pub created_at: DateTime<Utc>,
}

impl RuntimeProfile {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "runtime_profiles";
}

/// One process within a runtime profile. A separate table rather than JSON because the controller materialises one Kubernetes Deployment per row and the meter bills per row.
///
/// Table: `process_specs`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessSpec {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub runtime_profile_id: Uuid,
    pub process_type: ProcessType,
    /// Overrides the image's own command. Empty string keeps it.
    pub command: String,
    pub size: ProcessSize,
    /// Lowest replica count. Zero means the process may sleep.
    pub replica_floor: i32,
    /// Highest replica count autoscaling may reach.
    pub replica_ceiling: i32,
    pub created_at: DateTime<Utc>,
}

impl ProcessSpec {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "process_specs";
}

/// A versioned, encrypted set of environment variables. Decrypted exactly once, by the controller, when it writes the Kubernetes Secret — never returned in bulk by the API and never logged.
///
/// Table: `secret_bundles`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SecretBundle {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    /// Increments per environment, so a revision names the exact set it shipped with.
    pub version: i32,
    /// AES-256-GCM: nonce(12) || ciphertext || tag(16).
    pub encrypted_values: String,
    /// How many variables are inside, so the dashboard can say so without decrypting.
    pub key_count: i32,
    pub created_at: DateTime<Utc>,
}

impl SecretBundle {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "secret_bundles";
}

/// The immutable deployable unit: one artifact, one secret bundle, one runtime profile, numbered per environment. Rolling back is activating an earlier revision, which builds nothing. Kubernetes has no equivalent — a Deployment generation has no stable identity, no secret lineage and no human version number — so this table stays authoritative and the cluster is a projection of it.
///
/// Table: `revisions`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Revision {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    pub artifact_id: Uuid,
    pub runtime_profile_id: Uuid,
    /// Null when the environment has no variables set.
    pub secret_bundle_id: Option<Uuid>,
    /// Human-readable counter per environment: revision 7 of this environment.
    pub version: i32,
    pub created_at: DateTime<Utc>,
}

impl Revision {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "revisions";
}

/// A pod that exists, as the controller observed it. Observed state, not desired: the controller writes Deployments and reads pods back, so nothing here is an instruction. Keyed on the pod UID, which is a better idempotency key than a name because a replacement pod reusing a name is a different pod.
///
/// Table: `replicas`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Replica {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    pub revision_id: Uuid,
    /// Kubernetes UID. Unique platform-wide.
    pub pod_uid: String,
    pub namespace: String,
    pub pod_name: String,
    pub process_type: ProcessType,
    pub phase: ReplicaPhase,
    pub node_name: Option<String>,
    pub started_at: DateTime<Utc>,
    /// Last reconcile that saw this pod. Stale rows are how a missed deletion is noticed.
    pub last_seen_at: DateTime<Utc>,
    pub stopped_at: Option<DateTime<Utc>>,
}

impl Replica {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "replicas";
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
