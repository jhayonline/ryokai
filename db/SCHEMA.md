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

### `process_type`

What a process in a runtime profile is for. Only a web process can be woken by a request, which is why only a web process is ever eligible to sleep.

| Value | Meaning |
| --- | --- |
| `web` | Serves HTTP through the platform edge. |
| `worker` | Background work. No request exists to wake it, so it never sleeps. |
| `scheduler` | Periodic work. Never sleeps. |

### `process_size`

A named compute size. Named rather than numeric so pricing is a table in cedis per hour, and so changing what a size means is one migration rather than a reprice of every environment.

| Value | Meaning |
| --- | --- |
| `nano` | 256 MB, 0.1 vCPU. |
| `micro` | 512 MB, 0.25 vCPU. |
| `small` | 1 GB, 0.5 vCPU. |
| `medium` | 2 GB, 1 vCPU. |
| `large` | 4 GB, 2 vCPU. |

### `replica_phase`

Observed state of one pod, as the controller last saw it. Named for the platform rather than mirroring Kubernetes verbatim, so a change upstream does not become a change to the API.

| Value | Meaning |
| --- | --- |
| `pending` | Scheduled, not yet running. |
| `starting` | Running but not yet passing its readiness probe. |
| `ready` | Serving. |
| `unhealthy` | Running and failing its probe. |
| `stopped` | Gone. Kept for the usage it accrued. |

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
| `active_revision_id` | `uuid` | yes | The revision currently meant to be serving. Null before the first deploy. Set by a deploy or a rollback; the controller makes the cluster match it. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |
| `deleted_at` | `timestamptz` | yes | Set when soft-deleted; excluded from every default query. |

### `artifacts`

A built container image. Referenced by digest, never by tag: a tag can be moved, and a revision that cannot be reproduced byte for byte is not a revision.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `project_id` | `uuid` | no | — |
| `image_ref` | `text` | no | Fully qualified and digest-pinned: registry/namespace/name@sha256:… |
| `image_digest` | `text` | no | The sha256:… digest on its own, for comparing two artifacts. |
| `source_commit` | `text` | yes | The commit built, once builds exist. Null for an image supplied directly. |
| `created_at` | `timestamptz` | no | — |

### `runtime_profiles`

The shape of a running application: its processes, how many, how big, and whether it may sleep. Immutable, so changing a size creates a new profile and a new revision — which is why resizing needs no rebuild.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `health_check_path` | `text` | no | Path the readiness probe requests. Empty string means no HTTP probe. |
| `sleep_eligible` | `boolean` | no | Whether the web process may be scaled to zero when idle. |
| `idle_threshold_seconds` | `integer` | no | How long without a request before sleeping. |
| `created_at` | `timestamptz` | no | — |

### `process_specs`

One process within a runtime profile. A separate table rather than JSON because the controller materialises one Kubernetes Deployment per row and the meter bills per row.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `runtime_profile_id` | `uuid` | no | — |
| `process_type` | `process_type` | no | — |
| `command` | `text` | no | Overrides the image's own command. Empty string keeps it. |
| `size` | `process_size` | no | — |
| `replica_floor` | `integer` | no | Lowest replica count. Zero means the process may sleep. |
| `replica_ceiling` | `integer` | no | Highest replica count autoscaling may reach. |
| `created_at` | `timestamptz` | no | — |

### `secret_bundles`

A versioned, encrypted set of environment variables. Decrypted exactly once, by the controller, when it writes the Kubernetes Secret — never returned in bulk by the API and never logged.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `environment_id` | `uuid` | no | — |
| `version` | `integer` | no | Increments per environment, so a revision names the exact set it shipped with. |
| `encrypted_values` | `bytea` | no | AES-256-GCM: nonce(12) || ciphertext || tag(16). |
| `key_count` | `integer` | no | How many variables are inside, so the dashboard can say so without decrypting. |
| `created_at` | `timestamptz` | no | — |

### `revisions`

The immutable deployable unit: one artifact, one secret bundle, one runtime profile, numbered per environment. Rolling back is activating an earlier revision, which builds nothing. Kubernetes has no equivalent — a Deployment generation has no stable identity, no secret lineage and no human version number — so this table stays authoritative and the cluster is a projection of it.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `environment_id` | `uuid` | no | — |
| `artifact_id` | `uuid` | no | — |
| `runtime_profile_id` | `uuid` | no | — |
| `secret_bundle_id` | `uuid` | yes | Null when the environment has no variables set. |
| `version` | `integer` | no | Human-readable counter per environment: revision 7 of this environment. |
| `created_at` | `timestamptz` | no | — |

### `replicas`

A pod that exists, as the controller observed it. Observed state, not desired: the controller writes Deployments and reads pods back, so nothing here is an instruction. Keyed on the pod UID, which is a better idempotency key than a name because a replacement pod reusing a name is a different pod.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `environment_id` | `uuid` | no | — |
| `revision_id` | `uuid` | no | — |
| `pod_uid` | `text` | no | Kubernetes UID. Unique platform-wide. |
| `namespace` | `text` | no | — |
| `pod_name` | `text` | no | — |
| `process_type` | `process_type` | no | — |
| `phase` | `replica_phase` | no | — |
| `node_name` | `text` | yes | — |
| `started_at` | `timestamptz` | no | — |
| `last_seen_at` | `timestamptz` | no | Last reconcile that saw this pod. Stale rows are how a missed deletion is noticed. |
| `stopped_at` | `timestamptz` | yes | — |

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
