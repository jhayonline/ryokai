# Schema reference

The column shape the SeaORM history in `db/migration` is expected to produce. Keep this reference aligned with the shared Rust domain definitions and the API contract. PostgreSQL-specific roles, grants, policies, functions, triggers, comments, and constraints are expressed through typed helpers in `db/migration/src/postgres.rs`; migration modules do not execute arbitrary SQL directly.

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

### `deployment_status`

Where an attempt to deploy has reached. This is the state a developer watches, so the names are the ones shown to them rather than internal stages.

| Value | Meaning |
| --- | --- |
| `queued` | Accepted, waiting for a builder. |
| `detecting` | Reading the repository to work out how to build it. |
| `building` | — |
| `publishing` | Pushing the image to the registry. |
| `releasing` | Creating the revision and handing it to the controller. |
| `live` | Serving. |
| `failed` | — |
| `cancelled` | Stopped by a person, or superseded by a newer commit. |

### `deployment_failure_kind`

What a deployment failed at. It decides what the customer is told to do next.

| Value | Meaning |
| --- | --- |
| `detecting` | Reading the repository. |
| `building` | — |
| `publishing` | Pushing the image to the registry. |
| `copying` | Copying the data for its check. Trying again may help. |
| `copy_refused` | That data can never be copied as it is, such as when it is too large. Trying again cannot help. |
| `checking` | It did not start, or did not answer its release check page, before anything was switched to it. |
| `previous` | It passed, but what was live did not work on the data it changed. |
| `starting` | It did not start after the environment was switched to it. |
| `suspended` | The environment was suspended before it could be checked. |
| `superseded` | Something newer replaced it. There is nothing to fix. |

### `deployment_trigger`

What caused this attempt. Kept because 'why did this deploy at 3am' is a question support gets.

| Value | Meaning |
| --- | --- |
| `push` | A commit arrived on the environment's branch. |
| `manual` | Someone pressed deploy. |
| `rollback` | An earlier revision was promoted; no build runs. |
| `api` | — |

### `builder`

How an image is produced.

| Value | Meaning |
| --- | --- |
| `buildpack` | Cloud Native Buildpacks. The default, and what makes a deploy need no configuration. |
| `dockerfile` | The repository's own Dockerfile. Always wins when present: a developer who wrote one has already made the decision. |

### `framework`

What detection concluded the repository is. Shown to the developer before the first deploy and editable, because a wrong guess is a product bug and they should not have to live with it.

| Value | Meaning |
| --- | --- |
| `nextjs` | — |
| `nuxt` | — |
| `laravel` | — |
| `django` | — |
| `rails` | — |
| `go` | — |
| `node` | A package.json with a start script and no more specific signal. |
| `static` | No server process. Served by the edge, so it has no compute charge and never cold-starts. |
| `dockerfile` | The repository builds itself. |
| `unknown` | Nothing matched. The developer is asked rather than guessed at. |

### `log_stream`

Which stream a build log line came from.

| Value | Meaning |
| --- | --- |
| `stdout` | — |
| `stderr` | — |
| `platform` | Ryokai's own commentary, not the builder's. |

### `replica_phase`

Observed state of one pod, as the controller last saw it. Named for the platform rather than mirroring Kubernetes verbatim, so a change upstream does not become a change to the API.

| Value | Meaning |
| --- | --- |
| `pending` | Scheduled, not yet running. |
| `starting` | Running but not yet passing its readiness probe. |
| `ready` | Serving. |
| `unhealthy` | Running and failing its probe. |
| `stopped` | Gone. Kept for the usage it accrued. |

### `wake_trigger`

What ended a sleep. Recorded because the answer to "why did it take four seconds" depends on it: a request wake is a cold start a customer felt, and a deploy wake is one nobody was waiting on.

| Value | Meaning |
| --- | --- |
| `request` | Somebody asked for the application. The only wake whose latency a customer experienced. |
| `deploy` | A new revision went out. The environment would have started anyway. |
| `manual` | Woken from the dashboard, usually to look at something. |
| `resumed` | A top-up or a raised limit un-suspended the workspace. |

### `sleep_blocker`

Why an environment will not sleep. Named rather than left as a false boolean, because the dashboard has to tell a customer which rule applies before they deploy — "not eligible" on its own invites a support ticket.

| Value | Meaning |
| --- | --- |
| `eligible` | Nothing is stopping it. It will sleep when idle. |
| `not_web` | A worker or a scheduler. No request exists that could wake it. |
| `replica_floor` | The process is configured to keep at least one replica running. |
| `always_warm` | Reserved capacity, bought deliberately. Charged whether or not a request arrives, which is the point. |
| `profile_disabled` | Sleeping is switched off for this runtime profile. |

### `ledger_kind`

What moved money in a wallet. The ledger is append-only and the balance is its sum, so correcting a mistake means adding an entry rather than editing one — which is why there is a kind for reversing and none for deleting.

| Value | Meaning |
| --- | --- |
| `topup` | Money in, against a settled payment. Carries the provider reference it was credited for. |
| `usage_debit` | Money out, settling a window of accrued usage ticks. Carries the window it covers. |
| `adjustment` | A support credit or correction, with an actor and a reason. Mirrored to the audit log. |
| `refund` | Money returned to the customer through the payment provider. |
| `reversal` | Undoes an earlier entry, naming it. A charge-back or a mistaken credit. |

### `topup_status`

Where a payment attempt has reached. Mobile money confirmation takes tens of seconds, so pending is a state a customer actually sits in and watches, not a transient one.

| Value | Meaning |
| --- | --- |
| `pending` | Initiated with the provider; waiting on the customer and the network. |
| `succeeded` | The provider confirmed it by webhook. Only this credits the wallet. |
| `failed` | The provider said no: declined, insufficient funds, wrong PIN, timed out. |
| `abandoned` | No outcome arrived before the attempt expired. Distinct from failed, because the money may still move and a late webhook must still be honoured. |

### `payment_channel`

How a customer paid. Every method is a channel of one aggregator rather than its own integration, so adding a second aggregator — or a channel an existing one switches on — is configuration instead of a rewrite. Which of these a deployment can actually offer is the provider's to declare; the list here is what the platform can represent.

| Value | Meaning |
| --- | --- |
| `mtn_momo` | MTN Mobile Money. |
| `telecel_cash` | Telecel Cash, formerly Vodafone Cash. |
| `at_money` | AT Money, formerly AirtelTigo Money. |
| `card` | Visa or Mastercard, from a Ghanaian bank as readily as a foreign one. Plenty of people here keep their money in a bank rather than on a phone, and a debit card is how that money reaches us. |
| `bank_transfer` | Straight from a bank account, without a card. Offered only where the aggregator supports it — the platform can represent it everywhere; Paystack settles it in some markets and not others. |

### `budget_action`

What the customer asked to happen when their spending limit is reached. Chosen explicitly when the rule is created rather than defaulted silently, because one of these stops their application.

| Value | Meaning |
| --- | --- |
| `notify` | Tell them and keep running. |
| `notify_and_stop` | Tell them and scale compute to zero. Data is retained. |

### `billable_resource`

Something usage is counted against. Every rate in the price list prices exactly one of these, and every usage tick accrues exactly one. Values exist here before anything accrues them, because the price list is published to a customer before a deploy and must be complete.

| Value | Meaning |
| --- | --- |
| `process_compute` | A replica running, per minute, priced by its size. Not charged while an environment is asleep, which is the whole point of the sleep. |
| `persistent_volume` | Attached storage, per GB-minute. Charged while an environment sleeps — the disclosure before deploy says so, because it is the surprise a prepaid customer would otherwise find on their own. |
| `managed_database` | A provisioned relational database, per minute by size. Charged while asleep: it is still holding the data. |
| `managed_cache` | A provisioned cache, per minute by size. Separate from a database because an invoice that calls a cache a database is an invoice nobody can check. |
| `egress_bandwidth` | Bytes served to the internet, per GB. |
| `build_minutes` | A build Job running, per minute. Not attributable to a sleeping environment because a build is not an environment. |
| `reserved_capacity` | An always-warm replica floor, held whether or not a request arrives. Charged always, which is what the customer is buying. |

### `verification_status`

Whether a customer has proved they own a hostname. Proof comes before the platform will serve the name at all — otherwise one customer could claim a hostname another is already using and have it activate the moment DNS pointed here.

| Value | Meaning |
| --- | --- |
| `pending` | The record has not been seen yet. The usual state for the first few minutes, and for as long as a registrar takes. |
| `verified` | The TXT record was found and matched. |
| `failed` | Looked for long enough to stop looking. The reason is recorded and the customer can ask again. |

### `certificate_status`

Where a hostname's certificate has got to. Separate from verification because the two fail for different reasons and a customer needs to know which: a missing TXT record is their registrar, a stalled certificate is ours.

| Value | Meaning |
| --- | --- |
| `none` | Not asked for yet. A hostname gets a certificate once it is verified, not before. |
| `issuing` | Asked for. The authority still has to reach the name over HTTP, so this waits on the customer's own DNS as well. |
| `issued` | Served over HTTPS. |
| `failed` | The authority refused or could not reach the name. |

### `datastore_engine`

What a managed datastore actually runs. Two, deliberately: one relational store and one cache covers what a web application needs, and every engine added is an operator to patch, a backup path to test and a restore drill to run.

| Value | Meaning |
| --- | --- |
| `postgres` | PostgreSQL, provisioned by CloudNativePG as a database and role on a shared hardened cluster. |
| `valkey` | Valkey, for cache and queues. No point-in-time recovery: a cache that cannot be rebuilt from its source is not a cache. |

### `datastore_status`

Where a datastore is in its life. Distinct from an environment's status because a database outlives the application in front of it: deleting the environment must never be what deletes the data.

| Value | Meaning |
| --- | --- |
| `requested` | Written by the dashboard; nothing provisioned yet. |
| `provisioning` | The steward is creating the database and its role. |
| `available` | Connectable, and its connection string is in the environment's secret. |
| `restoring` | Being rebuilt from a backup. Connectable only when it finishes, because a half-restored database that accepts writes is worse than one that refuses them. |
| `failed` | Provisioning or restoring did not complete. The reason is recorded; nothing is cleaned up automatically, because a half-made database may still hold the only copy of something. |
| `deleting` | Being torn down after the customer asked. Backups outlive this by their retention. |

### `backup_kind`

How a backup came to exist. Recorded because a restore drill that only ever exercises manual backups has not tested the nightly ones, which are the only kind that exists at three in the morning.

| Value | Meaning |
| --- | --- |
| `scheduled` | The nightly base backup. |
| `manual` | Asked for by a customer, usually before doing something frightening. |
| `pre_restore` | Taken automatically of a datastore about to be overwritten by a restore. A restore to the wrong point is recoverable; a restore over the only copy is not. |

### `usage_subject`

What kind of thing a usage tick's subject is. Needed because the uniqueness that makes accrual idempotent is on the subject, and the subject is not always an environment: two replicas of different sizes running in the same minute are two ticks, so the subject of compute is the replica.

| Value | Meaning |
| --- | --- |
| `replica` | One pod. The subject of process compute. |
| `deployment` | One build attempt. The subject of build minutes. |
| `volume` | One persistent volume. |
| `datastore` | One managed database or cache. |
| `environment` | The environment itself, for anything measured in aggregate — egress is counted at the edge and cannot be attributed to a pod. |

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
| `unsettled_micropesewas` | `bigint` | no | Accrued usage too small to be a whole pesewa yet. Carried rather than rounded away, so settling every minute separately and settling an hour at once reach the same total. |
| `usage_settled_through` | `timestamptz` | yes | The end of the last settlement's window. A wallet settles at most once for each minute, so every debit's window is distinct. Which usage has been charged is `usage_ticks.settled_at`, not this. |
| `balance_reconciled_at` | `timestamptz` | yes | Last time the balance was verified against the ledger. |
| `low_balance_notified_at` | `timestamptz` | yes | Throttles the low-balance message, so a draining wallet does not write hourly. |
| `suspended_at` | `timestamptz` | yes | When compute was stopped for a zero balance. Data is retained; this is reversible by a top-up. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |

### `ledger_entries`

One movement of money in a wallet, append-only. The balance is the sum of these, and a scheduled reconciliation recomputes it rather than trusting the cached total — a wallet whose balance has silently diverged from its history cannot be explained to a customer, and is the one class of bug that destroys trust in a prepaid product permanently.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `wallet_id` | `uuid` | no | — |
| `kind` | `ledger_kind` | no | — |
| `amount_pesewas` | `bigint` | no | Signed. Positive puts money in, negative takes it out, and the sign is carried here rather than inferred from the kind so a sum is a sum. |
| `balance_after_pesewas` | `bigint` | no | The wallet's balance once this entry was applied, written under the same lock. Makes a statement readable, and makes the exact entry where drift began findable. |
| `top_up_id` | `uuid` | yes | The payment this credit came from. |
| `period_start` | `timestamptz` | yes | For a usage debit: the first minute settled, inclusive. |
| `period_end` | `timestamptz` | yes | For a usage debit: the last minute settled, inclusive. Unique with the wallet and kind, so a retried settlement cannot debit a window twice. |
| `reverses_entry_id` | `uuid` | yes | The entry this one undoes. |
| `actor_user_id` | `uuid` | yes | Who made an adjustment. Null when the platform did it. |
| `reason` | `text` | yes | Why, for anything a person did by hand. |
| `created_at` | `timestamptz` | no | — |

### `top_ups`

One attempt to put money in a wallet. Unique on the provider's reference, because providers retry their webhooks and a retried top-up must not credit twice. The webhook is the source of truth, not the browser redirect — customers close tabs.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `wallet_id` | `uuid` | no | — |
| `provider` | `text` | no | Which aggregator. Present so a second one is configuration rather than a migration. |
| `provider_reference` | `text` | no | The provider's own id for this transaction. Unique per provider; this is the idempotency key. |
| `channel` | `payment_channel` | no | — |
| `status` | `topup_status` | no | — |
| `amount_pesewas` | `bigint` | no | What the customer asked to add, and what is credited on success. |
| `fee_pesewas` | `bigint` | no | What the provider and the levies took, shown in the flow. A customer who tops up GHS 50 and sees GHS 50 credited while their phone says something else will open a ticket. |
| `account_hint` | `text` | yes | The last digits of the paying number or card. Never the whole number. |
| `failure_reason` | `text` | yes | What the provider said, in their words, for support to quote back. |
| `initiated_by_user_id` | `uuid` | yes | — |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |
| `settled_at` | `timestamptz` | yes | When the provider confirmed it. |

### `budget_rules`

A spending limit for a calendar month, and what the customer asked to happen when it is reached. One per workspace: a second limit with a different action is a question about which one wins, and that question has no good answer.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `limit_pesewas` | `bigint` | no | Spend in the current calendar month that triggers the action. |
| `action` | `budget_action` | no | — |
| `notified_at` | `timestamptz` | yes | When the customer was last told this rule was reached. Throttles the message. |
| `triggered_at` | `timestamptz` | yes | When the action was last applied. Cleared at the start of a month. |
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
| `hostname` | `text` | no | The hostname this environment is served on. Written by the controller, which derives it, so the dashboard and the Ingress can never disagree about the URL. Empty until first reconciled. |
| `sleep_blocker` | `sleep_blocker` | no | Whether this environment may sleep, and why not when it may not. The warden decides and writes it; everything else reads it, so the rule lives in one place rather than in two that drift apart. |
| `active_revision_id` | `uuid` | yes | The revision currently meant to be serving. Null before the first deploy. Set by a deploy or a rollback; the controller makes the cluster match it. |
| `restart_requested_at` | `timestamptz` | yes | When a customer last retried a rollback that had not started. On the pods, so a retry replaces them although the revision is unchanged. Never cleared, which would restart them again. |
| `checking_deployment_id` | `uuid` | yes | The deployment being started in a copy that gets no traffic. The environment is switched to it only if it works. |
| `source_pull_request` | `integer` | yes | The pull request a preview environment belongs to. Null for every other kind of environment. Teardown finds the environment by it from nothing but a webhook. |
| `release_check_path` | `text` | no | The page the next release must answer successfully before it is switched to. Empty to check only that it starts. |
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
| `reserved` | `boolean` | no | Whether the customer has bought an always-warm floor for this process. Held whether or not a request arrives, and billed as reserved capacity rather than as process compute, so the bill says what the warmth cost. |
| `replica_floor` | `integer` | no | Lowest replica count. Zero means the process may sleep. |
| `replica_ceiling` | `integer` | no | Highest replica count autoscaling may reach. |
| `created_at` | `timestamptz` | no | — |

### `hostnames`

A customer's own domain, claimed for one environment. Its own table rather than a column on the environment because an environment can serve several — an apex and its `www`, at least — and because each carries its own proof and its own certificate, which succeed and fail independently.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `environment_id` | `uuid` | no | — |
| `hostname` | `text` | no | Lowercased, no trailing dot. Globally unique among live claims: two environments cannot serve the same name, and the first to prove ownership keeps it. |
| `verification_token` | `text` | no | The value the customer puts in a TXT record at `_ryokai-challenge`. Generated once and never regenerated, so a customer who adds the record slowly does not find it has changed under them. |
| `verification` | `verification_status` | no | — |
| `certificate` | `certificate_status` | no | — |
| `primary` | `boolean` | no | Whether the application should treat this as its canonical name. One per environment; the others redirect to it. |
| `verified_at` | `timestamptz` | yes | — |
| `last_checked_at` | `timestamptz` | yes | When the platform last looked for the record. Shown to the customer, because 'checked four minutes ago' is the difference between waiting and wondering. |
| `failure_reason` | `text` | yes | Why verification or issuance stopped, in words that say whose problem it is. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |
| `deleted_at` | `timestamptz` | yes | Set when soft-deleted; excluded from every default query. |

### `datastores`

A managed database or cache belonging to an environment. The customer never sees a host: the connection string is injected as a secret, and network policy only lets the owning environment reach it. A separate table from the environment because the data outlives the application — deleting an environment must not be what deletes a database.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `environment_id` | `uuid` | no | — |
| `engine` | `datastore_engine` | no | — |
| `status` | `datastore_status` | no | — |
| `size` | `process_size` | no | Priced as the equivalent process size, because it is the same capacity on the same nodes. |
| `name` | `text` | no | What the customer calls it. Also the name of the variable its connection string arrives as. |
| `cluster_name` | `text` | no | The shared cluster this lives on, or its own when dedicated. Written by the steward: which cluster a database sits on is an operational fact, and a customer who could choose it could choose somebody else's. |
| `database_name` | `text` | no | The database inside that cluster. Generated, never chosen: a name a customer picks is a name they can collide with. |
| `role_name` | `text` | no | The role the environment connects as. Owns its own database and nothing else on the cluster. |
| `dedicated` | `boolean` | no | Whether this has a cluster to itself. A paid upgrade, handled by the same operator, so moving is a migration rather than a rebuild. |
| `retention_days` | `integer` | no | How long its backups are kept. Seven on entry tiers, thirty on paid. |
| `failure_reason` | `text` | yes | Why provisioning or restoring stopped, in words a customer can act on. |
| `available_at` | `timestamptz` | yes | First time it accepted a connection. Billing starts here rather than at request, because a database nobody can reach is not one they have. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |
| `deleted_at` | `timestamptz` | yes | Set when soft-deleted; excluded from every default query. |

### `datastore_backups`

One recorded backup. A row here is a claim that something restorable exists in object storage; the restore is what proves it, which is why the platform's own drills are scheduled rather than intended.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `datastore_id` | `uuid` | no | — |
| `kind` | `backup_kind` | no | — |
| `object_key` | `text` | no | Where it is in object storage. Prefixed by datastore so one customer's backups are a listing rather than a scan. |
| `size_bytes` | `bigint` | no | — |
| `started_at` | `timestamptz` | no | — |
| `completed_at` | `timestamptz` | yes | Null while it is still running, and for one that never finished. An incomplete backup is not a backup and must never be offered as a restore point. |
| `failure_reason` | `text` | yes | — |
| `expires_at` | `timestamptz` | no | When retention removes it. Stored rather than computed, so a tier change does not silently shorten the life of a backup already taken. |
| `created_at` | `timestamptz` | no | — |

### `datastore_restores`

A restore, as its own record rather than a field on the datastore. Restores are the one operation customers perform while frightened, and the history of who restored what to which point is the thing they will ask for afterwards.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `source_datastore_id` | `uuid` | no | What was restored from. Kept even after that datastore is gone. |
| `target_datastore_id` | `uuid` | no | What was restored into. Always a different datastore: a restore that overwrites the only copy is not recoverable, so the platform restores into a new one and lets the customer switch. |
| `backup_id` | `uuid` | yes | The base backup used. Null for a recovery to a point in time reached through WAL alone. |
| `recovery_target` | `timestamptz` | no | The moment in the past being restored to. |
| `requested_by_user_id` | `uuid` | yes | — |
| `started_at` | `timestamptz` | no | — |
| `completed_at` | `timestamptz` | yes | — |
| `failure_reason` | `text` | yes | — |
| `created_at` | `timestamptz` | no | — |

### `secret_bundles`

A versioned, encrypted set of environment variables. Append-only for the web tier (m0042): a change writes the next version, so a revision keeps the exact set it shipped with. The controller decrypts a set to write the Kubernetes Secret; the web tier decrypts one only to apply a change or to reveal a single value on request (audited). Values are never returned in bulk and never logged.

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
| `release_check_path` | `text` | no | The environment's when this was released. A rollback is checked with its own. |
| `created_at` | `timestamptz` | no | — |

### `release_check_data`

The temporary databases and caches a release is checked with, in place of the real ones. Written before anything is created, so a copy of a customer's data is never forgotten. No foreign keys, for the same reason: the row must outlive whatever it was made for. Only `steward` writes it.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `deployment_id` | `uuid` | no | Primary key. The deployment being checked. |
| `workspace_id` | `uuid` | no | — |
| `environment_id` | `uuid` | no | — |
| `region` | `text` | no | The environment's, so that the right `steward` removes it. |
| `started_at` | `timestamptz` | no | — |
| `ready_at` | `timestamptz` | yes | When the check could start. Its time is counted from here. |
| `failure_reason` | `text` | yes | Why the copies could not be made, in words a customer can act on. The check never starts. |
| `refused` | `boolean` | no | With `failure_reason`: the data can never be copied as it is, so trying again cannot help. |
| `removed_at` | `timestamptz` | yes | When everything made for it had been deleted. |

### `release_check_variables`

Values used in place of an environment's own only while a release is checked, such as the address of a test database. Sealed as `secret_bundles` are. Not versioned: a check always uses the current ones. Only `conductor` and the web tier can read it.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `environment_id` | `uuid` | no | Primary key. |
| `workspace_id` | `uuid` | no | — |
| `encrypted_values` | `bytea` | no | — |
| `updated_at` | `timestamptz` | no | — |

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
| `detail` | `text` | yes | Why the pod is in this phase, when Kubernetes says: a container's waiting reason and message. The one thing a developer needs when a deploy will not go ready. |
| `started_at` | `timestamptz` | no | — |
| `last_seen_at` | `timestamptz` | no | Last reconcile that saw this pod. Stale rows are how a missed deletion is noticed. |
| `ready_at` | `timestamptz` | yes | When this pod first passed its readiness probe. The far end of a wake measurement; set once and never moved, so a later restart does not rewrite how long the wake took. |
| `stopped_at` | `timestamptz` | yes | — |
| `checking_deployment_id` | `uuid` | yes | Set on a copy started to check a deployment. It gets no traffic, so it is never what is serving. |

### `sleep_windows`

One stretch of time an environment spent asleep, and what it cost to bring it back. Recorded for every sleep rather than sampled, because when a customer says it was slow once, the answer has to be a record and not a shrug.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `environment_id` | `uuid` | no | — |
| `slept_at` | `timestamptz` | no | When the last replica went away. |
| `woke_at` | `timestamptz` | yes | When the first replica of the wake was observed. Null while still asleep. |
| `wake_trigger` | `wake_trigger` | yes | — |
| `wake_latency_ms` | `integer` | yes | From the wake starting to the first replica passing its readiness probe. The number this feature is judged on, measured rather than estimated — and null when the pod never became ready, because a failed wake is not a fast one. |
| `created_at` | `timestamptz` | no | — |

### `github_installations`

A GitHub App installation a workspace has connected. A GitHub App rather than an OAuth token on purpose: access is per-repository and controlled by the customer, it survives the connecting person leaving the workspace, and the tokens it mints are short-lived.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `installation_id` | `text` | no | GitHub's numeric installation id. |
| `account_login` | `text` | no | The user or organisation the app is installed on. |
| `account_type` | `text` | no | 'User' or 'Organization', as GitHub reports it. |
| `connected_by_user_id` | `uuid` | yes | — |
| `suspended_at` | `timestamptz` | yes | Set when GitHub reports the installation suspended; tokens stop working. |
| `removed_at` | `timestamptz` | yes | Set when the installation is deleted on GitHub. Kept rather than deleted so a project still shows why it stopped building. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |

### `deployments`

One attempt to make an environment run new code, and the thing a developer watches. Separate from the revision it produces: a deployment is an event with a duration and a log, a revision is an immutable result, and most failed deployments never produce one.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `environment_id` | `uuid` | no | — |
| `trigger` | `deployment_trigger` | no | — |
| `status` | `deployment_status` | no | — |
| `source_branch` | `text` | no | — |
| `source_commit` | `text` | no | The full commit SHA built. Empty until the repository has been read. |
| `source_message` | `text` | no | The commit subject, for the dashboard. Empty when unknown. |
| `builder` | `builder` | no | — |
| `framework` | `framework` | no | — |
| `root_directory` | `text` | no | Subdirectory built; empty string for the repository root. |
| `artifact_id` | `uuid` | yes | Set once an image exists. Null for every deployment that failed before publishing. |
| `runtime_profile_id` | `uuid` | yes | The shape detection worked out: processes, sizes, start command. Created by the builder alongside the artifact, and snapshotted into the revision at release. |
| `revision_id` | `uuid` | yes | Set once the artifact has been bound into a revision. |
| `job_name` | `text` | yes | The Kubernetes Job running the build, so it can be found and cancelled. |
| `failure_reason` | `text` | yes | One line, written for the developer rather than quoting an internal error. |
| `queued_at` | `timestamptz` | no | — |
| `started_at` | `timestamptz` | yes | When the builder claimed this attempt. |
| `finished_at` | `timestamptz` | yes | When the attempt reached live or failed, which is after the release step has waited for a readiness probe. |
| `build_started_at` | `timestamptz` | yes | When the build Job was created. |
| `build_finished_at` | `timestamptz` | yes | When the build Job stopped, successfully or not. Build minutes are metered on this window rather than on started_at to finished_at, so a customer is not charged build rates for the release step waiting. Never past the Job's deadline. |
| `takeovers` | `integer` | no | How many times a builder has picked this up after another stopped partway. Limited, so a build that stops every builder cannot hold up the queue. |
| `switched_at` | `timestamptz` | yes | When the environment was switched to its revision. Null while it is checked, and for good if it did not pass. |
| `previous_revision_id` | `uuid` | yes | The revision that was live when this passed its check, and is tried on the data this changed. Null if that was not needed. |
| `previous_tested_at` | `timestamptz` | yes | When trying `previous_revision_id` began. Its time is counted from here. |
| `breaks_previous` | `boolean` | no | Failed because `previous_revision_id` did not work on the data this changed, so a rollback might not either. It may be released anyway. |
| `released_anyway_by_user_id` | `uuid` | yes | Who chose to release this although it had broken the previous revision. That is then not tried. |
| `failure_kind` | `deployment_failure_kind` | yes | What it failed at. Null for one that has not failed, or that failed before this was recorded. |
| `automatic` | `boolean` | no | Started by the release step itself, to run earlier code with newer variables. It going live does not mean that a release that failed has been fixed. |
| `created_at` | `timestamptz` | no | — |
| `updated_at` | `timestamptz` | no | — |

### `site_previews`

A picture of a live site's first screen, shown on the project page and in the project list. The web tier may only ask for one (a `queued` row with no image and no deployment); `lens` takes it in a credential-less browser and records the result. One per deployment.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `environment_id` | `uuid` | no | — |
| `deployment_id` | `uuid` | yes | The live deployment that prompted it. Null for a picture someone asked for. |
| `status` | `preview_status` | no | `queued`, `capturing`, `captured` or `failed`. |
| `object_key` | `text` | yes | `previews/<environment>/<id>.webp` in object storage. |
| `width` | `integer` | yes | — |
| `height` | `integer` | yes | — |
| `failure_reason` | `text` | yes | In words a person can act on: "The site answered 503". |
| `requested_at` | `timestamptz` | no | — |
| `started_at` | `timestamptz` | yes | — |
| `captured_at` | `timestamptz` | yes | — |

### `git_events`

Verified webhook deliveries. The web tier appends and holds no other privilege on the table, not even SELECT; the builder matches events to environments, because that is a read across every workspace. Unique on (provider, delivery_id), so a redelivery cannot queue a second build.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `provider` | `git_provider` | no | — |
| `event_name` | `text` | no | `push` or `pull_request`. Nothing else is stored. |
| `delivery_id` | `text` | no | GitHub's `X-GitHub-Delivery`. |
| `installation_id` | `text` | no | — |
| `repository_id` | `text` | no | — |
| `full_name` | `text` | no | — |
| `branch` | `text` | no | Without `refs/heads/`. |
| `commit_sha` | `text` | no | — |
| `commit_message` | `text` | no | First line only; a pull request's title. |
| `pull_request_number` | `integer` | yes | Null for a push. |
| `action` | `text` | no | The pull request action; empty for a push. |
| `from_fork` | `boolean` | no | A fork's code is never built with the workspace's secrets. |
| `received_at` | `timestamptz` | no | — |
| `processed_at` | `timestamptz` | yes | Set by the builder. |
| `outcome` | `text` | yes | What the builder did with it. |

### `deployment_log_lines`

One line of build output. Append-only, and redacted before it is written: a build log is the most common way a credential committed by accident becomes permanent.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `deployment_id` | `uuid` | no | — |
| `sequence` | `integer` | no | Monotonic per deployment. Ordering by timestamp alone loses lines emitted in the same millisecond. |
| `stream` | `log_stream` | no | — |
| `message` | `text` | no | — |
| `at` | `timestamptz` | no | — |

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

### `usage_ticks`

One minute of one billable resource, append-only. Unique on (subject_id, resource, minute_start): a meter that restarts and re-reads a minute it already accrued writes nothing, which is the only idempotency property that matters here. No updated_at and no deletion — a tick is a fact about a minute that has already happened.

| Column | Type | Null | Notes |
| --- | --- | --- | --- |
| `id` | `uuid` | no | — |
| `workspace_id` | `uuid` | no | — |
| `subject_kind` | `usage_subject` | no | — |
| `subject_id` | `uuid` | no | The replica, deployment, volume, datastore or environment this minute is counted against. |
| `environment_id` | `uuid` | yes | Set whenever the usage belongs to one, which is everything except a build. Denormalised on purpose: every dashboard query groups by it, and joining through four tables to find it would make the one query a customer waits on the slowest. |
| `resource` | `billable_resource` | no | — |
| `minute_start` | `timestamptz` | no | Truncated to the minute, UTC. Half-open: this tick covers [minute_start, minute_start + 1 minute). |
| `quantity` | `bigint` | no | How many units. One for a resource charged per minute; the GB count for storage. |
| `unit` | `text` | no | What one unit is, copied from the rate. Present so a tick can be read without the price list that produced it. |
| `rate_micropesewas` | `bigint` | no | The rate applied, captured at accrual rather than referenced. Rates change; history must not. |
| `amount_micropesewas` | `bigint` | no | quantity x rate. Stored rather than computed so a reprice cannot silently rewrite what a past minute cost. |
| `shape` | `text` | yes | The resource shape the rate was chosen by: a process size for compute. Null when the resource has one rate. |
| `created_at` | `timestamptz` | no | When the meter wrote it, which is after the minute it describes. |
| `settled_at` | `timestamptz` | yes | When the treasury settled it; null until then. Kept per tick because one can be written after later minutes were settled. The only column that ever changes, and only the treasury may change it. |

## Rates

Published in the contract rather than a table, because a tick carries the rate applied at accrual and history must survive a reprice. Amounts are **micropesewas** — a millionth of a pesewa — since a nano process minute costs 0.069 pesewas and an integer-pesewa rate would round every tick to zero. The wallet stays in integer pesewas; rounding happens once, at settlement.

| Resource | Shape | Counted per | Quoted per | Micropesewas | Metered | Note |
| --- | --- | --- | --- | --- | --- | --- |
| `process_compute` | `nano` | `minute` | `month` | 69,444 | yes | Derived from GHS 30.00 per 30-day month, to the nearest micropesewa per minute. |
| `process_compute` | `micro` | `minute` | `month` | 138,889 | yes | Derived from GHS 60.00 per 30-day month, to the nearest micropesewa per minute. |
| `process_compute` | `small` | `minute` | `month` | 277,778 | yes | Derived from GHS 120.00 per 30-day month, to the nearest micropesewa per minute. |
| `process_compute` | `medium` | `minute` | `month` | 555,556 | yes | Derived from GHS 240.00 per 30-day month, to the nearest micropesewa per minute. |
| `process_compute` | `large` | `minute` | `month` | 1,111,111 | yes | Derived from GHS 480.00 per 30-day month, to the nearest micropesewa per minute. |
| `build_minutes` | — | `minute` | `minute` | 3,000,000 | yes | GHS 0.03 per build minute. Builds run on larger capacity than they deploy to, which is why a build minute costs more than a large process minute. |
| `persistent_volume` | — | `gb_minute` | `gb_month` | 3,472 | not yet | GHS 1.50 per GB-month. Published because the pre-deploy disclosure has to say what keeps charging while an environment sleeps; nothing accrues it until volumes exist. |
| `managed_database` | `nano` | `minute` | `month` | 69,444 | yes | GHS 30.00 per 30-day month, as the equivalent process size. Charged from the moment the database can be connected to, and while the application in front of it sleeps. |
| `managed_database` | `micro` | `minute` | `month` | 138,889 | yes | GHS 60.00 per 30-day month, as the equivalent process size. Charged while asleep: it is still holding the data. |
| `managed_database` | `small` | `minute` | `month` | 277,778 | yes | GHS 120.00 per 30-day month, as the equivalent process size. Charged while asleep: it is still holding the data. |
| `managed_database` | `medium` | `minute` | `month` | 555,556 | yes | GHS 240.00 per 30-day month, as the equivalent process size. Charged while asleep: it is still holding the data. |
| `managed_database` | `large` | `minute` | `month` | 1,111,111 | yes | GHS 480.00 per 30-day month, as the equivalent process size. Charged while asleep: it is still holding the data. |
| `managed_cache` | `nano` | `minute` | `month` | 69,444 | yes | GHS 30.00 per 30-day month. The same capacity as the equivalent process, and priced as it. |
| `managed_cache` | `micro` | `minute` | `month` | 138,889 | yes | GHS 60.00 per 30-day month. The same capacity as the equivalent process, and priced as it. |
| `managed_cache` | `small` | `minute` | `month` | 277,778 | yes | GHS 120.00 per 30-day month. The same capacity as the equivalent process, and priced as it. |
| `egress_bandwidth` | — | `gb` | `gb` | 60,000,000 | not yet | GHS 0.60 per GB. Counted at the edge, so it is attributed to an environment rather than a pod; nothing accrues it yet. |
| `reserved_capacity` | `nano` | `minute` | `month` | 69,444 | yes | GHS 30.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase. |
| `reserved_capacity` | `micro` | `minute` | `month` | 138,889 | yes | GHS 60.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase. |
| `reserved_capacity` | `small` | `minute` | `month` | 277,778 | yes | GHS 120.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase. |
| `reserved_capacity` | `medium` | `minute` | `month` | 555,556 | yes | GHS 240.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase. |
| `reserved_capacity` | `large` | `minute` | `month` | 1,111,111 | yes | GHS 480.00 per 30-day month, as the equivalent process size. Charged while idle, which is the whole purchase. |
