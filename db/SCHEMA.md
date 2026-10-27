<!-- Generated from packages/contracts/src/domain.ts. Do not edit by hand. -->

# Schema reference

The column shape every migration in `db/migrations` is expected to produce. Generated from the domain contract, so a migration that disagrees with this file is a migration that disagrees with the API.

## Enum types

### `workspace_status`

Lifecycle of a tenant.

| Value | Meaning |
| --- | --- |
| `active` | — |
| `suspended` | Compute stopped; all data retained. |
| `closed` | Closed by the owner; awaiting data reclamation. |

### `member_role`

A member's authority within a workspace. Ordered least to most privileged.

| Value | Meaning |
| --- | --- |
| `observer` | Read-only. Never sees secret values. |
| `engineer` | Deploy, roll back, read secrets. |
| `maintainer` | Settings, secrets, domains, members. |
| `owner` | Billing and workspace deletion. At least one per workspace. |

### `git_provider`

Source control host backing a project.

| Value | Meaning |
| --- | --- |
| `github` | — |

### `environment_kind`

What an environment is for. Determines URL shape and lifecycle.

| Value | Meaning |
| --- | --- |
| `production` | — |
| `preview` | Created per pull request, torn down on merge or close. |

### `environment_status`

Observed runtime state, written by the workers and read by the dashboard.

| Value | Meaning |
| --- | --- |
| `created` | Exists, never deployed. |
| `deploying` | — |
| `running` | — |
| `sleeping` | Scaled to zero on idle. No compute charge accruing. |
| `suspended` | Stopped for zero balance or a spending limit. Data retained. |
| `failed` | Last deployment failed; the previous revision may still serve. |
| `archived` | — |

## Tables

### `workspaces`

The tenant. Owns the wallet, the team and the projects. Every tenant-scoped query is bounded by a workspace.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `name` | `text` | no | — |
| `slug` | `text` | no | Lowercase, used in default hostnames. Globally unique. |
| `status` | `workspace_status` | no | — |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |
| `deleted_at` | `timestamptz` | yes | Set when soft-deleted; excluded from every default query. |

### `users`

An identity. A user belongs to zero or more workspaces through members. Credentials deliberately do not appear in this contract: the password hash lives in the database and never crosses the API boundary.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `email` | `text` | no | Lowercased on write. Globally unique. |
| `name` | `text` | no | — |
| `email_verified_at` | `timestamptz` | yes | — |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |
| `deleted_at` | `timestamptz` | yes | Set when soft-deleted; excluded from every default query. |

### `members`

A user's place in a workspace. One row per user per workspace.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `user_id` | `uuid` | no | — |
| `role` | `member_role` | no | — |
| `invited_by_user_id` | `uuid` | yes | Null for the workspace creator. |
| `accepted_at` | `timestamptz` | yes | Null while an invitation is outstanding. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |

### `wallets`

A workspace's prepaid balance. Amounts are integer pesewas; there is no floating point anywhere in the money path. The balance is a cached rollup of the ledger and is reconciled against it on a schedule.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `currency` | `text` | no | ISO 4217. 'GHS' today; present so a second currency is not a migration. |
| `balance_pesewas` | `bigint` | no | — |
| `low_balance_threshold_pesewas` | `bigint` | no | Notify at or below this balance. Customer-configurable. |
| `balance_reconciled_at` | `timestamptz` | yes | Last time the balance was verified against the ledger. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |

### `projects`

A connected repository. Holds what every environment of it shares; the deployable unit is the environment, not the project.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `name` | `text` | no | — |
| `slug` | `text` | no | Lowercase, used in default hostnames. Unique within a workspace. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |
| `deleted_at` | `timestamptz` | yes | Set when soft-deleted; excluded from every default query. |

### `git_sources`

Where a project's code comes from. One per project.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `project_id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | Denormalised from the project so tenant isolation never needs a join. |
| `provider` | `git_provider` | no | — |
| `installation_id` | `text` | no | Provider's installation identifier, not a user token. |
| `repository_id` | `text` | no | Provider's stable numeric repository id. Survives a rename. |
| `repository_full_name` | `text` | no | owner/name, for display. May go stale after a rename. |
| `default_branch` | `text` | no | — |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |

### `environments`

A running copy of a project, and the unit that has a URL, secrets, a database and a bill.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `project_id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | Denormalised from the project so tenant isolation and billing never need a join. |
| `name` | `text` | no | 'production', or the branch slug for a preview. |
| `kind` | `environment_kind` | no | — |
| `status` | `environment_status` | no | — |
| `branch` | `text` | no | The branch that deploys here. |
| `root_directory` | `text` | no | Subdirectory to build from; empty string for the repository root. |
| `region` | `text` | no | Where this environment runs. Set at creation, immutable. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |
| `deleted_at` | `timestamptz` | yes | Set when soft-deleted; excluded from every default query. |

### `audit_log_entries`

An immutable record of a privileged action. Append-only: no updated_at, no deletion. Written for every secret, domain, member, billing and deletion change, and relied on for support disputes.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `actor_user_id` | `uuid` | yes | Null when the actor is the platform itself. |
| `action` | `text` | no | Dotted and past tense: 'member.invited', 'secret.updated'. |
| `subject_type` | `text` | no | The entity kind acted on. |
| `subject_id` | `uuid` | yes | — |
| `before` | `jsonb` | yes | Secret values are redacted before they reach this column. |
| `after` | `jsonb` | yes | — |
| `ip_address` | `text` | yes | — |
| `user_agent` | `text` | yes | — |
| `created_at` | `timestamptz` | no | — |
