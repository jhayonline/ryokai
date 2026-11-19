# SeaORM Migration Design

**Status:** Proposed
**Date:** 2026-11-19

## Intent

Replace Ryokai's 39 standalone PostgreSQL migration files with maintainable Rust
migrations built on `sea-orm-migration` and SeaQuery. Normal schema work should be
typed and composable. PostgreSQL features that SeaQuery does not model—roles, grants,
row-level-security policies, trigger functions, and comments—should be isolated behind
one small, reviewed extension layer instead of spread through every migration.

There is no existing Ryokai database whose data or migration ledger must be preserved.
Development databases can be recreated from the new migration history.

## Goals

- Make `db/migration` the only authoritative migration implementation.
- Preserve the ordering and intent of all existing migrations `0001` through `0039`.
- Express tables, columns, foreign keys, PostgreSQL enums, indexes, and seed data with
  SeaORM/SeaQuery builders.
- Preserve all current role grants, column-level privileges, RLS policies, triggers,
  constraints, partial indexes, and fail-closed tenant boundaries.
- Keep migrations forward-only and atomic on PostgreSQL.
- Provide a Rust CLI for applying migrations and inspecting migration status.
- Leave the repository with no standalone SQL migration files.

## Non-goals

- This project does not convert worker persistence from `tokio-postgres` to SeaORM.
- It does not generate SeaORM entities or redesign the database schema.
- It does not collapse the migration history into one initial-schema migration.
- It does not change table names, columns, enum values, grants, pricing, or product
  behavior.
- It does not support MySQL or SQLite. Ryokai's roles, RLS, and policies make these
  migrations intentionally PostgreSQL-specific.
- It does not preserve the retired `schema_migrations` ledger or existing databases.

## Constraints

- The repository toolchain is Rust 1.88, and the workers declare Rust 1.85 as their
  minimum. SeaORM 2.0.4 depends on a `sea-orm` release requiring Rust 1.94. The first
  migration implementation will therefore pin `sea-orm-migration` 1.1.19, which
  supports the current toolchain. Moving to SeaORM 2 is a separate toolchain upgrade.
- Migration execution uses the database owner connection, because creating roles,
  functions, policies, and grants is intentionally unavailable to application roles.
- All PostgreSQL-specific identifiers and expressions are static source definitions;
  no request data, environment value, or runtime input is interpolated into DDL.
- Role passwords remain outside schema history. Migrations create roles without
  passwords; deployment secrets provision passwords separately.

## Approaches Considered

### 1. Typed SeaORM migrations plus PostgreSQL helpers — selected

Use `SchemaManager` and SeaQuery for supported DDL. Put unavoidable PostgreSQL DDL in
typed helper functions in `postgres.rs`. This removes standalone SQL files, keeps most
schema changes compiler-visible, and concentrates the security-sensitive escape hatch
in one place.

### 2. Raw SQL copied into Rust migration modules — rejected

This would adopt SeaORM's ledger and CLI but retain the maintenance problem. Moving a
large SQL string from `.sql` to `.rs` does not make it typed, composable, or easier to
review.

### 3. Build complete SeaQuery AST support for every PostgreSQL feature — rejected

Custom AST nodes for roles, grants, RLS policy expressions, PL/pgSQL functions, and
triggers would remove SQL strings entirely, but Ryokai would then own a small DDL
compiler. That is more maintenance than the migrations it replaces. Typed, static
helpers give the useful safety boundary without inventing an ORM extension framework.

## Repository Structure

```text
db/
├── migration/
│   ├── Cargo.toml
│   └── src/
│       ├── lib.rs
│       ├── main.rs
│       ├── postgres.rs
│       ├── identifiers.rs
│       ├── m0001_foundations.rs
│       ├── m0002_tenancy.rs
│       ├── ...
│       └── m0039_preview_environments.rs
└── SCHEMA.md
```

`db/migration` becomes a member of the root Cargo workspace. `lib.rs` implements
`MigratorTrait` and returns all 39 migrations in order. `main.rs` exposes only the
forward-safe `up` and `status` commands. It does not advertise `down`, `fresh`,
`refresh`, or `reset`, because commands that always fail are misleading and commands
that drop a database are outside migration ownership. Local resets recreate the
disposable PostgreSQL database explicitly, then run `up`.

The old `db/migrations/*.sql` files are removed only after schema-equivalence checks
pass.

## Migration Shape

Every module keeps the old numeric boundary and descriptive name. For example,
`0002_tenancy.sql` becomes `m0002_tenancy.rs`; its `up` method creates the same enums,
tables, indexes, triggers, and grants before returning.

Supported objects use SeaQuery builders:

- `Table::create`, `Table::alter`, and typed `ColumnDef` values;
- `ForeignKey::create` with the existing delete behavior;
- PostgreSQL `Type::create().as_enum(...)` for enums;
- `Index::create`, including unique and partial indexes where supported;
- `Query::insert` for fixed seed rows;
- typed identifiers deriving `Iden` rather than repeated string table names.

Migration `down` methods return an explicit forward-only error. A no-op rollback would
falsely report success, and destructive production rollback is not part of Ryokai's
database policy. Local resets recreate the disposable database and run `up` again.

## PostgreSQL Extension Boundary

`postgres.rs` is the only module allowed to call `execute_unprepared` or construct a
custom PostgreSQL DDL statement. It exposes narrow operations such as:

- `ensure_role(RoleSpec)`;
- `grant_database_connect(Role)` and `grant_schema_usage(Role)`;
- `grant_table(GrantSpec)` and `grant_columns(ColumnGrantSpec)`;
- `alter_default_privileges(DefaultPrivilegeSpec)`;
- `create_function(FunctionSpec)`;
- `create_trigger(TriggerSpec)`;
- `enable_rls(Table)` and `create_policy(PolicySpec)`;
- `comment_on(CommentSpec)`.

The public specifications use enums or validated static identifier types. SQL bodies
for functions and policy predicates remain static constants beside the migration that
owns their meaning, but they pass through the centralized helper for quoting and
statement construction. Dynamic values use bound parameters wherever PostgreSQL DDL
allows them. No arbitrary `String` is accepted by the helper API.

Database-scoped grants target the database named by the active owner connection, not
a literal `ryokai` database. The helper reads `current_database()`, validates the
returned identifier, and quotes it using one shared identifier routine before issuing
the grant. This is the sole runtime-derived DDL identifier; it comes from PostgreSQL,
not user input, and allows disposable parity databases to use distinct names.

`ensure_role` creates a missing role, but it does not silently repair or preserve a
role whose security attributes differ from `RoleSpec`. It fails with the expected and
observed attributes. Cluster-global role changes are operator-visible security
operations, and an unexpected `BYPASSRLS`, `SUPERUSER`, inheritance, or login setting
must stop the migration rather than be normalized quietly.

This boundary is deliberately PostgreSQL-only. It should fail clearly if invoked with
another database backend.

## Migration Ledger and Execution

SeaORM owns the `seaql_migrations` table. Because no database data must be preserved,
there is no import from the retired `schema_migrations` ledger and no baseline mode.

The CLI reads `DATABASE_URL_OWNER`, falling back to `DATABASE_URL` for local use. Each
PostgreSQL migration runs atomically. A failed migration leaves the database at the
last fully applied version.

The CLI should show a clear error when the connection role cannot create roles or
policies. It must never silently retry using a less-privileged application connection.

## Conversion Sequence

1. Add the migration crate and PostgreSQL helper boundary.
2. Convert foundations, tenancy, and RLS first (`0001`–`0008`) because every later
   migration depends on their identifiers and security helpers.
3. Convert deployment and worker-role migrations (`0009`–`0020`).
4. Convert wallet, payment, notification, and sleep migrations (`0021`–`0032`).
5. Convert datastore, hostname, and preview migrations (`0033`–`0039`).
6. Verify a fresh database and compare its catalog with one built from the legacy SQL.
7. Remove `db/migrations`, update documentation and deployment commands, then retain
   only the SeaORM migration crate.

## Verification

Before removing the SQL history, automated integration checks create two isolated
disposable PostgreSQL clusters: one running the current SQL migrations and one running
SeaORM. Separate clusters are required because roles and their attributes are
cluster-global and cannot be compared independently in two databases on one server.
A catalog comparison verifies the objects whose equivalence matters:

- tables, columns, types, defaults, nullability, and generated values;
- primary keys, foreign keys, unique constraints, checks, and indexes;
- enum names and values;
- functions and triggers;
- RLS enablement and policy commands/predicates;
- roles, role attributes, table privileges, and column privileges;
- fixed seed data.

Additional checks apply all SeaORM migrations to a blank database, confirm 39 ledger
entries, rerun `up` as a no-op, and verify that an application role without a workspace
scope cannot read tenant rows. Unit tests cover identifier validation and SQL emitted
by every PostgreSQL helper.

After equivalence is established, the legacy-database side of the comparison and the
SQL files are removed. The permanent suite keeps the fresh migration, ledger,
catalog-security, and RLS checks.

## Failure Modes and Safeguards

- **SeaQuery silently emits different DDL:** compare PostgreSQL catalogs, not rendered
  SQL formatting.
- **Security weakens during translation:** treat roles, grants, policies, and RLS as
  first-class parity data and test through the restricted application role.
- **A helper allows unsafe interpolation:** helper inputs are static typed identifiers;
  arbitrary strings are private to the extension module, with the connected database
  name as the one validated and quoted runtime identifier.
- **An existing role has unsafe attributes:** fail closed and report the mismatch;
  never silently grant, revoke, or preserve unexpected privilege.
- **Forward-only rollback appears successful:** every `down` returns a deliberate,
  descriptive error.
- **SeaORM version forces an unrelated compiler upgrade:** pin 1.1.19 under the current
  Rust toolchain and document the future SeaORM 2 upgrade separately.
- **A migration is reordered:** keep numeric module names and assert the migrator list
  contains exactly `m0001` through `m0039` in order.

## Completion Criteria

- The root workspace includes `db/migration`.
- `cargo run -p ryokai-migration -- up` builds an empty PostgreSQL database completely.
- `cargo run -p ryokai-migration -- status` reports all 39 migrations applied.
- The catalog and restricted-role parity checks pass.
- No `.sql` migration files remain under `db`.
- No migration module contains ad-hoc `execute_unprepared`; only `postgres.rs` may use
  that escape hatch.
- Documentation uses the Rust migration commands and no longer describes the deleted
  SQL migration runner.
