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
  /** Last time the balance was verified against the ledger. */
  balanceReconciledAt: string | null;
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
  /** Lowest replica count. Zero means the process may sleep. */
  replicaFloor: number;
  /** Highest replica count autoscaling may reach. */
  replicaCeiling: number;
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
  stoppedAt: string | null;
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
  startedAt: string | null;
  finishedAt: string | null;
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

/** Table name for each entity, so a query never hard-codes one. */
export const TABLES = {
  Workspace: "workspaces",
  User: "users",
  Member: "members",
  Wallet: "wallets",
  Project: "projects",
  GitSource: "git_sources",
  Environment: "environments",
  Artifact: "artifacts",
  RuntimeProfile: "runtime_profiles",
  ProcessSpec: "process_specs",
  SecretBundle: "secret_bundles",
  Revision: "revisions",
  Replica: "replicas",
  GithubInstallation: "github_installations",
  Deployment: "deployments",
  DeploymentLogLine: "deployment_log_lines",
  AuditLogEntry: "audit_log_entries",
} as const;
