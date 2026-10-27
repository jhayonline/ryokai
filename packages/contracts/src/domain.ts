/**
 * Ryokai's domain contract — the single source of truth for every entity the API,
 * the dashboard and the Rust workers exchange.
 *
 * Changing this file and running `bun run generate` at the repository root
 * regenerates the TypeScript types, the Rust types and the schema reference.
 * CI fails if the generated output is not in sync.
 *
 * Scope note: entities are added in the phase that first needs them, so this file
 * grows with the platform rather than describing tables nobody writes to yet.
 * Phase 1 covers tenancy, team, projects, environments and the audit log.
 */

import {
  bigint,
  enumRef,
  jsonb,
  nullable,
  softDelete,
  text,
  timestamp,
  timestamps,
  uuid,
  type Contract,
} from "./spec.ts";

export const contract: Contract = {
  enums: [
    {
      name: "WorkspaceStatus",
      pgName: "workspace_status",
      doc: "Lifecycle of a tenant.",
      values: [
        { value: "active" },
        { value: "suspended", doc: "Compute stopped; all data retained." },
        { value: "closed", doc: "Closed by the owner; awaiting data reclamation." },
      ],
    },
    {
      name: "MemberRole",
      pgName: "member_role",
      doc: "A member's authority within a workspace. Ordered least to most privileged.",
      values: [
        { value: "observer", doc: "Read-only. Never sees secret values." },
        { value: "engineer", doc: "Deploy, roll back, read secrets." },
        { value: "maintainer", doc: "Settings, secrets, domains, members." },
        { value: "owner", doc: "Billing and workspace deletion. At least one per workspace." },
      ],
    },
    {
      name: "GitProvider",
      pgName: "git_provider",
      doc: "Source control host backing a project.",
      values: [{ value: "github" }],
    },
    {
      name: "EnvironmentKind",
      pgName: "environment_kind",
      doc: "What an environment is for. Determines URL shape and lifecycle.",
      values: [
        { value: "production" },
        { value: "preview", doc: "Created per pull request, torn down on merge or close." },
      ],
    },
    {
      name: "EnvironmentStatus",
      pgName: "environment_status",
      doc: "Observed runtime state, written by the workers and read by the dashboard.",
      values: [
        { value: "created", doc: "Exists, never deployed." },
        { value: "deploying" },
        { value: "running" },
        { value: "sleeping", doc: "Scaled to zero on idle. No compute charge accruing." },
        { value: "suspended", doc: "Stopped for zero balance or a spending limit. Data retained." },
        { value: "failed", doc: "Last deployment failed; the previous revision may still serve." },
        { value: "archived" },
      ],
    },
  ],

  entities: [
    {
      name: "Workspace",
      table: "workspaces",
      doc: "The tenant. Owns the wallet, the team and the projects. Every tenant-scoped query is bounded by a workspace.",
      fields: [
        uuid("id"),
        text("name"),
        text("slug", "Lowercase, used in default hostnames. Globally unique."),
        enumRef("status", "WorkspaceStatus"),
        ...timestamps(),
        softDelete(),
      ],
    },
    {
      name: "User",
      table: "users",
      doc: "An identity. A user belongs to zero or more workspaces through members. Credentials deliberately do not appear in this contract: the password hash lives in the database and never crosses the API boundary.",
      fields: [
        uuid("id"),
        text("email", "Lowercased on write. Globally unique."),
        text("name"),
        nullable(timestamp("email_verified_at")),
        ...timestamps(),
        softDelete(),
      ],
    },
    {
      name: "Member",
      table: "members",
      doc: "A user's place in a workspace. One row per user per workspace.",
      fields: [
        uuid("id"),
        uuid("workspace_id"),
        uuid("user_id"),
        enumRef("role", "MemberRole"),
        nullable(uuid("invited_by_user_id", "Null for the workspace creator.")),
        nullable(timestamp("accepted_at", "Null while an invitation is outstanding.")),
        ...timestamps(),
      ],
    },
    {
      name: "Wallet",
      table: "wallets",
      doc: "A workspace's prepaid balance. Amounts are integer pesewas; there is no floating point anywhere in the money path. The balance is a cached rollup of the ledger and is reconciled against it on a schedule.",
      fields: [
        uuid("id"),
        uuid("workspace_id"),
        text("currency", "ISO 4217. 'GHS' today; present so a second currency is not a migration."),
        bigint("balance_pesewas"),
        bigint("low_balance_threshold_pesewas", "Notify at or below this balance. Customer-configurable."),
        nullable(timestamp("balance_reconciled_at", "Last time the balance was verified against the ledger.")),
        ...timestamps(),
      ],
    },
    {
      name: "Project",
      table: "projects",
      doc: "A connected repository. Holds what every environment of it shares; the deployable unit is the environment, not the project.",
      fields: [
        uuid("id"),
        uuid("workspace_id"),
        text("name"),
        text("slug", "Lowercase, used in default hostnames. Unique within a workspace."),
        ...timestamps(),
        softDelete(),
      ],
    },
    {
      name: "GitSource",
      table: "git_sources",
      doc: "Where a project's code comes from. One per project.",
      fields: [
        uuid("id"),
        uuid("project_id"),
        uuid("workspace_id", "Denormalised from the project so tenant isolation never needs a join."),
        enumRef("provider", "GitProvider"),
        text("installation_id", "Provider's installation identifier, not a user token."),
        text("repository_id", "Provider's stable numeric repository id. Survives a rename."),
        text("repository_full_name", "owner/name, for display. May go stale after a rename."),
        text("default_branch"),
        ...timestamps(),
      ],
    },
    {
      name: "Environment",
      table: "environments",
      doc: "A running copy of a project, and the unit that has a URL, secrets, a database and a bill.",
      fields: [
        uuid("id"),
        uuid("project_id"),
        uuid("workspace_id", "Denormalised from the project so tenant isolation and billing never need a join."),
        text("name", "'production', or the branch slug for a preview."),
        enumRef("kind", "EnvironmentKind"),
        enumRef("status", "EnvironmentStatus"),
        text("branch", "The branch that deploys here."),
        text("root_directory", "Subdirectory to build from; empty string for the repository root."),
        text("region", "Where this environment runs. Set at creation, immutable."),
        ...timestamps(),
        softDelete(),
      ],
    },
    {
      name: "AuditLogEntry",
      table: "audit_log_entries",
      doc: "An immutable record of a privileged action. Append-only: no updated_at, no deletion. Written for every secret, domain, member, billing and deletion change, and relied on for support disputes.",
      fields: [
        uuid("id"),
        uuid("workspace_id"),
        nullable(uuid("actor_user_id", "Null when the actor is the platform itself.")),
        text("action", "Dotted and past tense: 'member.invited', 'secret.updated'."),
        text("subject_type", "The entity kind acted on."),
        nullable(uuid("subject_id")),
        nullable(jsonb("before", "Secret values are redacted before they reach this column.")),
        nullable(jsonb("after")),
        nullable(text("ip_address")),
        nullable(text("user_agent")),
        timestamp("created_at"),
      ],
    },
  ],
};
