# SeaORM Migrations Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace Ryokai's 39 raw PostgreSQL migration files with ordered, forward-only Rust migrations built with SeaORM/SeaQuery and a narrow PostgreSQL extension boundary.

**Architecture:** A new `db/migration` workspace crate owns migration ordering, the `up`/`status` CLI, and typed schema definitions. SeaQuery handles tables, columns, enums, keys, indexes, and seed data; `postgres.rs` alone handles roles, grants, RLS, policies, functions, triggers, and comments that SeaQuery cannot express. Two isolated PostgreSQL containers prove catalog and security parity before the legacy SQL is removed.

**Tech Stack:** Rust 1.88, `sea-orm-migration` 1.1.19, SeaQuery, Tokio, Clap, PostgreSQL 18, Testcontainers 0.28, Testcontainers Modules 0.15.

**Spec:** `docs/superpowers/specs/2026-11-19-seaorm-migrations-design.md`

## Global Constraints

- Pin `sea-orm-migration` to `=1.1.19`; do not upgrade the Rust 1.88 toolchain as part of this work.
- PostgreSQL is the only supported migration backend.
- Preserve all 39 migration boundaries, their order, and their existing database semantics.
- Keep migrations forward-only; expose only `up` and `status` through the CLI.
- Only `db/migration/src/postgres.rs` may call `execute_unprepared` or render custom PostgreSQL DDL.
- No runtime request or environment data may be interpolated into DDL; the connected database name is the sole runtime-derived identifier and must be validated and quoted.
- Existing role attributes must match their `RoleSpec`; mismatches fail closed and are never silently altered.
- Do not convert worker `tokio-postgres` stores or generate SeaORM entities in this plan.
- Remove `db/migrations/*.sql` only after catalog and restricted-role parity pass.

## Review Focus

- Existing cluster roles with unexpected `SUPERUSER`, `BYPASSRLS`, login, inheritance, or create privileges must stop migration with expected and observed attributes; Task 7 pins this through `existing_role_with_wrong_attributes_fails_closed`.
- Disposable databases with nontrivial valid names must receive `CONNECT` grants on the connected database, with correct identifier quoting; Task 2 pins this through `database_grant_quotes_the_connected_database`.
- A failing PostgreSQL migration must roll back every object it created and must not gain a ledger entry; Task 7 pins this through `failed_migration_is_atomic`.
- Running `up` twice must be a no-op on the second run and leave exactly 39 ordered ledger rows; Task 7 pins this through `up_is_idempotent_and_records_exact_history`.
- The application role with no workspace or user scope must see no tenant rows after the translation; Task 7 pins this through `unscoped_application_role_fails_closed`.

---

## File Structure

```text
db/migration/
├── Cargo.toml                       # migration crate dependencies and binaries
├── src/
│   ├── lib.rs                       # Migrator and ordered migration registry
│   ├── main.rs                      # thin CLI entry point
│   ├── cli.rs                       # Up/Status command parsing and execution
│   ├── identifiers.rs               # validated PostgreSQL identifiers
│   ├── postgres.rs                  # sole custom PostgreSQL DDL boundary
│   ├── m0001_foundations.rs
│   ├── ...
│   └── m0039_preview_environments.rs
└── tests/
    ├── support/mod.rs               # isolated PostgreSQL containers and catalog helpers
    ├── cli.rs                       # forward-safe CLI surface
    ├── foundation.rs                # 0001-0008 behavior
    ├── deployment.rs                # 0009-0020 behavior
    ├── billing.rs                   # 0021-0032 behavior
    ├── platform.rs                  # 0033-0039 behavior
    ├── parity.rs                    # temporary legacy-vs-SeaORM catalog comparison
    ├── security.rs                  # roles, grants, RLS, and atomicity
    └── source_policy.rs             # permanent no-SQL-migration assertion
```

Each migration module owns identifiers and static policy/function expressions specific
to that migration. Shared role, privilege, policy, function, trigger, and comment
specifications live only in `postgres.rs`; shared identifier validation lives only in
`identifiers.rs`.

### Task 1: Migration Crate and Forward-Safe CLI

**Files:**
- Modify: `Cargo.toml`
- Create: `db/migration/Cargo.toml`
- Create: `db/migration/src/lib.rs`
- Create: `db/migration/src/main.rs`
- Create: `db/migration/src/cli.rs`
- Create: `db/migration/tests/cli.rs`

**Interfaces:**
- Produces: `pub struct Migrator` implementing `MigratorTrait`.
- Produces: `pub enum Command { Up, Status }` and `pub async fn run(command: Command, database_url: &str) -> Result<(), DbErr>`.
- Produces: binary package `ryokai-migration`, invoked as `cargo run -p ryokai-migration -- up|status`.

- [ ] **Step 1: Write the failing CLI test**

Add `up_and_status_are_the_only_commands` in `db/migration/tests/cli.rs`. Assert parsing accepts `up` and `status`, rejects `down`, `fresh`, `refresh`, and `reset`, and requires `DATABASE_URL_OWNER` or `DATABASE_URL` only when executing rather than parsing.

- [ ] **Step 2: Run the CLI test and verify the crate is absent**

Run: `cargo test -p ryokai-migration --test cli`
Expected: FAIL because package `ryokai-migration` does not exist.

- [ ] **Step 3: Add the migration workspace member and pinned dependencies**

Add `db/migration` to the root workspace. In `db/migration/Cargo.toml`, pin `sea-orm-migration = "=1.1.19"` with default features disabled and enable `runtime-tokio-rustls`, `sqlx-postgres`, `with-uuid`, `with-chrono`, and `with-json`. Add Tokio and Clap derive support. Add Testcontainers 0.28 and Testcontainers Modules 0.15 with the PostgreSQL feature as dev dependencies.

- [ ] **Step 4: Implement the CLI surface**

In `cli.rs`, define `Command`, a Clap parser, `run`, and environment resolution. `Up` calls `Migrator::up(&db, None)`; `Status` calls `Migrator::get_migration_status(&db)` and prints each migration name and state. `main.rs` only parses, resolves the URL, invokes `run`, and returns a nonzero error on failure. `lib.rs` initially registers no migrations and exposes `cli`.

- [ ] **Step 5: Run the CLI test**

Run: `cargo test -p ryokai-migration --test cli`
Expected: PASS.

- [ ] **Step 6: Commit the scaffold**

```bash
git add Cargo.toml Cargo.lock db/migration
git commit -m "feat(db): add SeaORM migration CLI"
```

### Task 2: Typed PostgreSQL Extension Boundary

**Files:**
- Create: `db/migration/src/identifiers.rs`
- Create: `db/migration/src/postgres.rs`
- Modify: `db/migration/src/lib.rs`
- Test: unit tests inside `db/migration/src/identifiers.rs` and `db/migration/src/postgres.rs`

**Interfaces:**
- Produces: `PgIdent::new(value: &'static str) -> Result<PgIdent, DbErr>` and `PgIdent::quoted(&self) -> String`.
- Produces: `RoleSpec`, `GrantSpec`, `ColumnGrantSpec`, `DefaultPrivilegeSpec`, `FunctionSpec`, `TriggerSpec`, `PolicySpec`, and `CommentSpec`.
- Produces async helpers taking `&SchemaManager<'_>`: `ensure_role`, `grant_database_connect`, `grant_schema_usage`, `grant_table`, `grant_columns`, `alter_default_privileges`, `create_function`, `create_trigger`, `enable_rls`, `drop_policy`, `create_policy`, and `comment_on`.
- Produces: `forward_only(name: &str) -> DbErr` for every migration's `down` method.

- [ ] **Step 1: Write failing identifier and statement-rendering tests**

Add unit tests named `identifier_accepts_lower_snake_case`, `identifier_rejects_quotes_whitespace_and_punctuation`, `identifier_quotes_reserved_words`, `database_grant_quotes_the_connected_database`, `role_spec_renders_every_security_attribute`, and `arbitrary_sql_is_not_part_of_the_public_api`. Assertions must cover `SUPERUSER`, `BYPASSRLS`, `CREATEDB`, `CREATEROLE`, `INHERIT`, and `LOGIN` explicitly.

- [ ] **Step 2: Run the helper tests and verify failure**

Run: `cargo test -p ryokai-migration --lib`
Expected: FAIL because the modules and types do not exist.

- [ ] **Step 3: Implement validated identifiers and pure DDL renderers**

`PgIdent` accepts ASCII letters, digits, and underscores, requires a letter or underscore first, and always emits a double-quoted identifier with embedded quotes rejected. Add private pure renderers for the helper specifications so every generated statement is unit-testable without a database.

- [ ] **Step 4: Implement the async PostgreSQL helpers**

Each helper first verifies `manager.get_database_backend() == DatabaseBackend::Postgres`. Keep `execute_unprepared` private in this module. `grant_database_connect` obtains `current_database()` from the owner connection, validates it, and renders a quoted identifier. `ensure_role` queries `pg_roles`, creates a missing role, and returns a descriptive `DbErr` when observed attributes differ from `RoleSpec`.

- [ ] **Step 5: Run helper tests and source-boundary check**

Run: `cargo test -p ryokai-migration --lib`
Expected: PASS.

Run: `rg -n "execute_unprepared|Statement::from_string" db/migration/src --glob '*.rs'`
Expected: matches only `db/migration/src/postgres.rs`.

- [ ] **Step 6: Commit the PostgreSQL boundary**

```bash
git add db/migration/src
git commit -m "feat(db): add typed PostgreSQL migration helpers"
```

### Task 3: Foundations, Tenancy, Credentials, and RLS (`0001`–`0008`)

**Files:**
- Create: `db/migration/src/m0001_foundations.rs`
- Create: `db/migration/src/m0002_tenancy.rs`
- Create: `db/migration/src/m0003_wallets.rs`
- Create: `db/migration/src/m0004_projects.rs`
- Create: `db/migration/src/m0005_audit_log.rs`
- Create: `db/migration/src/m0006_credentials.rs`
- Create: `db/migration/src/m0007_row_level_security.rs`
- Create: `db/migration/src/m0008_workspace_creation_in_scope.rs`
- Modify: `db/migration/src/lib.rs`
- Create: `db/migration/tests/support/mod.rs`
- Create: `db/migration/tests/foundation.rs`

**Interfaces:**
- Consumes: PostgreSQL helper types and functions from Task 2.
- Produces: migrations `m0001` through `m0008` in exact order.
- Produces test support: `async fn postgres() -> TestDatabase`, `async fn connect_owner(&TestDatabase) -> DatabaseConnection`, and `async fn apply_through(db: &DatabaseConnection, count: u32)`.

- [ ] **Step 1: Write the failing foundation integration test**

Add `first_eight_migrations_build_the_tenant_boundary`. Start a PostgreSQL 18 Testcontainer, apply eight migrations, and assert the expected enums, `workspaces`, `users`, `members`, `wallets`, `projects`, `git_sources`, `environments`, credential/session tables, audit table, update triggers, `current_workspace_id`, `current_user_id`, and enabled RLS policies exist. Assert `workspaces_create_when_unscoped` does not exist after `m0008`.

- [ ] **Step 2: Run the foundation test and verify failure**

Run: `cargo test -p ryokai-migration --test foundation -- --nocapture`
Expected: FAIL because migrations `m0001`–`m0008` are not registered.

- [ ] **Step 3: Implement `m0001`–`m0004`**

Translate roles, shared functions, tenancy enums/tables, wallets, projects, Git sources, environments, partial indexes, foreign keys, triggers, and checks using SeaQuery plus Task 2 helpers. Keep all identifiers and enum values exactly as the legacy SQL defines them.

- [ ] **Step 4: Implement `m0005`–`m0008`**

Translate the append-only audit table, authentication/session tables, RLS functions and policies, then removal/commenting of the unscoped workspace creation policy. Every `down` returns `forward_only(migration_name)`.

- [ ] **Step 5: Register the first eight migrations and run the test**

Run: `cargo test -p ryokai-migration --test foundation -- --nocapture`
Expected: PASS with eight rows in `seaql_migrations`.

- [ ] **Step 6: Commit the foundation migrations**

```bash
git add db/migration/src db/migration/tests
git commit -m "feat(db): port tenant foundation to SeaORM migrations"
```

### Task 4: Deployment and Worker Roles (`0009`–`0020`)

**Files:**
- Create: `db/migration/src/m0009_deployment.rs`
- Create: `db/migration/src/m0010_conductor_role.rs`
- Create: `db/migration/src/m0011_deployments.rs`
- Create: `db/migration/src/m0012_forge_role.rs`
- Create: `db/migration/src/m0013_git_events.rs`
- Create: `db/migration/src/m0014_release.rs`
- Create: `db/migration/src/m0015_releaser.rs`
- Create: `db/migration/src/m0016_environment_hostname.rs`
- Create: `db/migration/src/m0017_relay_role.rs`
- Create: `db/migration/src/m0018_usage.rs`
- Create: `db/migration/src/m0019_meter_role.rs`
- Create: `db/migration/src/m0020_build_timing.rs`
- Modify: `db/migration/src/lib.rs`
- Create: `db/migration/tests/deployment.rs`

**Interfaces:**
- Consumes: Task 3 schema and Task 2 PostgreSQL helpers.
- Produces: migrations `m0009` through `m0020`, including conductor, forge, releaser, relay, and meter roles.

- [ ] **Step 1: Write the failing deployment integration test**

Add `deployment_history_builds_runtime_and_usage_schema`. Apply 20 migrations and assert the process/deployment/log/usage enums, artifacts, profiles, process specs, secrets, revisions, replicas, deployments, Git events, log lines, and usage ticks exist with their composite keys, checks, partial indexes, RLS, triggers, and expected role grants.

- [ ] **Step 2: Run the deployment test and verify failure**

Run: `cargo test -p ryokai-migration --test deployment -- --nocapture`
Expected: FAIL because only eight migrations exist.

- [ ] **Step 3: Implement `m0009`–`m0014`**

Translate deployment schema, conductor role, deployment history, forge role, Git events, and release-profile linkage. Preserve composite workspace foreign keys, append-only log/event grants, and all RLS policies.

- [ ] **Step 4: Implement `m0015`–`m0020`**

Translate releaser, environment hostname, relay, usage, meter, and build-timing changes. Preserve every column-level grant and the build-window check constraints.

- [ ] **Step 5: Register the batch and run the test**

Run: `cargo test -p ryokai-migration --test deployment -- --nocapture`
Expected: PASS with 20 ordered ledger entries.

- [ ] **Step 6: Commit deployment migrations**

```bash
git add db/migration/src db/migration/tests/deployment.rs
git commit -m "feat(db): port deployment migrations to SeaORM"
```

### Task 5: Billing, Payments, Notifications, and Sleep (`0021`–`0032`)

**Files:**
- Create: `db/migration/src/m0021_wallet.rs`
- Create: `db/migration/src/m0022_treasury_role.rs`
- Create: `db/migration/src/m0023_payment_events.rs`
- Create: `db/migration/src/m0024_notifications.rs`
- Create: `db/migration/src/m0025_postman_role.rs`
- Create: `db/migration/src/m0026_bank_channel.rs`
- Create: `db/migration/src/m0027_sleep.rs`
- Create: `db/migration/src/m0028_warden_role.rs`
- Create: `db/migration/src/m0029_sleep_blocker.rs`
- Create: `db/migration/src/m0030_reserved_capacity.rs`
- Create: `db/migration/src/m0031_one_charge_per_replica_minute.rs`
- Create: `db/migration/src/m0032_wake_latency_published.rs`
- Modify: `db/migration/src/lib.rs`
- Create: `db/migration/tests/billing.rs`

**Interfaces:**
- Consumes: Task 4 deployment and usage schema.
- Produces: migrations `m0021` through `m0032`, including treasury, postman, and warden roles.

- [ ] **Step 1: Write the failing billing integration test**

Add `billing_and_sleep_history_preserves_money_and_usage_guards`. Apply 32 migrations and assert wallet enums, `top_ups`, `ledger_entries`, `budget_rules`, payment events, notifications, sleep windows, and wake latency stats exist. Assert partial/unique indexes prevent duplicate usage settlement and duplicate replica-minute charging, and assert the app/treasury/postman/warden column grants match the legacy definitions.

- [ ] **Step 2: Run the billing test and verify failure**

Run: `cargo test -p ryokai-migration --test billing -- --nocapture`
Expected: FAIL because only 20 migrations exist.

- [ ] **Step 3: Implement `m0021`–`m0026`**

Translate wallet ledger, top-up, budget, treasury, payment-event, notification, postman, and `bank_transfer` enum evolution. Preserve fixed numeric checks, append-only protections, RLS, triggers, and column grants.

- [ ] **Step 4: Implement `m0027`–`m0032`**

Translate sleep-window schema, warden role, blockers, reserved capacity, one-charge-per-replica index, and published wake statistics. Preserve enum values, predicates, and grants exactly.

- [ ] **Step 5: Register the batch and run the test**

Run: `cargo test -p ryokai-migration --test billing -- --nocapture`
Expected: PASS with 32 ordered ledger entries.

- [ ] **Step 6: Commit billing migrations**

```bash
git add db/migration/src db/migration/tests/billing.rs
git commit -m "feat(db): port billing and sleep migrations to SeaORM"
```

### Task 6: Datastores, Hostnames, and Preview Environments (`0033`–`0039`)

**Files:**
- Create: `db/migration/src/m0033_datastores.rs`
- Create: `db/migration/src/m0034_steward_role.rs`
- Create: `db/migration/src/m0035_backup_is_recorded_once.rs`
- Create: `db/migration/src/m0036_managed_cache.rs`
- Create: `db/migration/src/m0037_hostnames.rs`
- Create: `db/migration/src/m0038_conductor_hostnames.rs`
- Create: `db/migration/src/m0039_preview_environments.rs`
- Modify: `db/migration/src/lib.rs`
- Create: `db/migration/tests/platform.rs`

**Interfaces:**
- Consumes: the first 32 migrations and PostgreSQL helper boundary.
- Produces: the complete ordered list of exactly 39 migrations.

- [ ] **Step 1: Write the failing platform integration test**

Add `final_seven_migrations_complete_platform_schema`. Apply all migrations and assert datastore/backup/restore tables, managed-cache billing enum, hostname tables/status enums, preview indexes, RLS policies, backup uniqueness, and steward/conductor/forge grants exist.

- [ ] **Step 2: Run the platform test and verify failure**

Run: `cargo test -p ryokai-migration --test platform -- --nocapture`
Expected: FAIL because only 32 migrations exist.

- [ ] **Step 3: Implement `m0033`–`m0036`**

Translate managed datastore tables, RLS, indexes, steward role, one-backup constraint, and `managed_cache` enum evolution.

- [ ] **Step 4: Implement `m0037`–`m0039`**

Translate custom hostnames, conductor hostname grants, preview-environment index, and forge grants. Keep all partial-index predicates and column grants exact.

- [ ] **Step 5: Register exactly 39 migrations and run the test**

Add `migration_registry_is_exactly_0001_through_0039` to `platform.rs`, comparing `MigrationName::name()` values in order. Run: `cargo test -p ryokai-migration --test platform -- --nocapture`
Expected: PASS with 39 exact names and 39 ledger entries.

- [ ] **Step 6: Commit platform migrations**

```bash
git add db/migration/src db/migration/tests/platform.rs
git commit -m "feat(db): complete SeaORM migration history"
```

### Task 7: Catalog, Security, and Atomicity Parity

**Files:**
- Modify: `db/migration/tests/support/mod.rs`
- Create: `db/migration/tests/parity.rs`
- Create: `db/migration/tests/security.rs`
- Reference during this task: `db/migrations/*.sql`

**Interfaces:**
- Consumes: all 39 SeaORM migrations.
- Produces: `CatalogSnapshot` normalized from `pg_catalog` and `information_schema`.
- Produces: temporary `apply_legacy_sql(&DatabaseConnection, migration_dir: &Path)` used only until Task 8.

- [ ] **Step 1: Write the failing catalog parity test**

Add `seaorm_catalog_matches_legacy_catalog`. Start two isolated PostgreSQL 18 containers, apply the legacy SQL to one and SeaORM to the other, normalize owner/database-specific values, and compare tables, columns, defaults, constraints, indexes/predicates, enum labels/order, functions, triggers, RLS flags/policies, role attributes, table grants, column grants, default privileges, and fixed seed rows.

- [ ] **Step 2: Write the failing security and atomicity tests**

Add `existing_role_with_wrong_attributes_fails_closed`, `failed_migration_is_atomic`, `up_is_idempotent_and_records_exact_history`, and `unscoped_application_role_fails_closed`. The role mismatch test must create `ryokai_app` with `SUPERUSER` before migration and assert the error names the mismatched attribute. The atomicity test uses a test-only migration that creates a table then issues invalid DDL and asserts neither table nor ledger row survives.

- [ ] **Step 3: Run parity and security tests to expose differences**

Run: `cargo test -p ryokai-migration --test parity --test security -- --nocapture`
Expected: FAIL with catalog or security differences that identify translation gaps.

- [ ] **Step 4: Fix only semantic differences in migration modules/helpers**

For every catalog difference, update the owning migration or typed PostgreSQL helper. Do not normalize away meaningful differences in predicates, grants, role attributes, defaults, or function definitions. Formatting and owner/database names are the only permitted normalization.

- [ ] **Step 5: Run the complete migration suite**

Run: `cargo test -p ryokai-migration -- --nocapture`
Expected: PASS for CLI, helper, batch, catalog, role, RLS, atomicity, ordering, and idempotence checks.

- [ ] **Step 6: Commit parity fixes and tests**

```bash
git add db/migration
git commit -m "test(db): prove SeaORM migration parity"
```

### Task 8: Remove Legacy SQL and Make SeaORM Authoritative

**Files:**
- Delete: `db/migrations/0001_foundations.sql` through `db/migrations/0039_preview_environments.sql`
- Delete: `db/migration/tests/parity.rs`
- Modify: `db/migration/tests/support/mod.rs`
- Create: `db/migration/tests/source_policy.rs`
- Modify: `README.md`
- Modify: `db/SCHEMA.md`
- Modify: `docs/ARCHITECTURE.md`
- Modify: `docs/ROADMAP.md`
- Modify: `deploy/local/compose.yaml` if it references the retired runner
- Modify: `.gitignore` only if migration-specific ignores are needed

**Interfaces:**
- Consumes: passing parity evidence from Task 7.
- Produces: SeaORM as the sole migration implementation and permanent fresh-database/security tests.

- [ ] **Step 1: Write the failing source-policy test**

Add `database_history_contains_no_raw_sql_migration_files`. Resolve the repository root from `CARGO_MANIFEST_DIR`, walk `db`, and assert there are no `.sql` files under a `migrations` directory and no `execute_unprepared` occurrence outside `db/migration/src/postgres.rs`.

- [ ] **Step 2: Run the source-policy test before deletion**

Run: `cargo test -p ryokai-migration --test source_policy`
Expected: FAIL listing the 39 legacy SQL files.

- [ ] **Step 3: Remove the legacy SQL history and temporary parity side**

Delete `db/migrations`, `parity.rs`, and the legacy SQL execution helper. Keep the permanent fresh-schema, security, atomicity, ordering, and idempotence tests.

- [ ] **Step 4: Update commands and architecture documentation**

Document `DATABASE_URL_OWNER=... cargo run -p ryokai-migration -- up` and `status`. Replace references to raw/forward-only SQL files with the SeaORM crate, state that PostgreSQL extensions are centralized in `postgres.rs`, and update the repository layout.

- [ ] **Step 5: Run final focused verification**

Run: `cargo test -p ryokai-migration -- --nocapture`
Expected: PASS.

Run: `cargo check -p ryokai-web-ui && cargo test --manifest-path workers/Cargo.toml`
Expected: PASS, proving the new workspace member did not break the Leptos UI or workers.

Run: `rg -n "execute_unprepared|Statement::from_string" db/migration/src --glob '*.rs'`
Expected: matches only `db/migration/src/postgres.rs`.

Run: `find db -path '*/migrations/*.sql' -print`
Expected: no output.

- [ ] **Step 6: Commit the cutover**

```bash
git add -A db Cargo.toml Cargo.lock README.md docs deploy/local/compose.yaml .gitignore
git commit -m "refactor(db): replace SQL migrations with SeaORM"
```
