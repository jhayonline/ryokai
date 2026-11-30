// Shared Rust domain definitions. Keep these aligned with db/SCHEMA.md.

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

/// Where an attempt to deploy has reached. This is the state a developer watches, so the names are the ones shown to them rather than internal stages.
/// - `queued`: Accepted, waiting for a builder.
/// - `detecting`: Reading the repository to work out how to build it.
/// - `publishing`: Pushing the image to the registry.
/// - `releasing`: Creating the revision and handing it to the controller.
/// - `live`: Serving.
/// - `cancelled`: Stopped by a person, or superseded by a newer commit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentStatus {
    Queued,
    Detecting,
    Building,
    Publishing,
    Releasing,
    Live,
    Failed,
    Cancelled,
}

impl DeploymentStatus {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Detecting => "detecting",
            Self::Building => "building",
            Self::Publishing => "publishing",
            Self::Releasing => "releasing",
            Self::Live => "live",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

impl std::fmt::Display for DeploymentStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a deployment failed at. It decides what the customer is told to do next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentFailureKind {
    Detecting,
    Building,
    Publishing,
    Copying,
    CopyRefused,
    Checking,
    Previous,
    Starting,
    Suspended,
    Superseded,
}

/// What caused this attempt. Kept because 'why did this deploy at 3am' is a question support gets.
/// - `push`: A commit arrived on the environment's branch.
/// - `manual`: Someone pressed deploy.
/// - `rollback`: An earlier revision was promoted; no build runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentTrigger {
    Push,
    Manual,
    Rollback,
    Api,
}

impl DeploymentTrigger {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Push => "push",
            Self::Manual => "manual",
            Self::Rollback => "rollback",
            Self::Api => "api",
        }
    }
}

impl std::fmt::Display for DeploymentTrigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How an image is produced.
/// - `buildpack`: Cloud Native Buildpacks. The default, and what makes a deploy need no configuration.
/// - `dockerfile`: The repository's own Dockerfile. Always wins when present: a developer who wrote one has already made the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Builder {
    Buildpack,
    Dockerfile,
}

impl Builder {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Buildpack => "buildpack",
            Self::Dockerfile => "dockerfile",
        }
    }
}

impl std::fmt::Display for Builder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What detection concluded the repository is. Shown to the developer before the first deploy and editable, because a wrong guess is a product bug and they should not have to live with it.
/// - `node`: A package.json with a start script and no more specific signal.
/// - `static`: No server process. Served by the edge, so it has no compute charge and never cold-starts.
/// - `dockerfile`: The repository builds itself.
/// - `unknown`: Nothing matched. The developer is asked rather than guessed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Framework {
    Nextjs,
    Nuxt,
    Laravel,
    Django,
    Rails,
    Go,
    Node,
    Static,
    Dockerfile,
    Unknown,
}

impl Framework {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Nextjs => "nextjs",
            Self::Nuxt => "nuxt",
            Self::Laravel => "laravel",
            Self::Django => "django",
            Self::Rails => "rails",
            Self::Go => "go",
            Self::Node => "node",
            Self::Static => "static",
            Self::Dockerfile => "dockerfile",
            Self::Unknown => "unknown",
        }
    }
}

impl std::fmt::Display for Framework {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Which stream a build log line came from.
/// - `platform`: Ryokai's own commentary, not the builder's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LogStream {
    Stdout,
    Stderr,
    Platform,
}

impl LogStream {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Stdout => "stdout",
            Self::Stderr => "stderr",
            Self::Platform => "platform",
        }
    }
}

impl std::fmt::Display for LogStream {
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

/// What ended a sleep. Recorded because the answer to "why did it take four seconds" depends on it: a request wake is a cold start a customer felt, and a deploy wake is one nobody was waiting on.
/// - `request`: Somebody asked for the application. The only wake whose latency a customer experienced.
/// - `deploy`: A new revision went out. The environment would have started anyway.
/// - `manual`: Woken from the dashboard, usually to look at something.
/// - `resumed`: A top-up or a raised limit un-suspended the workspace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WakeTrigger {
    Request,
    Deploy,
    Manual,
    Resumed,
}

impl WakeTrigger {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Request => "request",
            Self::Deploy => "deploy",
            Self::Manual => "manual",
            Self::Resumed => "resumed",
        }
    }
}

impl std::fmt::Display for WakeTrigger {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Why an environment will not sleep. Named rather than left as a false boolean, because the dashboard has to tell a customer which rule applies before they deploy — "not eligible" on its own invites a support ticket.
/// - `eligible`: Nothing is stopping it. It will sleep when idle.
/// - `not_web`: A worker or a scheduler. No request exists that could wake it.
/// - `replica_floor`: The process is configured to keep at least one replica running.
/// - `always_warm`: Reserved capacity, bought deliberately. Charged whether or not a request arrives, which is the point.
/// - `profile_disabled`: Sleeping is switched off for this runtime profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SleepBlocker {
    Eligible,
    NotWeb,
    ReplicaFloor,
    AlwaysWarm,
    ProfileDisabled,
}

impl SleepBlocker {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Eligible => "eligible",
            Self::NotWeb => "not_web",
            Self::ReplicaFloor => "replica_floor",
            Self::AlwaysWarm => "always_warm",
            Self::ProfileDisabled => "profile_disabled",
        }
    }
}

impl std::fmt::Display for SleepBlocker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What moved money in a wallet. The ledger is append-only and the balance is its sum, so correcting a mistake means adding an entry rather than editing one — which is why there is a kind for reversing and none for deleting.
/// - `topup`: Money in, against a settled payment. Carries the provider reference it was credited for.
/// - `usage_debit`: Money out, settling a window of accrued usage ticks. Carries the window it covers.
/// - `adjustment`: A support credit or correction, with an actor and a reason. Mirrored to the audit log.
/// - `refund`: Money returned to the customer through the payment provider.
/// - `reversal`: Undoes an earlier entry, naming it. A charge-back or a mistaken credit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LedgerKind {
    Topup,
    UsageDebit,
    Adjustment,
    Refund,
    Reversal,
}

impl LedgerKind {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Topup => "topup",
            Self::UsageDebit => "usage_debit",
            Self::Adjustment => "adjustment",
            Self::Refund => "refund",
            Self::Reversal => "reversal",
        }
    }
}

impl std::fmt::Display for LedgerKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where a payment attempt has reached. Mobile money confirmation takes tens of seconds, so pending is a state a customer actually sits in and watches, not a transient one.
/// - `pending`: Initiated with the provider; waiting on the customer and the network.
/// - `succeeded`: The provider confirmed it by webhook. Only this credits the wallet.
/// - `failed`: The provider said no: declined, insufficient funds, wrong PIN, timed out.
/// - `abandoned`: No outcome arrived before the attempt expired. Distinct from failed, because the money may still move and a late webhook must still be honoured.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TopUpStatus {
    Pending,
    Succeeded,
    Failed,
    Abandoned,
}

impl TopUpStatus {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Abandoned => "abandoned",
        }
    }
}

impl std::fmt::Display for TopUpStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a customer paid. Every method is a channel of one aggregator rather than its own integration, so adding a second aggregator — or a channel an existing one switches on — is configuration instead of a rewrite. Which of these a deployment can actually offer is the provider's to declare; the list here is what the platform can represent.
/// - `mtn_momo`: MTN Mobile Money.
/// - `telecel_cash`: Telecel Cash, formerly Vodafone Cash.
/// - `at_money`: AT Money, formerly AirtelTigo Money.
/// - `card`: Visa or Mastercard, from a Ghanaian bank as readily as a foreign one. Plenty of people here keep their money in a bank rather than on a phone, and a debit card is how that money reaches us.
/// - `bank_transfer`: Straight from a bank account, without a card. Offered only where the aggregator supports it — the platform can represent it everywhere; Paystack settles it in some markets and not others.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaymentChannel {
    MtnMomo,
    TelecelCash,
    AtMoney,
    Card,
    BankTransfer,
}

impl PaymentChannel {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::MtnMomo => "mtn_momo",
            Self::TelecelCash => "telecel_cash",
            Self::AtMoney => "at_money",
            Self::Card => "card",
            Self::BankTransfer => "bank_transfer",
        }
    }
}

impl std::fmt::Display for PaymentChannel {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What the customer asked to happen when their spending limit is reached. Chosen explicitly when the rule is created rather than defaulted silently, because one of these stops their application.
/// - `notify`: Tell them and keep running.
/// - `notify_and_stop`: Tell them and scale compute to zero. Data is retained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BudgetAction {
    Notify,
    NotifyAndStop,
}

impl BudgetAction {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Notify => "notify",
            Self::NotifyAndStop => "notify_and_stop",
        }
    }
}

impl std::fmt::Display for BudgetAction {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Something usage is counted against. Every rate in the price list prices exactly one of these, and every usage tick accrues exactly one. Values exist here before anything accrues them, because the price list is published to a customer before a deploy and must be complete.
/// - `process_compute`: A replica running, per minute, priced by its size. Not charged while an environment is asleep, which is the whole point of the sleep.
/// - `persistent_volume`: Attached storage, per GB-minute. Charged while an environment sleeps — the disclosure before deploy says so, because it is the surprise a prepaid customer would otherwise find on their own.
/// - `managed_database`: A provisioned relational database, per minute by size. Charged while asleep: it is still holding the data.
/// - `managed_cache`: A provisioned cache, per minute by size. Separate from a database because an invoice that calls a cache a database is an invoice nobody can check.
/// - `egress_bandwidth`: Bytes served to the internet, per GB.
/// - `build_minutes`: A build Job running, per minute. Not attributable to a sleeping environment because a build is not an environment.
/// - `reserved_capacity`: An always-warm replica floor, held whether or not a request arrives. Charged always, which is what the customer is buying.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillableResource {
    ProcessCompute,
    PersistentVolume,
    ManagedDatabase,
    ManagedCache,
    EgressBandwidth,
    BuildMinutes,
    ReservedCapacity,
}

impl BillableResource {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ProcessCompute => "process_compute",
            Self::PersistentVolume => "persistent_volume",
            Self::ManagedDatabase => "managed_database",
            Self::ManagedCache => "managed_cache",
            Self::EgressBandwidth => "egress_bandwidth",
            Self::BuildMinutes => "build_minutes",
            Self::ReservedCapacity => "reserved_capacity",
        }
    }
}

impl std::fmt::Display for BillableResource {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Whether a customer has proved they own a hostname. Proof comes before the platform will serve the name at all — otherwise one customer could claim a hostname another is already using and have it activate the moment DNS pointed here.
/// - `pending`: The record has not been seen yet. The usual state for the first few minutes, and for as long as a registrar takes.
/// - `verified`: The TXT record was found and matched.
/// - `failed`: Looked for long enough to stop looking. The reason is recorded and the customer can ask again.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerificationStatus {
    Pending,
    Verified,
    Failed,
}

impl VerificationStatus {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Verified => "verified",
            Self::Failed => "failed",
        }
    }
}

impl std::fmt::Display for VerificationStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where a hostname's certificate has got to. Separate from verification because the two fail for different reasons and a customer needs to know which: a missing TXT record is their registrar, a stalled certificate is ours.
/// - `none`: Not asked for yet. A hostname gets a certificate once it is verified, not before.
/// - `issuing`: Asked for. The authority still has to reach the name over HTTP, so this waits on the customer's own DNS as well.
/// - `issued`: Served over HTTPS.
/// - `failed`: The authority refused or could not reach the name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CertificateStatus {
    None,
    Issuing,
    Issued,
    Failed,
}

impl CertificateStatus {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::Issuing => "issuing",
            Self::Issued => "issued",
            Self::Failed => "failed",
        }
    }
}

impl std::fmt::Display for CertificateStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a managed datastore actually runs. Two, deliberately: one relational store and one cache covers what a web application needs, and every engine added is an operator to patch, a backup path to test and a restore drill to run.
/// - `postgres`: PostgreSQL, provisioned by CloudNativePG as a database and role on a shared hardened cluster.
/// - `valkey`: Valkey, for cache and queues. No point-in-time recovery: a cache that cannot be rebuilt from its source is not a cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatastoreEngine {
    Postgres,
    Valkey,
}

impl DatastoreEngine {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Postgres => "postgres",
            Self::Valkey => "valkey",
        }
    }
}

impl std::fmt::Display for DatastoreEngine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Where a datastore is in its life. Distinct from an environment's status because a database outlives the application in front of it: deleting the environment must never be what deletes the data.
/// - `requested`: Written by the dashboard; nothing provisioned yet.
/// - `provisioning`: The steward is creating the database and its role.
/// - `available`: Connectable, and its connection string is in the environment's secret.
/// - `restoring`: Being rebuilt from a backup. Connectable only when it finishes, because a half-restored database that accepts writes is worse than one that refuses them.
/// - `failed`: Provisioning or restoring did not complete. The reason is recorded; nothing is cleaned up automatically, because a half-made database may still hold the only copy of something.
/// - `deleting`: Being torn down after the customer asked. Backups outlive this by their retention.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DatastoreStatus {
    Requested,
    Provisioning,
    Available,
    Restoring,
    Failed,
    Deleting,
}

impl DatastoreStatus {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Requested => "requested",
            Self::Provisioning => "provisioning",
            Self::Available => "available",
            Self::Restoring => "restoring",
            Self::Failed => "failed",
            Self::Deleting => "deleting",
        }
    }
}

impl std::fmt::Display for DatastoreStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How a backup came to exist. Recorded because a restore drill that only ever exercises manual backups has not tested the nightly ones, which are the only kind that exists at three in the morning.
/// - `scheduled`: The nightly base backup.
/// - `manual`: Asked for by a customer, usually before doing something frightening.
/// - `pre_restore`: Taken automatically of a datastore about to be overwritten by a restore. A restore to the wrong point is recoverable; a restore over the only copy is not.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackupKind {
    Scheduled,
    Manual,
    PreRestore,
}

impl BackupKind {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Scheduled => "scheduled",
            Self::Manual => "manual",
            Self::PreRestore => "pre_restore",
        }
    }
}

impl std::fmt::Display for BackupKind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What kind of thing a usage tick's subject is. Needed because the uniqueness that makes accrual idempotent is on the subject, and the subject is not always an environment: two replicas of different sizes running in the same minute are two ticks, so the subject of compute is the replica.
/// - `replica`: One pod. The subject of process compute.
/// - `deployment`: One build attempt. The subject of build minutes.
/// - `volume`: One persistent volume.
/// - `datastore`: One managed database or cache.
/// - `environment`: The environment itself, for anything measured in aggregate — egress is counted at the edge and cannot be attributed to a pod.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageSubject {
    Replica,
    Deployment,
    Volume,
    Datastore,
    Environment,
}

impl UsageSubject {
    /// The value as Postgres and the wire spell it.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Replica => "replica",
            Self::Deployment => "deployment",
            Self::Volume => "volume",
            Self::Datastore => "datastore",
            Self::Environment => "environment",
        }
    }
}

impl std::fmt::Display for UsageSubject {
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
    /// Accrued usage too small to be a whole pesewa yet. Carried rather than rounded away, so settling every minute separately and settling an hour at once reach the same total.
    #[serde(with = "crate::wire::bigint")]
    pub unsettled_micropesewas: i64,
    /// The last minute whose usage has been turned into a debit. The settlement window starts after it.
    pub usage_settled_through: Option<DateTime<Utc>>,
    /// Last time the balance was verified against the ledger.
    pub balance_reconciled_at: Option<DateTime<Utc>>,
    /// Throttles the low-balance message, so a draining wallet does not write hourly.
    pub low_balance_notified_at: Option<DateTime<Utc>>,
    /// When compute was stopped for a zero balance. Data is retained; this is reversible by a top-up.
    pub suspended_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Wallet {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "wallets";
}

/// One movement of money in a wallet, append-only. The balance is the sum of these, and a scheduled reconciliation recomputes it rather than trusting the cached total — a wallet whose balance has silently diverged from its history cannot be explained to a customer, and is the one class of bug that destroys trust in a prepaid product permanently.
///
/// Table: `ledger_entries`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub wallet_id: Uuid,
    pub kind: LedgerKind,
    /// Signed. Positive puts money in, negative takes it out, and the sign is carried here rather than inferred from the kind so a sum is a sum.
    #[serde(with = "crate::wire::bigint")]
    pub amount_pesewas: i64,
    /// The wallet's balance once this entry was applied, written under the same lock. Makes a statement readable, and makes the exact entry where drift began findable.
    #[serde(with = "crate::wire::bigint")]
    pub balance_after_pesewas: i64,
    /// The payment this credit came from.
    pub top_up_id: Option<Uuid>,
    /// For a usage debit: the first minute settled, inclusive.
    pub period_start: Option<DateTime<Utc>>,
    /// For a usage debit: the last minute settled, inclusive. Unique with the wallet and kind, so a retried settlement cannot debit a window twice.
    pub period_end: Option<DateTime<Utc>>,
    /// The entry this one undoes.
    pub reverses_entry_id: Option<Uuid>,
    /// Who made an adjustment. Null when the platform did it.
    pub actor_user_id: Option<Uuid>,
    /// Why, for anything a person did by hand.
    pub reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl LedgerEntry {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "ledger_entries";
}

/// One attempt to put money in a wallet. Unique on the provider's reference, because providers retry their webhooks and a retried top-up must not credit twice. The webhook is the source of truth, not the browser redirect — customers close tabs.
///
/// Table: `top_ups`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TopUp {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub wallet_id: Uuid,
    /// Which aggregator. Present so a second one is configuration rather than a migration.
    pub provider: String,
    /// The provider's own id for this transaction. Unique per provider; this is the idempotency key.
    pub provider_reference: String,
    pub channel: PaymentChannel,
    pub status: TopUpStatus,
    /// What the customer asked to add, and what is credited on success.
    #[serde(with = "crate::wire::bigint")]
    pub amount_pesewas: i64,
    /// What the provider and the levies took, shown in the flow. A customer who tops up GHS 50 and sees GHS 50 credited while their phone says something else will open a ticket.
    #[serde(with = "crate::wire::bigint")]
    pub fee_pesewas: i64,
    /// The last digits of the paying number or card. Never the whole number.
    pub account_hint: Option<String>,
    /// What the provider said, in their words, for support to quote back.
    pub failure_reason: Option<String>,
    pub initiated_by_user_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// When the provider confirmed it.
    pub settled_at: Option<DateTime<Utc>>,
}

impl TopUp {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "top_ups";
}

/// A spending limit for a calendar month, and what the customer asked to happen when it is reached. One per workspace: a second limit with a different action is a question about which one wins, and that question has no good answer.
///
/// Table: `budget_rules`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BudgetRule {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// Spend in the current calendar month that triggers the action.
    #[serde(with = "crate::wire::bigint")]
    pub limit_pesewas: i64,
    pub action: BudgetAction,
    /// When the customer was last told this rule was reached. Throttles the message.
    pub notified_at: Option<DateTime<Utc>>,
    /// When the action was last applied. Cleared at the start of a month.
    pub triggered_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl BudgetRule {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "budget_rules";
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
    /// The hostname this environment is served on. Written by the controller, which derives it, so the dashboard and the Ingress can never disagree about the URL. Empty until first reconciled.
    pub hostname: String,
    /// Whether this environment may sleep, and why not when it may not. The warden decides and writes it; everything else reads it, so the rule lives in one place rather than in two that drift apart.
    pub sleep_blocker: SleepBlocker,
    /// The revision currently meant to be serving. Null before the first deploy. Set by a deploy or a rollback; the controller makes the cluster match it.
    pub active_revision_id: Option<Uuid>,
    /// When a customer last retried a rollback that had not started.
    pub restart_requested_at: Option<DateTime<Utc>>,
    /// The deployment being checked before the environment is switched to it.
    pub checking_deployment_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Set when soft-deleted; excluded from every default query.
    pub deleted_at: Option<DateTime<Utc>>,
    /// The page a release must answer before it is switched to; empty for none.
    pub release_check_path: String,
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
    /// Whether the customer has bought an always-warm floor for this process. Held whether or not a request arrives, and billed as reserved capacity rather than as process compute, so the bill says what the warmth cost.
    pub reserved: bool,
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

/// A customer's own domain, claimed for one environment. Its own table rather than a column on the environment because an environment can serve several — an apex and its `www`, at least — and because each carries its own proof and its own certificate, which succeed and fail independently.
///
/// Table: `hostnames`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hostname {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    /// Lowercased, no trailing dot. Globally unique among live claims: two environments cannot serve the same name, and the first to prove ownership keeps it.
    pub hostname: String,
    /// The value the customer puts in a TXT record at `_ryokai-challenge`. Generated once and never regenerated, so a customer who adds the record slowly does not find it has changed under them.
    pub verification_token: String,
    pub verification: VerificationStatus,
    pub certificate: CertificateStatus,
    /// Whether the application should treat this as its canonical name. One per environment; the others redirect to it.
    pub primary: bool,
    pub verified_at: Option<DateTime<Utc>>,
    /// When the platform last looked for the record. Shown to the customer, because 'checked four minutes ago' is the difference between waiting and wondering.
    pub last_checked_at: Option<DateTime<Utc>>,
    /// Why verification or issuance stopped, in words that say whose problem it is.
    pub failure_reason: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Set when soft-deleted; excluded from every default query.
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Hostname {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "hostnames";
}

/// A managed database or cache belonging to an environment. The customer never sees a host: the connection string is injected as a secret, and network policy only lets the owning environment reach it. A separate table from the environment because the data outlives the application — deleting an environment must not be what deletes a database.
///
/// Table: `datastores`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Datastore {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    pub engine: DatastoreEngine,
    pub status: DatastoreStatus,
    /// Priced as the equivalent process size, because it is the same capacity on the same nodes.
    pub size: ProcessSize,
    /// What the customer calls it. Also the name of the variable its connection string arrives as.
    pub name: String,
    /// The shared cluster this lives on, or its own when dedicated. Written by the steward: which cluster a database sits on is an operational fact, and a customer who could choose it could choose somebody else's.
    pub cluster_name: String,
    /// The database inside that cluster. Generated, never chosen: a name a customer picks is a name they can collide with.
    pub database_name: String,
    /// The role the environment connects as. Owns its own database and nothing else on the cluster.
    pub role_name: String,
    /// Whether this has a cluster to itself. A paid upgrade, handled by the same operator, so moving is a migration rather than a rebuild.
    pub dedicated: bool,
    /// How long its backups are kept. Seven on entry tiers, thirty on paid.
    pub retention_days: i32,
    /// Why provisioning or restoring stopped, in words a customer can act on.
    pub failure_reason: Option<String>,
    /// First time it accepted a connection. Billing starts here rather than at request, because a database nobody can reach is not one they have.
    pub available_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    /// Set when soft-deleted; excluded from every default query.
    pub deleted_at: Option<DateTime<Utc>>,
}

impl Datastore {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "datastores";
}

/// One recorded backup. A row here is a claim that something restorable exists in object storage; the restore is what proves it, which is why the platform's own drills are scheduled rather than intended.
///
/// Table: `datastore_backups`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatastoreBackup {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub datastore_id: Uuid,
    pub kind: BackupKind,
    /// Where it is in object storage. Prefixed by datastore so one customer's backups are a listing rather than a scan.
    pub object_key: String,
    #[serde(with = "crate::wire::bigint")]
    pub size_bytes: i64,
    pub started_at: DateTime<Utc>,
    /// Null while it is still running, and for one that never finished. An incomplete backup is not a backup and must never be offered as a restore point.
    pub completed_at: Option<DateTime<Utc>>,
    pub failure_reason: Option<String>,
    /// When retention removes it. Stored rather than computed, so a tier change does not silently shorten the life of a backup already taken.
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

impl DatastoreBackup {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "datastore_backups";
}

/// A restore, as its own record rather than a field on the datastore. Restores are the one operation customers perform while frightened, and the history of who restored what to which point is the thing they will ask for afterwards.
///
/// Table: `datastore_restores`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DatastoreRestore {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// What was restored from. Kept even after that datastore is gone.
    pub source_datastore_id: Uuid,
    /// What was restored into. Always a different datastore: a restore that overwrites the only copy is not recoverable, so the platform restores into a new one and lets the customer switch.
    pub target_datastore_id: Uuid,
    /// The base backup used. Null for a recovery to a point in time reached through WAL alone.
    pub backup_id: Option<Uuid>,
    /// The moment in the past being restored to.
    pub recovery_target: DateTime<Utc>,
    pub requested_by_user_id: Option<Uuid>,
    pub started_at: DateTime<Utc>,
    pub completed_at: Option<DateTime<Utc>>,
    pub failure_reason: Option<String>,
    pub created_at: DateTime<Utc>,
}

impl DatastoreRestore {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "datastore_restores";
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
    /// The page a release must answer before it is switched to; empty for none.
    pub release_check_path: String,
}

impl Revision {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "revisions";
}

/// The temporary databases and caches a release is checked with, in place of the real ones. Written before anything is created, so a copy of a customer's data is never forgotten.
///
/// Table: `release_check_data`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReleaseCheckData {
    pub deployment_id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    pub region: String,
    pub started_at: DateTime<Utc>,
    /// When the check could start. Its time is counted from here.
    pub ready_at: Option<DateTime<Utc>>,
    /// Why the copies could not be made, in words a customer can act on.
    pub failure_reason: Option<String>,
    /// With `failure_reason`: the data can never be copied as it is, so trying again cannot help.
    pub refused: bool,
    /// When everything made for it had been deleted.
    pub removed_at: Option<DateTime<Utc>>,
}

impl ReleaseCheckData {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "release_check_data";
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
    /// Why the pod is in this phase, when Kubernetes says: a container's waiting reason and message. The one thing a developer needs when a deploy will not go ready.
    pub detail: Option<String>,
    pub started_at: DateTime<Utc>,
    /// Last reconcile that saw this pod. Stale rows are how a missed deletion is noticed.
    pub last_seen_at: DateTime<Utc>,
    /// When this pod first passed its readiness probe. The far end of a wake measurement; set once and never moved, so a later restart does not rewrite how long the wake took.
    pub ready_at: Option<DateTime<Utc>>,
    pub stopped_at: Option<DateTime<Utc>>,
    /// Set on a copy started to check a deployment, which gets no traffic.
    pub checking_deployment_id: Option<Uuid>,
}

impl Replica {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "replicas";
}

/// One stretch of time an environment spent asleep, and what it cost to bring it back. Recorded for every sleep rather than sampled, because when a customer says it was slow once, the answer has to be a record and not a shrug.
///
/// Table: `sleep_windows`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SleepWindow {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    /// When the last replica went away.
    pub slept_at: DateTime<Utc>,
    /// When the first replica of the wake was observed. Null while still asleep.
    pub woke_at: Option<DateTime<Utc>>,
    pub wake_trigger: Option<WakeTrigger>,
    /// From the wake starting to the first replica passing its readiness probe. The number this feature is judged on, measured rather than estimated — and null when the pod never became ready, because a failed wake is not a fast one.
    pub wake_latency_ms: Option<i32>,
    pub created_at: DateTime<Utc>,
}

impl SleepWindow {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "sleep_windows";
}

/// A GitHub App installation a workspace has connected. A GitHub App rather than an OAuth token on purpose: access is per-repository and controlled by the customer, it survives the connecting person leaving the workspace, and the tokens it mints are short-lived.
///
/// Table: `github_installations`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GithubInstallation {
    pub id: Uuid,
    pub workspace_id: Uuid,
    /// GitHub's numeric installation id.
    pub installation_id: String,
    /// The user or organisation the app is installed on.
    pub account_login: String,
    /// 'User' or 'Organization', as GitHub reports it.
    pub account_type: String,
    pub connected_by_user_id: Option<Uuid>,
    /// Set when GitHub reports the installation suspended; tokens stop working.
    pub suspended_at: Option<DateTime<Utc>>,
    /// Set when the installation is deleted on GitHub. Kept rather than deleted so a project still shows why it stopped building.
    pub removed_at: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl GithubInstallation {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "github_installations";
}

/// One attempt to make an environment run new code, and the thing a developer watches. Separate from the revision it produces: a deployment is an event with a duration and a log, a revision is an immutable result, and most failed deployments never produce one.
///
/// Table: `deployments`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deployment {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub environment_id: Uuid,
    pub trigger: DeploymentTrigger,
    pub status: DeploymentStatus,
    pub source_branch: String,
    /// The full commit SHA built. Empty until the repository has been read.
    pub source_commit: String,
    /// The commit subject, for the dashboard. Empty when unknown.
    pub source_message: String,
    pub builder: Builder,
    pub framework: Framework,
    /// Subdirectory built; empty string for the repository root.
    pub root_directory: String,
    /// Set once an image exists. Null for every deployment that failed before publishing.
    pub artifact_id: Option<Uuid>,
    /// The shape detection worked out: processes, sizes, start command. Created by the builder alongside the artifact, and snapshotted into the revision at release.
    pub runtime_profile_id: Option<Uuid>,
    /// Set once the artifact has been bound into a revision.
    pub revision_id: Option<Uuid>,
    /// The Kubernetes Job running the build, so it can be found and cancelled.
    pub job_name: Option<String>,
    /// One line, written for the developer rather than quoting an internal error.
    pub failure_reason: Option<String>,
    pub queued_at: DateTime<Utc>,
    /// When the builder claimed this attempt.
    pub started_at: Option<DateTime<Utc>>,
    /// When the attempt reached live or failed, which is after the release step has waited for a readiness probe.
    pub finished_at: Option<DateTime<Utc>>,
    /// When the build Job was created.
    pub build_started_at: Option<DateTime<Utc>>,
    /// When the build Job stopped, successfully or not. Build minutes are metered on this window rather than on started_at to finished_at, so a customer is not charged build rates for the release step waiting.
    pub build_finished_at: Option<DateTime<Utc>>,
    /// How many times a builder has picked this up after another stopped partway.
    pub takeovers: i32,
    /// When the environment was switched to it. Null until it has passed its check.
    pub switched_at: Option<DateTime<Utc>>,
    /// The revision that was live when this passed its check, and is tried on the data this changed. Null if that was not needed.
    pub previous_revision_id: Option<Uuid>,
    /// When trying `previous_revision_id` began. Its time is counted from here.
    pub previous_tested_at: Option<DateTime<Utc>>,
    /// Failed because `previous_revision_id` did not work on the data this changed, so a rollback might not either. It may be released anyway.
    pub breaks_previous: bool,
    /// Who chose to release this although it had broken the previous revision. That is then not tried.
    pub released_anyway_by_user_id: Option<Uuid>,
    /// What it failed at. Null for one that has not failed, or that failed before this was recorded.
    pub failure_kind: Option<DeploymentFailureKind>,
    /// Started by the release step itself, to run earlier code with newer variables. It going live does not mean that a release that failed has been fixed.
    pub automatic: bool,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl Deployment {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "deployments";
}

/// One line of build output. Append-only, and redacted before it is written: a build log is the most common way a credential committed by accident becomes permanent.
///
/// Table: `deployment_log_lines`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeploymentLogLine {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub deployment_id: Uuid,
    /// Monotonic per deployment. Ordering by timestamp alone loses lines emitted in the same millisecond.
    pub sequence: i32,
    pub stream: LogStream,
    pub message: String,
    pub at: DateTime<Utc>,
}

impl DeploymentLogLine {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "deployment_log_lines";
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

/// One minute of one billable resource, append-only. Unique on (subject_id, resource, minute_start): a meter that restarts and re-reads a minute it already accrued writes nothing, which is the only idempotency property that matters here. No updated_at and no deletion — a tick is a fact about a minute that has already happened.
///
/// Table: `usage_ticks`
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageTick {
    pub id: Uuid,
    pub workspace_id: Uuid,
    pub subject_kind: UsageSubject,
    /// The replica, deployment, volume, datastore or environment this minute is counted against.
    pub subject_id: Uuid,
    /// Set whenever the usage belongs to one, which is everything except a build. Denormalised on purpose: every dashboard query groups by it, and joining through four tables to find it would make the one query a customer waits on the slowest.
    pub environment_id: Option<Uuid>,
    pub resource: BillableResource,
    /// Truncated to the minute, UTC. Half-open: this tick covers [minute_start, minute_start + 1 minute).
    pub minute_start: DateTime<Utc>,
    /// How many units. One for a resource charged per minute; the GB count for storage.
    #[serde(with = "crate::wire::bigint")]
    pub quantity: i64,
    /// What one unit is, copied from the rate. Present so a tick can be read without the price list that produced it.
    pub unit: String,
    /// The rate applied, captured at accrual rather than referenced. Rates change; history must not.
    #[serde(with = "crate::wire::bigint")]
    pub rate_micropesewas: i64,
    /// quantity x rate. Stored rather than computed so a reprice cannot silently rewrite what a past minute cost.
    #[serde(with = "crate::wire::bigint")]
    pub amount_micropesewas: i64,
    /// The resource shape the rate was chosen by: a process size for compute. Null when the resource has one rate.
    pub shape: Option<String>,
    /// When the meter wrote it, which is after the minute it describes.
    pub created_at: DateTime<Utc>,
    /// When the treasury settled it; null until then. The only column that ever changes.
    pub settled_at: Option<DateTime<Utc>>,
}

impl UsageTick {
    /// The Postgres table backing this entity.
    pub const TABLE: &'static str = "usage_ticks";
}

/// One published rate. Amounts are micropesewas; see `spec.ts` for why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    pub resource: BillableResource,
    pub shape: Option<&'static str>,
    pub unit: &'static str,
    /// How the rate is quoted to a person; see `spec.ts`.
    pub quoted_per: &'static str,
    pub micropesewas: i64,
    /// False when the rate is published but nothing accrues it yet.
    pub metered: bool,
}

/// The price list.
///
/// The same table the dashboard projects a cedi figure from, so the amount
/// recorded on a tick and the amount shown to a customer cannot disagree.
pub const RATES: [Rate; 21] = [
    Rate {
        resource: BillableResource::ProcessCompute,
        shape: Some("nano"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 69444,
        metered: true,
    },
    Rate {
        resource: BillableResource::ProcessCompute,
        shape: Some("micro"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 138889,
        metered: true,
    },
    Rate {
        resource: BillableResource::ProcessCompute,
        shape: Some("small"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 277778,
        metered: true,
    },
    Rate {
        resource: BillableResource::ProcessCompute,
        shape: Some("medium"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 555556,
        metered: true,
    },
    Rate {
        resource: BillableResource::ProcessCompute,
        shape: Some("large"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 1111111,
        metered: true,
    },
    Rate {
        resource: BillableResource::BuildMinutes,
        shape: None,
        unit: "minute",
        quoted_per: "minute",
        micropesewas: 3000000,
        metered: true,
    },
    Rate {
        resource: BillableResource::PersistentVolume,
        shape: None,
        unit: "gb_minute",
        quoted_per: "gb_month",
        micropesewas: 3472,
        metered: false,
    },
    Rate {
        resource: BillableResource::ManagedDatabase,
        shape: Some("nano"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 69444,
        metered: true,
    },
    Rate {
        resource: BillableResource::ManagedDatabase,
        shape: Some("micro"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 138889,
        metered: true,
    },
    Rate {
        resource: BillableResource::ManagedDatabase,
        shape: Some("small"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 277778,
        metered: true,
    },
    Rate {
        resource: BillableResource::ManagedDatabase,
        shape: Some("medium"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 555556,
        metered: true,
    },
    Rate {
        resource: BillableResource::ManagedDatabase,
        shape: Some("large"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 1111111,
        metered: true,
    },
    Rate {
        resource: BillableResource::ManagedCache,
        shape: Some("nano"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 69444,
        metered: true,
    },
    Rate {
        resource: BillableResource::ManagedCache,
        shape: Some("micro"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 138889,
        metered: true,
    },
    Rate {
        resource: BillableResource::ManagedCache,
        shape: Some("small"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 277778,
        metered: true,
    },
    Rate {
        resource: BillableResource::EgressBandwidth,
        shape: None,
        unit: "gb",
        quoted_per: "gb",
        micropesewas: 60000000,
        metered: false,
    },
    Rate {
        resource: BillableResource::ReservedCapacity,
        shape: Some("nano"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 69444,
        metered: true,
    },
    Rate {
        resource: BillableResource::ReservedCapacity,
        shape: Some("micro"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 138889,
        metered: true,
    },
    Rate {
        resource: BillableResource::ReservedCapacity,
        shape: Some("small"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 277778,
        metered: true,
    },
    Rate {
        resource: BillableResource::ReservedCapacity,
        shape: Some("medium"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 555556,
        metered: true,
    },
    Rate {
        resource: BillableResource::ReservedCapacity,
        shape: Some("large"),
        unit: "minute",
        quoted_per: "month",
        micropesewas: 1111111,
        metered: true,
    },
];
