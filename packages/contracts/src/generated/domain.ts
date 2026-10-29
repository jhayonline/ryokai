// Generated from packages/contracts/src/domain.ts. Do not edit by hand.
// Run `bun run generate` at the repository root after changing the contract.
// Source: src/domain.ts


// Lifecycle of a tenant.
export const WORKSPACE_STATUS = ["active", "suspended", "closed"] as const;
export type WorkspaceStatus = (typeof WORKSPACE_STATUS)[number];
/**
 * - `suspended` — Compute stopped; all data retained.
 * - `closed` — Closed by the owner; awaiting data reclamation.
 */
export const WORKSPACE_STATUS_DOC = WORKSPACE_STATUS;

// A member's authority within a workspace. Ordered least to most privileged.
export const MEMBER_ROLE = ["observer", "engineer", "maintainer", "owner"] as const;
export type MemberRole = (typeof MEMBER_ROLE)[number];
/**
 * - `observer` — Read-only. Never sees secret values.
 * - `engineer` — Deploy, roll back, read secrets.
 * - `maintainer` — Settings, secrets, domains, members.
 * - `owner` — Billing and workspace deletion. At least one per workspace.
 */
export const MEMBER_ROLE_DOC = MEMBER_ROLE;

// Source control host backing a project.
export const GIT_PROVIDER = ["github"] as const;
export type GitProvider = (typeof GIT_PROVIDER)[number];

// What an environment is for. Determines URL shape and lifecycle.
export const ENVIRONMENT_KIND = ["production", "preview"] as const;
export type EnvironmentKind = (typeof ENVIRONMENT_KIND)[number];
/**
 * - `preview` — Created per pull request, torn down on merge or close.
 */
export const ENVIRONMENT_KIND_DOC = ENVIRONMENT_KIND;

// Observed runtime state, written by the workers and read by the dashboard.
export const ENVIRONMENT_STATUS = ["created", "deploying", "running", "sleeping", "suspended", "failed", "archived"] as const;
export type EnvironmentStatus = (typeof ENVIRONMENT_STATUS)[number];
/**
 * - `created` — Exists, never deployed.
 * - `sleeping` — Scaled to zero on idle. No compute charge accruing.
 * - `suspended` — Stopped for zero balance or a spending limit. Data retained.
 * - `failed` — Last deployment failed; the previous revision may still serve.
 */
export const ENVIRONMENT_STATUS_DOC = ENVIRONMENT_STATUS;

// What a process in a runtime profile is for. Only a web process can be woken by a request, which is why only a web process is ever eligible to sleep.
export const PROCESS_TYPE = ["web", "worker", "scheduler"] as const;
export type ProcessType = (typeof PROCESS_TYPE)[number];
/**
 * - `web` — Serves HTTP through the platform edge.
 * - `worker` — Background work. No request exists to wake it, so it never sleeps.
 * - `scheduler` — Periodic work. Never sleeps.
 */
export const PROCESS_TYPE_DOC = PROCESS_TYPE;

// A named compute size. Named rather than numeric so pricing is a table in cedis per hour, and so changing what a size means is one migration rather than a reprice of every environment.
export const PROCESS_SIZE = ["nano", "micro", "small", "medium", "large"] as const;
export type ProcessSize = (typeof PROCESS_SIZE)[number];
/**
 * - `nano` — 256 MB, 0.1 vCPU.
 * - `micro` — 512 MB, 0.25 vCPU.
 * - `small` — 1 GB, 0.5 vCPU.
 * - `medium` — 2 GB, 1 vCPU.
 * - `large` — 4 GB, 2 vCPU.
 */
export const PROCESS_SIZE_DOC = PROCESS_SIZE;

// Where an attempt to deploy has reached. This is the state a developer watches, so the names are the ones shown to them rather than internal stages.
export const DEPLOYMENT_STATUS = ["queued", "detecting", "building", "publishing", "releasing", "live", "failed", "cancelled"] as const;
export type DeploymentStatus = (typeof DEPLOYMENT_STATUS)[number];
/**
 * - `queued` — Accepted, waiting for a builder.
 * - `detecting` — Reading the repository to work out how to build it.
 * - `publishing` — Pushing the image to the registry.
 * - `releasing` — Creating the revision and handing it to the controller.
 * - `live` — Serving.
 * - `cancelled` — Stopped by a person, or superseded by a newer commit.
 */
export const DEPLOYMENT_STATUS_DOC = DEPLOYMENT_STATUS;

// What caused this attempt. Kept because 'why did this deploy at 3am' is a question support gets.
export const DEPLOYMENT_TRIGGER = ["push", "manual", "rollback", "api"] as const;
export type DeploymentTrigger = (typeof DEPLOYMENT_TRIGGER)[number];
/**
 * - `push` — A commit arrived on the environment's branch.
 * - `manual` — Someone pressed deploy.
 * - `rollback` — An earlier revision was promoted; no build runs.
 */
export const DEPLOYMENT_TRIGGER_DOC = DEPLOYMENT_TRIGGER;

// How an image is produced.
export const BUILDER = ["buildpack", "dockerfile"] as const;
export type Builder = (typeof BUILDER)[number];
/**
 * - `buildpack` — Cloud Native Buildpacks. The default, and what makes a deploy need no configuration.
 * - `dockerfile` — The repository's own Dockerfile. Always wins when present: a developer who wrote one has already made the decision.
 */
export const BUILDER_DOC = BUILDER;

// What detection concluded the repository is. Shown to the developer before the first deploy and editable, because a wrong guess is a product bug and they should not have to live with it.
export const FRAMEWORK = ["nextjs", "nuxt", "laravel", "django", "rails", "go", "node", "static", "dockerfile", "unknown"] as const;
export type Framework = (typeof FRAMEWORK)[number];
/**
 * - `node` — A package.json with a start script and no more specific signal.
 * - `static` — No server process. Served by the edge, so it has no compute charge and never cold-starts.
 * - `dockerfile` — The repository builds itself.
 * - `unknown` — Nothing matched. The developer is asked rather than guessed at.
 */
export const FRAMEWORK_DOC = FRAMEWORK;

// Which stream a build log line came from.
export const LOG_STREAM = ["stdout", "stderr", "platform"] as const;
export type LogStream = (typeof LOG_STREAM)[number];
/**
 * - `platform` — Ryokai's own commentary, not the builder's.
 */
export const LOG_STREAM_DOC = LOG_STREAM;

// Observed state of one pod, as the controller last saw it. Named for the platform rather than mirroring Kubernetes verbatim, so a change upstream does not become a change to the API.
export const REPLICA_PHASE = ["pending", "starting", "ready", "unhealthy", "stopped"] as const;
export type ReplicaPhase = (typeof REPLICA_PHASE)[number];
/**
 * - `pending` — Scheduled, not yet running.
 * - `starting` — Running but not yet passing its readiness probe.
 * - `ready` — Serving.
 * - `unhealthy` — Running and failing its probe.
 * - `stopped` — Gone. Kept for the usage it accrued.
 */
export const REPLICA_PHASE_DOC = REPLICA_PHASE;

// What ended a sleep. Recorded because the answer to "why did it take four seconds" depends on it: a request wake is a cold start a customer felt, and a deploy wake is one nobody was waiting on.
export const WAKE_TRIGGER = ["request", "deploy", "manual", "resumed"] as const;
export type WakeTrigger = (typeof WAKE_TRIGGER)[number];
/**
 * - `request` — Somebody asked for the application. The only wake whose latency a customer experienced.
 * - `deploy` — A new revision went out. The environment would have started anyway.
 * - `manual` — Woken from the dashboard, usually to look at something.
 * - `resumed` — A top-up or a raised limit un-suspended the workspace.
 */
export const WAKE_TRIGGER_DOC = WAKE_TRIGGER;

// Why an environment will not sleep. Named rather than left as a false boolean, because the dashboard has to tell a customer which rule applies before they deploy — "not eligible" on its own invites a support ticket.
export const SLEEP_BLOCKER = ["eligible", "not_web", "replica_floor", "always_warm", "profile_disabled"] as const;
export type SleepBlocker = (typeof SLEEP_BLOCKER)[number];
/**
 * - `eligible` — Nothing is stopping it. It will sleep when idle.
 * - `not_web` — A worker or a scheduler. No request exists that could wake it.
 * - `replica_floor` — The process is configured to keep at least one replica running.
 * - `always_warm` — Reserved capacity, bought deliberately. Charged whether or not a request arrives, which is the point.
 * - `profile_disabled` — Sleeping is switched off for this runtime profile.
 */
export const SLEEP_BLOCKER_DOC = SLEEP_BLOCKER;

// What moved money in a wallet. The ledger is append-only and the balance is its sum, so correcting a mistake means adding an entry rather than editing one — which is why there is a kind for reversing and none for deleting.
export const LEDGER_KIND = ["topup", "usage_debit", "adjustment", "refund", "reversal"] as const;
export type LedgerKind = (typeof LEDGER_KIND)[number];
/**
 * - `topup` — Money in, against a settled payment. Carries the provider reference it was credited for.
 * - `usage_debit` — Money out, settling a window of accrued usage ticks. Carries the window it covers.
 * - `adjustment` — A support credit or correction, with an actor and a reason. Mirrored to the audit log.
 * - `refund` — Money returned to the customer through the payment provider.
 * - `reversal` — Undoes an earlier entry, naming it. A charge-back or a mistaken credit.
 */
export const LEDGER_KIND_DOC = LEDGER_KIND;

// Where a payment attempt has reached. Mobile money confirmation takes tens of seconds, so pending is a state a customer actually sits in and watches, not a transient one.
export const TOP_UP_STATUS = ["pending", "succeeded", "failed", "abandoned"] as const;
export type TopUpStatus = (typeof TOP_UP_STATUS)[number];
/**
 * - `pending` — Initiated with the provider; waiting on the customer and the network.
 * - `succeeded` — The provider confirmed it by webhook. Only this credits the wallet.
 * - `failed` — The provider said no: declined, insufficient funds, wrong PIN, timed out.
 * - `abandoned` — No outcome arrived before the attempt expired. Distinct from failed, because the money may still move and a late webhook must still be honoured.
 */
export const TOP_UP_STATUS_DOC = TOP_UP_STATUS;

// How a customer paid. Every method is a channel of one aggregator rather than its own integration, so adding a second aggregator — or a channel an existing one switches on — is configuration instead of a rewrite. Which of these a deployment can actually offer is the provider's to declare; the list here is what the platform can represent.
export const PAYMENT_CHANNEL = ["mtn_momo", "telecel_cash", "at_money", "card", "bank_transfer"] as const;
export type PaymentChannel = (typeof PAYMENT_CHANNEL)[number];
/**
 * - `mtn_momo` — MTN Mobile Money.
 * - `telecel_cash` — Telecel Cash, formerly Vodafone Cash.
 * - `at_money` — AT Money, formerly AirtelTigo Money.
 * - `card` — Visa or Mastercard, from a Ghanaian bank as readily as a foreign one. Plenty of people here keep their money in a bank rather than on a phone, and a debit card is how that money reaches us.
 * - `bank_transfer` — Straight from a bank account, without a card. Offered only where the aggregator supports it — the platform can represent it everywhere; Paystack settles it in some markets and not others.
 */
export const PAYMENT_CHANNEL_DOC = PAYMENT_CHANNEL;

// What the customer asked to happen when their spending limit is reached. Chosen explicitly when the rule is created rather than defaulted silently, because one of these stops their application.
export const BUDGET_ACTION = ["notify", "notify_and_stop"] as const;
export type BudgetAction = (typeof BUDGET_ACTION)[number];
/**
 * - `notify` — Tell them and keep running.
 * - `notify_and_stop` — Tell them and scale compute to zero. Data is retained.
 */
export const BUDGET_ACTION_DOC = BUDGET_ACTION;

// Something usage is counted against. Every rate in the price list prices exactly one of these, and every usage tick accrues exactly one. Values exist here before anything accrues them, because the price list is published to a customer before a deploy and must be complete.
export const BILLABLE_RESOURCE = ["process_compute", "persistent_volume", "managed_database", "managed_cache", "egress_bandwidth", "build_minutes", "reserved_capacity"] as const;
export type BillableResource = (typeof BILLABLE_RESOURCE)[number];
/**
 * - `process_compute` — A replica running, per minute, priced by its size. Not charged while an environment is asleep, which is the whole point of the sleep.
 * - `persistent_volume` — Attached storage, per GB-minute. Charged while an environment sleeps — the disclosure before deploy says so, because it is the surprise a prepaid customer would otherwise find on their own.
 * - `managed_database` — A provisioned relational database, per minute by size. Charged while asleep: it is still holding the data.
 * - `managed_cache` — A provisioned cache, per minute by size. Separate from a database because an invoice that calls a cache a database is an invoice nobody can check.
 * - `egress_bandwidth` — Bytes served to the internet, per GB.
 * - `build_minutes` — A build Job running, per minute. Not attributable to a sleeping environment because a build is not an environment.
 * - `reserved_capacity` — An always-warm replica floor, held whether or not a request arrives. Charged always, which is what the customer is buying.
 */
export const BILLABLE_RESOURCE_DOC = BILLABLE_RESOURCE;

// Whether a customer has proved they own a hostname. Proof comes before the platform will serve the name at all — otherwise one customer could claim a hostname another is already using and have it activate the moment DNS pointed here.
export const VERIFICATION_STATUS = ["pending", "verified", "failed"] as const;
export type VerificationStatus = (typeof VERIFICATION_STATUS)[number];
/**
 * - `pending` — The record has not been seen yet. The usual state for the first few minutes, and for as long as a registrar takes.
 * - `verified` — The TXT record was found and matched.
 * - `failed` — Looked for long enough to stop looking. The reason is recorded and the customer can ask again.
 */
export const VERIFICATION_STATUS_DOC = VERIFICATION_STATUS;

// Where a hostname's certificate has got to. Separate from verification because the two fail for different reasons and a customer needs to know which: a missing TXT record is their registrar, a stalled certificate is ours.
export const CERTIFICATE_STATUS = ["none", "issuing", "issued", "failed"] as const;
export type CertificateStatus = (typeof CERTIFICATE_STATUS)[number];
/**
 * - `none` — Not asked for yet. A hostname gets a certificate once it is verified, not before.
 * - `issuing` — Asked for. The authority still has to reach the name over HTTP, so this waits on the customer's own DNS as well.
 * - `issued` — Served over HTTPS.
 * - `failed` — The authority refused or could not reach the name.
 */
export const CERTIFICATE_STATUS_DOC = CERTIFICATE_STATUS;

// What a managed datastore actually runs. Two, deliberately: one relational store and one cache covers what a web application needs, and every engine added is an operator to patch, a backup path to test and a restore drill to run.
export const DATASTORE_ENGINE = ["postgres", "valkey"] as const;
export type DatastoreEngine = (typeof DATASTORE_ENGINE)[number];
/**
 * - `postgres` — PostgreSQL, provisioned by CloudNativePG as a database and role on a shared hardened cluster.
 * - `valkey` — Valkey, for cache and queues. No point-in-time recovery: a cache that cannot be rebuilt from its source is not a cache.
 */
export const DATASTORE_ENGINE_DOC = DATASTORE_ENGINE;

// Where a datastore is in its life. Distinct from an environment's status because a database outlives the application in front of it: deleting the environment must never be what deletes the data.
export const DATASTORE_STATUS = ["requested", "provisioning", "available", "restoring", "failed", "deleting"] as const;
export type DatastoreStatus = (typeof DATASTORE_STATUS)[number];
/**
 * - `requested` — Written by the dashboard; nothing provisioned yet.
 * - `provisioning` — The steward is creating the database and its role.
 * - `available` — Connectable, and its connection string is in the environment's secret.
 * - `restoring` — Being rebuilt from a backup. Connectable only when it finishes, because a half-restored database that accepts writes is worse than one that refuses them.
 * - `failed` — Provisioning or restoring did not complete. The reason is recorded; nothing is cleaned up automatically, because a half-made database may still hold the only copy of something.
 * - `deleting` — Being torn down after the customer asked. Backups outlive this by their retention.
 */
export const DATASTORE_STATUS_DOC = DATASTORE_STATUS;

// How a backup came to exist. Recorded because a restore drill that only ever exercises manual backups has not tested the nightly ones, which are the only kind that exists at three in the morning.
export const BACKUP_KIND = ["scheduled", "manual", "pre_restore"] as const;
export type BackupKind = (typeof BACKUP_KIND)[number];
/**
 * - `scheduled` — The nightly base backup.
 * - `manual` — Asked for by a customer, usually before doing something frightening.
 * - `pre_restore` — Taken automatically of a datastore about to be overwritten by a restore. A restore to the wrong point is recoverable; a restore over the only copy is not.
 */
export const BACKUP_KIND_DOC = BACKUP_KIND;

// What kind of thing a usage tick's subject is. Needed because the uniqueness that makes accrual idempotent is on the subject, and the subject is not always an environment: two replicas of different sizes running in the same minute are two ticks, so the subject of compute is the replica.
export const USAGE_SUBJECT = ["replica", "deployment", "volume", "datastore", "environment"] as const;
export type UsageSubject = (typeof USAGE_SUBJECT)[number];
/**
 * - `replica` — One pod. The subject of process compute.
 * - `deployment` — One build attempt. The subject of build minutes.
 * - `volume` — One persistent volume.
 * - `datastore` — One managed database or cache.
 * - `environment` — The environment itself, for anything measured in aggregate — egress is counted at the edge and cannot be attributed to a pod.
 */
export const USAGE_SUBJECT_DOC = USAGE_SUBJECT;

/**
 * The tenant. Owns the wallet, the team and the projects. Every tenant-scoped query is bounded by a workspace.
 * @table workspaces
 */
export interface Workspace {
  id: string;
  name: string;
  /** Lowercase, used in default hostnames. Globally unique. */
  slug: string;
  status: WorkspaceStatus;
  createdAt: string;
  updatedAt: string;
  /** Set when soft-deleted; excluded from every default query. */
  deletedAt: string | null;
}

/**
 * An identity. A user belongs to zero or more workspaces through members. Credentials deliberately do not appear in this contract: the password hash lives in the database and never crosses the API boundary.
 * @table users
 */
export interface User {
  id: string;
  /** Lowercased on write. Globally unique. */
  email: string;
  name: string;
  emailVerifiedAt: string | null;
  createdAt: string;
  updatedAt: string;
  /** Set when soft-deleted; excluded from every default query. */
  deletedAt: string | null;
}

/**
 * A user's place in a workspace. One row per user per workspace.
 * @table members
 */
export interface Member {
  id: string;
  workspaceId: string;
  userId: string;
  role: MemberRole;
  /** Null for the workspace creator. */
  invitedByUserId: string | null;
  /** Null while an invitation is outstanding. */
  acceptedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/**
 * A workspace's prepaid balance. Amounts are integer pesewas; there is no floating point anywhere in the money path. The balance is a cached rollup of the ledger and is reconciled against it on a schedule.
 * @table wallets
 */
export interface Wallet {
  id: string;
  workspaceId: string;
  /** ISO 4217. 'GHS' today; present so a second currency is not a migration. */
  currency: string;
  balancePesewas: string;
  /** Notify at or below this balance. Customer-configurable. */
  lowBalanceThresholdPesewas: string;
  /** Accrued usage too small to be a whole pesewa yet. Carried rather than rounded away, so settling every minute separately and settling an hour at once reach the same total. */
  unsettledMicropesewas: string;
  /** The last minute whose usage has been turned into a debit. The settlement window starts after it. */
  usageSettledThrough: string | null;
  /** Last time the balance was verified against the ledger. */
  balanceReconciledAt: string | null;
  /** Throttles the low-balance message, so a draining wallet does not write hourly. */
  lowBalanceNotifiedAt: string | null;
  /** When compute was stopped for a zero balance. Data is retained; this is reversible by a top-up. */
  suspendedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/**
 * One movement of money in a wallet, append-only. The balance is the sum of these, and a scheduled reconciliation recomputes it rather than trusting the cached total — a wallet whose balance has silently diverged from its history cannot be explained to a customer, and is the one class of bug that destroys trust in a prepaid product permanently.
 * @table ledger_entries
 */
export interface LedgerEntry {
  id: string;
  workspaceId: string;
  walletId: string;
  kind: LedgerKind;
  /** Signed. Positive puts money in, negative takes it out, and the sign is carried here rather than inferred from the kind so a sum is a sum. */
  amountPesewas: string;
  /** The wallet's balance once this entry was applied, written under the same lock. Makes a statement readable, and makes the exact entry where drift began findable. */
  balanceAfterPesewas: string;
  /** The payment this credit came from. */
  topUpId: string | null;
  /** For a usage debit: the first minute settled, inclusive. */
  periodStart: string | null;
  /** For a usage debit: the last minute settled, inclusive. Unique with the wallet and kind, so a retried settlement cannot debit a window twice. */
  periodEnd: string | null;
  /** The entry this one undoes. */
  reversesEntryId: string | null;
  /** Who made an adjustment. Null when the platform did it. */
  actorUserId: string | null;
  /** Why, for anything a person did by hand. */
  reason: string | null;
  createdAt: string;
}

/**
 * One attempt to put money in a wallet. Unique on the provider's reference, because providers retry their webhooks and a retried top-up must not credit twice. The webhook is the source of truth, not the browser redirect — customers close tabs.
 * @table top_ups
 */
export interface TopUp {
  id: string;
  workspaceId: string;
  walletId: string;
  /** Which aggregator. Present so a second one is configuration rather than a migration. */
  provider: string;
  /** The provider's own id for this transaction. Unique per provider; this is the idempotency key. */
  providerReference: string;
  channel: PaymentChannel;
  status: TopUpStatus;
  /** What the customer asked to add, and what is credited on success. */
  amountPesewas: string;
  /** What the provider and the levies took, shown in the flow. A customer who tops up GHS 50 and sees GHS 50 credited while their phone says something else will open a ticket. */
  feePesewas: string;
  /** The last digits of the paying number or card. Never the whole number. */
  accountHint: string | null;
  /** What the provider said, in their words, for support to quote back. */
  failureReason: string | null;
  initiatedByUserId: string | null;
  createdAt: string;
  updatedAt: string;
  /** When the provider confirmed it. */
  settledAt: string | null;
}

/**
 * A spending limit for a calendar month, and what the customer asked to happen when it is reached. One per workspace: a second limit with a different action is a question about which one wins, and that question has no good answer.
 * @table budget_rules
 */
export interface BudgetRule {
  id: string;
  workspaceId: string;
  /** Spend in the current calendar month that triggers the action. */
  limitPesewas: string;
  action: BudgetAction;
  /** When the customer was last told this rule was reached. Throttles the message. */
  notifiedAt: string | null;
  /** When the action was last applied. Cleared at the start of a month. */
  triggeredAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/**
 * A connected repository. Holds what every environment of it shares; the deployable unit is the environment, not the project.
 * @table projects
 */
export interface Project {
  id: string;
  workspaceId: string;
  name: string;
  /** Lowercase, used in default hostnames. Unique within a workspace. */
  slug: string;
  createdAt: string;
  updatedAt: string;
  /** Set when soft-deleted; excluded from every default query. */
  deletedAt: string | null;
}

/**
 * Where a project's code comes from. One per project.
 * @table git_sources
 */
export interface GitSource {
  id: string;
  projectId: string;
  /** Denormalised from the project so tenant isolation never needs a join. */
  workspaceId: string;
  provider: GitProvider;
  /** Provider's installation identifier, not a user token. */
  installationId: string;
  /** Provider's stable numeric repository id. Survives a rename. */
  repositoryId: string;
  /** owner/name, for display. May go stale after a rename. */
  repositoryFullName: string;
  defaultBranch: string;
  createdAt: string;
  updatedAt: string;
}

/**
 * A running copy of a project, and the unit that has a URL, secrets, a database and a bill.
 * @table environments
 */
export interface Environment {
  id: string;
  projectId: string;
  /** Denormalised from the project so tenant isolation and billing never need a join. */
  workspaceId: string;
  /** 'production', or the branch slug for a preview. */
  name: string;
  kind: EnvironmentKind;
  status: EnvironmentStatus;
  /** The branch that deploys here. */
  branch: string;
  /** Subdirectory to build from; empty string for the repository root. */
  rootDirectory: string;
  /** Where this environment runs. Set at creation, immutable. */
  region: string;
  /** The hostname this environment is served on. Written by the controller, which derives it, so the dashboard and the Ingress can never disagree about the URL. Empty until first reconciled. */
  hostname: string;
  /** Whether this environment may sleep, and why not when it may not. The warden decides and writes it; everything else reads it, so the rule lives in one place rather than in two that drift apart. */
  sleepBlocker: SleepBlocker;
  /** The revision currently meant to be serving. Null before the first deploy. Set by a deploy or a rollback; the controller makes the cluster match it. */
  activeRevisionId: string | null;
  createdAt: string;
  updatedAt: string;
  /** Set when soft-deleted; excluded from every default query. */
  deletedAt: string | null;
}

/**
 * A built container image. Referenced by digest, never by tag: a tag can be moved, and a revision that cannot be reproduced byte for byte is not a revision.
 * @table artifacts
 */
export interface Artifact {
  id: string;
  workspaceId: string;
  projectId: string;
  /** Fully qualified and digest-pinned: registry/namespace/name@sha256:… */
  imageRef: string;
  /** The sha256:… digest on its own, for comparing two artifacts. */
  imageDigest: string;
  /** The commit built, once builds exist. Null for an image supplied directly. */
  sourceCommit: string | null;
  createdAt: string;
}

/**
 * The shape of a running application: its processes, how many, how big, and whether it may sleep. Immutable, so changing a size creates a new profile and a new revision — which is why resizing needs no rebuild.
 * @table runtime_profiles
 */
export interface RuntimeProfile {
  id: string;
  workspaceId: string;
  /** Path the readiness probe requests. Empty string means no HTTP probe. */
  healthCheckPath: string;
  /** Whether the web process may be scaled to zero when idle. */
  sleepEligible: boolean;
  /** How long without a request before sleeping. */
  idleThresholdSeconds: number;
  createdAt: string;
}

/**
 * One process within a runtime profile. A separate table rather than JSON because the controller materialises one Kubernetes Deployment per row and the meter bills per row.
 * @table process_specs
 */
export interface ProcessSpec {
  id: string;
  workspaceId: string;
  runtimeProfileId: string;
  processType: ProcessType;
  /** Overrides the image's own command. Empty string keeps it. */
  command: string;
  size: ProcessSize;
  /** Whether the customer has bought an always-warm floor for this process. Held whether or not a request arrives, and billed as reserved capacity rather than as process compute, so the bill says what the warmth cost. */
  reserved: boolean;
  /** Lowest replica count. Zero means the process may sleep. */
  replicaFloor: number;
  /** Highest replica count autoscaling may reach. */
  replicaCeiling: number;
  createdAt: string;
}

/**
 * A customer's own domain, claimed for one environment. Its own table rather than a column on the environment because an environment can serve several — an apex and its `www`, at least — and because each carries its own proof and its own certificate, which succeed and fail independently.
 * @table hostnames
 */
export interface Hostname {
  id: string;
  workspaceId: string;
  environmentId: string;
  /** Lowercased, no trailing dot. Globally unique among live claims: two environments cannot serve the same name, and the first to prove ownership keeps it. */
  hostname: string;
  /** The value the customer puts in a TXT record at `_ryokai-challenge`. Generated once and never regenerated, so a customer who adds the record slowly does not find it has changed under them. */
  verificationToken: string;
  verification: VerificationStatus;
  certificate: CertificateStatus;
  /** Whether the application should treat this as its canonical name. One per environment; the others redirect to it. */
  primary: boolean;
  verifiedAt: string | null;
  /** When the platform last looked for the record. Shown to the customer, because 'checked four minutes ago' is the difference between waiting and wondering. */
  lastCheckedAt: string | null;
  /** Why verification or issuance stopped, in words that say whose problem it is. */
  failureReason: string | null;
  createdAt: string;
  updatedAt: string;
  /** Set when soft-deleted; excluded from every default query. */
  deletedAt: string | null;
}

/**
 * A managed database or cache belonging to an environment. The customer never sees a host: the connection string is injected as a secret, and network policy only lets the owning environment reach it. A separate table from the environment because the data outlives the application — deleting an environment must not be what deletes a database.
 * @table datastores
 */
export interface Datastore {
  id: string;
  workspaceId: string;
  environmentId: string;
  engine: DatastoreEngine;
  status: DatastoreStatus;
  /** Priced as the equivalent process size, because it is the same capacity on the same nodes. */
  size: ProcessSize;
  /** What the customer calls it. Also the name of the variable its connection string arrives as. */
  name: string;
  /** The shared cluster this lives on, or its own when dedicated. Written by the steward: which cluster a database sits on is an operational fact, and a customer who could choose it could choose somebody else's. */
  clusterName: string;
  /** The database inside that cluster. Generated, never chosen: a name a customer picks is a name they can collide with. */
  databaseName: string;
  /** The role the environment connects as. Owns its own database and nothing else on the cluster. */
  roleName: string;
  /** Whether this has a cluster to itself. A paid upgrade, handled by the same operator, so moving is a migration rather than a rebuild. */
  dedicated: boolean;
  /** How long its backups are kept. Seven on entry tiers, thirty on paid. */
  retentionDays: number;
  /** Why provisioning or restoring stopped, in words a customer can act on. */
  failureReason: string | null;
  /** First time it accepted a connection. Billing starts here rather than at request, because a database nobody can reach is not one they have. */
  availableAt: string | null;
  createdAt: string;
  updatedAt: string;
  /** Set when soft-deleted; excluded from every default query. */
  deletedAt: string | null;
}

/**
 * One recorded backup. A row here is a claim that something restorable exists in object storage; the restore is what proves it, which is why the platform's own drills are scheduled rather than intended.
 * @table datastore_backups
 */
export interface DatastoreBackup {
  id: string;
  workspaceId: string;
  datastoreId: string;
  kind: BackupKind;
  /** Where it is in object storage. Prefixed by datastore so one customer's backups are a listing rather than a scan. */
  objectKey: string;
  sizeBytes: string;
  startedAt: string;
  /** Null while it is still running, and for one that never finished. An incomplete backup is not a backup and must never be offered as a restore point. */
  completedAt: string | null;
  failureReason: string | null;
  /** When retention removes it. Stored rather than computed, so a tier change does not silently shorten the life of a backup already taken. */
  expiresAt: string;
  createdAt: string;
}

/**
 * A restore, as its own record rather than a field on the datastore. Restores are the one operation customers perform while frightened, and the history of who restored what to which point is the thing they will ask for afterwards.
 * @table datastore_restores
 */
export interface DatastoreRestore {
  id: string;
  workspaceId: string;
  /** What was restored from. Kept even after that datastore is gone. */
  sourceDatastoreId: string;
  /** What was restored into. Always a different datastore: a restore that overwrites the only copy is not recoverable, so the platform restores into a new one and lets the customer switch. */
  targetDatastoreId: string;
  /** The base backup used. Null for a recovery to a point in time reached through WAL alone. */
  backupId: string | null;
  /** The moment in the past being restored to. */
  recoveryTarget: string;
  requestedByUserId: string | null;
  startedAt: string;
  completedAt: string | null;
  failureReason: string | null;
  createdAt: string;
}

/**
 * A versioned, encrypted set of environment variables. Decrypted exactly once, by the controller, when it writes the Kubernetes Secret — never returned in bulk by the API and never logged.
 * @table secret_bundles
 */
export interface SecretBundle {
  id: string;
  workspaceId: string;
  environmentId: string;
  /** Increments per environment, so a revision names the exact set it shipped with. */
  version: number;
  /** AES-256-GCM: nonce(12) || ciphertext || tag(16). */
  encryptedValues: string;
  /** How many variables are inside, so the dashboard can say so without decrypting. */
  keyCount: number;
  createdAt: string;
}

/**
 * The immutable deployable unit: one artifact, one secret bundle, one runtime profile, numbered per environment. Rolling back is activating an earlier revision, which builds nothing. Kubernetes has no equivalent — a Deployment generation has no stable identity, no secret lineage and no human version number — so this table stays authoritative and the cluster is a projection of it.
 * @table revisions
 */
export interface Revision {
  id: string;
  workspaceId: string;
  environmentId: string;
  artifactId: string;
  runtimeProfileId: string;
  /** Null when the environment has no variables set. */
  secretBundleId: string | null;
  /** Human-readable counter per environment: revision 7 of this environment. */
  version: number;
  createdAt: string;
}

/**
 * A pod that exists, as the controller observed it. Observed state, not desired: the controller writes Deployments and reads pods back, so nothing here is an instruction. Keyed on the pod UID, which is a better idempotency key than a name because a replacement pod reusing a name is a different pod.
 * @table replicas
 */
export interface Replica {
  id: string;
  workspaceId: string;
  environmentId: string;
  revisionId: string;
  /** Kubernetes UID. Unique platform-wide. */
  podUid: string;
  namespace: string;
  podName: string;
  processType: ProcessType;
  phase: ReplicaPhase;
  nodeName: string | null;
  /** Why the pod is in this phase, when Kubernetes says: a container's waiting reason and message. The one thing a developer needs when a deploy will not go ready. */
  detail: string | null;
  startedAt: string;
  /** Last reconcile that saw this pod. Stale rows are how a missed deletion is noticed. */
  lastSeenAt: string;
  /** When this pod first passed its readiness probe. The far end of a wake measurement; set once and never moved, so a later restart does not rewrite how long the wake took. */
  readyAt: string | null;
  stoppedAt: string | null;
}

/**
 * One stretch of time an environment spent asleep, and what it cost to bring it back. Recorded for every sleep rather than sampled, because when a customer says it was slow once, the answer has to be a record and not a shrug.
 * @table sleep_windows
 */
export interface SleepWindow {
  id: string;
  workspaceId: string;
  environmentId: string;
  /** When the last replica went away. */
  sleptAt: string;
  /** When the first replica of the wake was observed. Null while still asleep. */
  wokeAt: string | null;
  wakeTrigger: WakeTrigger | null;
  /** From the wake starting to the first replica passing its readiness probe. The number this feature is judged on, measured rather than estimated — and null when the pod never became ready, because a failed wake is not a fast one. */
  wakeLatencyMs: number | null;
  createdAt: string;
}

/**
 * A GitHub App installation a workspace has connected. A GitHub App rather than an OAuth token on purpose: access is per-repository and controlled by the customer, it survives the connecting person leaving the workspace, and the tokens it mints are short-lived.
 * @table github_installations
 */
export interface GithubInstallation {
  id: string;
  workspaceId: string;
  /** GitHub's numeric installation id. */
  installationId: string;
  /** The user or organisation the app is installed on. */
  accountLogin: string;
  /** 'User' or 'Organization', as GitHub reports it. */
  accountType: string;
  connectedByUserId: string | null;
  /** Set when GitHub reports the installation suspended; tokens stop working. */
  suspendedAt: string | null;
  /** Set when the installation is deleted on GitHub. Kept rather than deleted so a project still shows why it stopped building. */
  removedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/**
 * One attempt to make an environment run new code, and the thing a developer watches. Separate from the revision it produces: a deployment is an event with a duration and a log, a revision is an immutable result, and most failed deployments never produce one.
 * @table deployments
 */
export interface Deployment {
  id: string;
  workspaceId: string;
  environmentId: string;
  trigger: DeploymentTrigger;
  status: DeploymentStatus;
  sourceBranch: string;
  /** The full commit SHA built. Empty until the repository has been read. */
  sourceCommit: string;
  /** The commit subject, for the dashboard. Empty when unknown. */
  sourceMessage: string;
  builder: Builder;
  framework: Framework;
  /** Subdirectory built; empty string for the repository root. */
  rootDirectory: string;
  /** Set once an image exists. Null for every deployment that failed before publishing. */
  artifactId: string | null;
  /** The shape detection worked out: processes, sizes, start command. Created by the builder alongside the artifact, and snapshotted into the revision at release. */
  runtimeProfileId: string | null;
  /** Set once the artifact has been bound into a revision. */
  revisionId: string | null;
  /** The Kubernetes Job running the build, so it can be found and cancelled. */
  jobName: string | null;
  /** One line, written for the developer rather than quoting an internal error. */
  failureReason: string | null;
  queuedAt: string;
  /** When the builder claimed this attempt. */
  startedAt: string | null;
  /** When the attempt reached live or failed, which is after the release step has waited for a readiness probe. */
  finishedAt: string | null;
  /** When the build Job was created. */
  buildStartedAt: string | null;
  /** When the build Job stopped, successfully or not. Build minutes are metered on this window rather than on started_at to finished_at, so a customer is not charged build rates for the release step waiting. */
  buildFinishedAt: string | null;
  createdAt: string;
  updatedAt: string;
}

/**
 * One line of build output. Append-only, and redacted before it is written: a build log is the most common way a credential committed by accident becomes permanent.
 * @table deployment_log_lines
 */
export interface DeploymentLogLine {
  id: string;
  workspaceId: string;
  deploymentId: string;
  /** Monotonic per deployment. Ordering by timestamp alone loses lines emitted in the same millisecond. */
  sequence: number;
  stream: LogStream;
  message: string;
  at: string;
}

/**
 * An immutable record of a privileged action. Append-only: no updated_at, no deletion. Written for every secret, domain, member, billing and deletion change, and relied on for support disputes.
 * @table audit_log_entries
 */
export interface AuditLogEntry {
  id: string;
  workspaceId: string;
  /** Null when the actor is the platform itself. */
  actorUserId: string | null;
  /** Dotted and past tense: 'member.invited', 'secret.updated'. */
  action: string;
  /** The entity kind acted on. */
  subjectType: string;
  subjectId: string | null;
  /** Secret values are redacted before they reach this column. */
  before: unknown | null;
  after: unknown | null;
  ipAddress: string | null;
  userAgent: string | null;
  createdAt: string;
}

/**
 * One minute of one billable resource, append-only. Unique on (subject_id, resource, minute_start): a meter that restarts and re-reads a minute it already accrued writes nothing, which is the only idempotency property that matters here. No updated_at and no deletion — a tick is a fact about a minute that has already happened.
 * @table usage_ticks
 */
export interface UsageTick {
  id: string;
  workspaceId: string;
  subjectKind: UsageSubject;
  /** The replica, deployment, volume, datastore or environment this minute is counted against. */
  subjectId: string;
  /** Set whenever the usage belongs to one, which is everything except a build. Denormalised on purpose: every dashboard query groups by it, and joining through four tables to find it would make the one query a customer waits on the slowest. */
  environmentId: string | null;
  resource: BillableResource;
  /** Truncated to the minute, UTC. Half-open: this tick covers [minute_start, minute_start + 1 minute). */
  minuteStart: string;
  /** How many units. One for a resource charged per minute; the GB count for storage. */
  quantity: string;
  /** What one unit is, copied from the rate. Present so a tick can be read without the price list that produced it. */
  unit: string;
  /** The rate applied, captured at accrual rather than referenced. Rates change; history must not. */
  rateMicropesewas: string;
  /** quantity x rate. Stored rather than computed so a reprice cannot silently rewrite what a past minute cost. */
  amountMicropesewas: string;
  /** The resource shape the rate was chosen by: a process size for compute. Null when the resource has one rate. */
  shape: string | null;
  /** When the meter wrote it, which is after the minute it describes. */
  createdAt: string;
}

/** Table name for each entity, so a query never hard-codes one. */
export const TABLES = {
  Workspace: "workspaces",
  User: "users",
  Member: "members",
  Wallet: "wallets",
  LedgerEntry: "ledger_entries",
  TopUp: "top_ups",
  BudgetRule: "budget_rules",
  Project: "projects",
  GitSource: "git_sources",
  Environment: "environments",
  Artifact: "artifacts",
  RuntimeProfile: "runtime_profiles",
  ProcessSpec: "process_specs",
  Hostname: "hostnames",
  Datastore: "datastores",
  DatastoreBackup: "datastore_backups",
  DatastoreRestore: "datastore_restores",
  SecretBundle: "secret_bundles",
  Revision: "revisions",
  Replica: "replicas",
  SleepWindow: "sleep_windows",
  GithubInstallation: "github_installations",
  Deployment: "deployments",
  DeploymentLogLine: "deployment_log_lines",
  AuditLogEntry: "audit_log_entries",
  UsageTick: "usage_ticks",
} as const;

/** One published rate. Amounts are micropesewas; see spec.ts for why. */
export interface Rate {
  readonly resource: BillableResource;
  readonly shape: string | null;
  readonly unit: string;
  /** How the rate is quoted to a person; see spec.ts. */
  readonly quotedPer: string;
  readonly micropesewas: number;
  /** False when the rate is published but nothing accrues it yet. */
  readonly metered: boolean;
  readonly note: string | null;
}

/**
 * The price list.
 *
 * The same table the meter accrues against, so a cedi figure shown to a customer
 * and the amount recorded on a tick come from one source and cannot disagree.
 */
export const RATES: readonly Rate[] = [
  { resource: "process_compute", shape: "nano", unit: "minute", quotedPer: "month", micropesewas: 69444, metered: true, note: "Derived from GHS 30.00 per 30-day month, to the nearest micropesewa per minute." },
  { resource: "process_compute", shape: "micro", unit: "minute", quotedPer: "month", micropesewas: 138889, metered: true, note: "Derived from GHS 60.00 per 30-day month, to the nearest micropesewa per minute." },
  { resource: "process_compute", shape: "small", unit: "minute", quotedPer: "month", micropesewas: 277778, metered: true, note: "Derived from GHS 120.00 per 30-day month, to the nearest micropesewa per minute." },
  { resource: "process_compute", shape: "medium", unit: "minute", quotedPer: "month", micropesewas: 555556, metered: true, note: "Derived from GHS 240.00 per 30-day month, to the nearest micropesewa per minute." },
  { resource: "process_compute", shape: "large", unit: "minute", quotedPer: "month", micropesewas: 1111111, metered: true, note: "Derived from GHS 480.00 per 30-day month, to the nearest micropesewa per minute." },
  { resource: "build_minutes", shape: null, unit: "minute", quotedPer: "minute", micropesewas: 3000000, metered: true, note: "GHS 0.03 per build minute. Builds run on larger capacity than they deploy to, which is why a build minute costs more than a large process minute." },
  { resource: "persistent_volume", shape: null, unit: "gb_minute", quotedPer: "gb_month", micropesewas: 3472, metered: false, note: "GHS 1.50 per GB-month. Published because the pre-deploy disclosure has to say what keeps charging while an environment sleeps; nothing accrues it until volumes exist." },
  { resource: "managed_database", shape: "nano", unit: "minute", quotedPer: "month", micropesewas: 69444, metered: true, note: "GHS 30.00 per 30-day month, as the equivalent process size. Charged from the moment the database can be connected to, and while the application in front of it sleeps." },
  { resource: "managed_database", shape: "micro", unit: "minute", quotedPer: "month", micropesewas: 138889, metered: true, note: "GHS 60.00 per 30-day month, as the equivalent process size. Charged while asleep: it is still holding the data." },
  { resource: "managed_database", shape: "small", unit: "minute", quotedPer: "month", micropesewas: 277778, metered: true, note: "GHS 120.00 per 30-day month, as the equivalent process size. Charged while asleep: it is still holding the data." },
  { resource: "managed_database", shape: "medium", unit: "minute", quotedPer: "month", micropesewas: 555556, metered: true, note: "GHS 240.00 per 30-day month, as the equivalent process size. Charged while asleep: it is still holding the data." },
  { resource: "managed_database", shape: "large", unit: "minute", quotedPer: "month", micropesewas: 1111111, metered: true, note: "GHS 480.00 per 30-day month, as the equivalent process size. Charged while asleep: it is still holding the data." },
  { resource: "managed_cache", shape: "nano", unit: "minute", quotedPer: "month", micropesewas: 69444, metered: true, note: "GHS 30.00 per 30-day month. The same capacity as the equivalent process, and priced as it." },
  { resource: "managed_cache", shape: "micro", unit: "minute", quotedPer: "month", micropesewas: 138889, metered: true, note: "GHS 60.00 per 30-day month. The same capacity as the equivalent process, and priced as it." },
  { resource: "managed_cache", shape: "small", unit: "minute", quotedPer: "month", micropesewas: 277778, metered: true, note: "GHS 120.00 per 30-day month. The same capacity as the equivalent process, and priced as it." },
  { resource: "egress_bandwidth", shape: null, unit: "gb", quotedPer: "gb", micropesewas: 60000000, metered: false, note: "GHS 0.60 per GB. Counted at the edge, so it is attributed to an environment rather than a pod; nothing accrues it yet." },
  { resource: "reserved_capacity", shape: "nano", unit: "minute", quotedPer: "month", micropesewas: 69444, metered: true, note: "GHS 30.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase." },
  { resource: "reserved_capacity", shape: "micro", unit: "minute", quotedPer: "month", micropesewas: 138889, metered: true, note: "GHS 60.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase." },
  { resource: "reserved_capacity", shape: "small", unit: "minute", quotedPer: "month", micropesewas: 277778, metered: true, note: "GHS 120.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase." },
  { resource: "reserved_capacity", shape: "medium", unit: "minute", quotedPer: "month", micropesewas: 555556, metered: true, note: "GHS 240.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase." },
  { resource: "reserved_capacity", shape: "large", unit: "minute", quotedPer: "month", micropesewas: 1111111, metered: true, note: "GHS 480.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase." },
];
