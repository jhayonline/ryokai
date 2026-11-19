# Loco Backend Foundation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the existing Leptos application boot inside a pinned Loco server with the existing SeaORM migration history, PostgreSQL configuration, health endpoints, and Rust-only CI intact.

**Architecture:** `apps/web` remains one package with distinct `hydrate` and `ssr` feature graphs. Loco owns server boot and its Axum router; a local Leptos host module merges SSR page routes and static assets into that router without changing the UI. `db/migration` remains the single migration history and is upgraded to the SeaORM major used by Loco before application entities are added.

**Tech Stack:** Rust 1.94, Loco 1.3.1, Axum 0.8, Leptos 0.8.22, SeaORM/SeaORM Migration 2.0, PostgreSQL 18, Valkey 8, cargo-leptos

**Spec:** `docs/superpowers/specs/2026-11-19-loco-rust-backend-design.md`

## Global Constraints

- Preserve the current Leptos route tree, rendered markup, styling, globe behavior, and hydration behavior.
- Loco is the only server application shell; specialized HTTP behavior stays inside its Axum router.
- `hydrate` must not compile Loco, SeaORM, migration, queue, mailer, or server configuration code.
- Pin `loco-rs` to exactly `1.3.1`; it requires Rust `1.94` and SeaORM `2.0`.
- Use `default-features = false` for Loco; enable only `auth`, `auth_session`, `cli`, `with-db`, `db-postgres`, `compression`, `mailer`, and `worker_redis` for SSR.
- Do not enable Loco's SQLite, Tera view, generator, in-memory cache, cloud-storage, OAuth, or notification features in this foundation.
- `db/migration` remains authoritative and retains all 39 ordered migrations.
- The web database connection uses `DATABASE_URL`; migration commands use `DATABASE_URL_OWNER`.
- No JavaScript, TypeScript, Node, or Bun source/tooling is introduced.
- Preserve the untracked `ryokai-logo.svg`; it is outside this work.

## Review Focus

- Running the cargo-leptos server binary with no CLI arguments must start the development server rather than exit with Clap help; Task 4 pins this dispatch behavior.
- `/api/**` misses must not be swallowed by the Leptos page fallback and returned as HTML; Task 4 pins the API 404 boundary.
- The browser WASM dependency graph must contain no Loco, SeaORM, SQLx, mailer, or Redis crates; Tasks 1 and 4 verify the hydrate graph.
- A database-unavailable process must fail readiness and startup diagnostics clearly without exposing its URL; Task 3 covers the failure response and redaction.
- The SeaORM 2 upgrade must not reorder, rename, add, or remove migrations or weaken the schema/RLS assertions; Task 2 runs the full migration suite and an explicit history contract.

---

## Program split

This plan intentionally stops at a runnable backend foundation. The approved design's
remaining independently reviewable plans follow in this order:

1. Identity, rotating sessions, entities, and the RLS transaction gate.
2. Workspaces, teams, settings, audit, and dashboard data.
3. Projects, GitHub, deployments, revisions, rollback, and log streams.
4. Secrets, hostnames, datastores, metrics, sleep, and environment controls.
5. Usage, wallets, budgets, top-ups, and payment webhooks.
6. Production images/manifests, cluster-test replacement, and launch verification.

Each later plan consumes the interfaces established here and delivers a usable slice
through the existing Leptos UI.

### Task 1: Pin the Rust and Loco dependency contract

**Files:**
- Create: `rust-toolchain.toml`
- Create: `.cargo/config.toml`
- Modify: `Cargo.toml`
- Modify: `apps/web/Cargo.toml`
- Create: `apps/web/tests/dependency_policy.rs`

**Interfaces:**
- Consumes: the current `ssr` and `hydrate` feature split in `apps/web/Cargo.toml`.
- Produces: workspace dependency `loco-rs = "=1.3.1"`; Rust 1.94 toolchain; Cargo alias `loco = "run -p ryokai-web-ui --"`; an SSR-only path dependency on `ryokai-migration`.

- [x] **Step 1: Write the failing dependency-policy test**

Add tests that read the package manifest and toolchain file as text and pin the choices that must not drift:

```rust
#[test]
fn loco_is_pinned_postgres_only_and_ssr_only() {
    let manifest = include_str!("../Cargo.toml");
    assert!(manifest.contains("version = \"=1.3.1\""));
    assert!(manifest.contains("default-features = false"));
    for feature in ["auth", "auth_session", "cli", "with-db", "db-postgres", "compression", "mailer", "worker_redis"] {
        assert!(manifest.contains(&format!("\"{feature}\"")));
    }
    for forbidden in ["db-sqlite", "generators", "cache_inmem", "auth_oauth", "notifications"] {
        assert!(!manifest.contains(&format!("\"{forbidden}\"")));
    }
    let hydrate = manifest.split("hydrate = [").nth(1).unwrap().split(']').next().unwrap();
    assert!(!hydrate.contains("loco"));
    assert!(!hydrate.contains("sea-orm"));
}

#[test]
fn toolchain_matches_loco_msrv() {
    let toolchain = include_str!("../../../rust-toolchain.toml");
    assert!(toolchain.contains("channel = \"1.94.0\""));
    assert!(toolchain.contains("wasm32-unknown-unknown"));
}
```

- [x] **Step 2: Run the policy test and verify it fails**

Run: `cargo test -p ryokai-web-ui --test dependency_policy -- --nocapture`

Expected: FAIL because Loco and `rust-toolchain.toml` are not present.

- [x] **Step 3: Add the pinned toolchain and dependency features**

Set `rust-toolchain.toml` to Rust `1.94.0`, profile `minimal`, components `rustfmt` and `clippy`, and target `wasm32-unknown-unknown`. Add workspace `rust-version = "1.94"`, the exact Loco dependency, and the SeaORM 2 dependencies shared by the server and migration crate.

In `apps/web/Cargo.toml`, keep Loco, SeaORM, and `ryokai-migration` optional and activate them only from `ssr`. Do not add them to `hydrate` or default features.

- [x] **Step 4: Add the Cargo alias**

Create `.cargo/config.toml`:

```toml
[alias]
loco = "run -p ryokai-web-ui --"
```

- [x] **Step 5: Verify the policy and both feature graphs**

Run:

```bash
cargo test -p ryokai-web-ui --test dependency_policy -- --nocapture
cargo tree -p ryokai-web-ui --no-default-features --features hydrate --target wasm32-unknown-unknown | rg 'loco-rs|sea-orm|sqlx|lettre|redis' && exit 1 || true
cargo check -p ryokai-web-ui --no-default-features --features hydrate --target wasm32-unknown-unknown
```

Expected: policy tests PASS; `rg` finds no server dependency; hydrate check PASS.

- [x] **Step 6: Commit**

```bash
git add rust-toolchain.toml .cargo/config.toml Cargo.toml Cargo.lock apps/web/Cargo.toml apps/web/tests/dependency_policy.rs docs/superpowers/specs/2026-11-19-loco-rust-backend-design.md docs/superpowers/plans/2026-11-19-loco-foundation.md
git commit -m "build(web): pin Loco backend foundation"
```

### Task 2: Align the authoritative migrations with SeaORM 2

**Files:**
- Modify: `db/migration/Cargo.toml`
- Modify only as required by SeaORM 2 compilation: `db/migration/src/**/*.rs`
- Modify only as required by SeaORM 2 compilation: `db/migration/tests/**/*.rs`
- Create: `db/migration/tests/history.rs`

**Interfaces:**
- Consumes: workspace SeaORM 2 dependency and `ryokai_migration::Migrator`.
- Produces: `ryokai_migration::Migrator: MigratorTrait` from the same SeaORM major Loco consumes, preserving exactly 39 ordered migrations.

- [x] **Step 1: Add the migration-history contract test**

```rust
use ryokai_migration::Migrator;
use sea_orm_migration::MigratorTrait;

#[test]
fn migration_history_keeps_all_versions_in_order() {
    let names = Migrator::migrations()
        .iter()
        .map(|migration| migration.name().to_string())
        .collect::<Vec<_>>();
    assert_eq!(names.len(), 39);
    assert_eq!(names.first().map(String::as_str), Some("m0001_foundations"));
    assert_eq!(names.last().map(String::as_str), Some("m0039_preview_environments"));
    assert!(names.windows(2).all(|pair| pair[0] < pair[1]));
}
```

- [x] **Step 2: Switch the migration crate to the workspace SeaORM 2 dependency**

Replace the direct `=1.1.19` declaration with `sea-orm-migration.workspace = true`. Retain PostgreSQL, Tokio rustls, UUID, chrono, and JSON features in the workspace declaration.

- [x] **Step 3: Compile and record the SeaORM 2 API failures**

Run: `cargo test -p ryokai-migration --test history --no-run`

Expected: compilation identifies only concrete SeaORM 2 API changes; no migration is removed or replaced to avoid an error.

- [x] **Step 4: Make the minimal SeaORM 2 compatibility edits**

Update imports, trait signatures, and builder calls only where the compiler requires it. Preserve every migration name, statement, PostgreSQL helper, constraint, role, policy, and test assertion.

- [x] **Step 5: Run the complete migration verification**

Run:

```bash
cargo test -p ryokai-migration -- --nocapture
cargo run -p ryokai-migration -- status
```

Expected: all migration, security, billing, platform, CLI, and source-policy tests PASS; status reports all 39 migrations consistently when the local database is available.

- [x] **Step 6: Commit**

```bash
git add Cargo.lock db/migration
git commit -m "refactor(db): align migrations with SeaORM 2"
```

### Task 3: Introduce the Loco application shell and health boundary

**Files:**
- Move: `apps/web/src/app.rs` to `apps/web/src/ui_app.rs`
- Modify: `apps/web/src/lib.rs`
- Replace: `apps/web/src/main.rs`
- Create: `apps/web/src/backend/mod.rs`
- Create: `apps/web/src/backend/app.rs`
- Create: `apps/web/src/backend/entrypoint.rs`
- Create: `apps/web/src/backend/controllers/mod.rs`
- Create: `apps/web/src/backend/controllers/health.rs`
- Create: `apps/web/config/development.yaml`
- Create: `apps/web/config/test.yaml`
- Create: `apps/web/config/production.yaml`
- Create: `apps/web/tests/support/mod.rs`
- Create: `apps/web/tests/loco_health.rs`
- Modify: `.env.example`

**Interfaces:**
- Consumes: `ryokai_migration::Migrator` and Loco `Hooks`.
- Produces: `backend::app::RyokaiApp`; `backend::entrypoint::run() -> loco_rs::Result<()>`; compatibility route `GET /api/health`; Loco built-ins `GET /_ping`, `GET /_health`, and `GET /_readiness`; `tests::support::TestApp` request helper.

- [x] **Step 1: Preserve the UI component under an unambiguous module name**

Move the current Leptos component module to `ui_app.rs`, retain `pub fn App() -> AnyView`, and update `lib.rs`, hydration, and existing tests to import `crate::ui_app::App`. Do not alter `UI_ROUTES` or view markup.

- [x] **Step 2: Write the failing health-route request tests**

```rust
#[tokio::test]
async fn loco_exposes_liveness_and_compatibility_health() {
    let app = support::TestApp::boot().await;
    assert_eq!(app.get("/_ping").await.status(), 200);
    let response = app.get("/api/health").await;
    assert_eq!(response.status(), 200);
    assert_eq!(response.json(), serde_json::json!({"status": "ok"}));
}

#[tokio::test]
async fn readiness_fails_cleanly_when_database_is_unavailable() {
    let response = support::TestApp::boot_with_database_url("postgres://invalid.invalid/secret").await;
    assert!(!response.stderr.contains("secret"));
    assert!(response.stderr.contains("database"));
}
```

- [x] **Step 3: Run the health test and verify it fails**

Run: `cargo test -p ryokai-web-ui --test loco_health -- --nocapture`

Expected: FAIL because no Loco `Hooks` application or test harness exists.

- [x] **Step 4: Implement `RyokaiApp` hooks**

Define `pub struct RyokaiApp` implementing `loco_rs::app::Hooks`:

- `app_name()` returns `env!("CARGO_CRATE_NAME")`;
- `boot(...)` calls `create_app::<Self, ryokai_migration::Migrator>(...)`;
- `routes(...)` starts with `AppRoutes::with_default_routes()` and adds the health controller;
- `truncate(...)` and `seed(...)` return `Ok(())` in this foundation;
- `register_tasks(...)` registers nothing yet;
- `connect_workers(...)` registers nothing yet.

The compatibility health controller returns exactly `{"status":"ok"}`. Liveness does not query dependencies. Readiness uses Loco's database-aware behavior and errors are logged without the connection URL.

- [x] **Step 5: Add environment configuration**

Development and test use environment-backed PostgreSQL and Redis URLs with the existing local defaults. Production requires explicit values. Configure host/port, JSON-capable structured logging, gzip middleware, PostgreSQL connection limits, Redis background queue with named queues `default` and `mailer`, and mailer settings without committing credentials.

Set `database.auto_migrate = false`; migrations remain an explicit deployment/CLI action.

- [x] **Step 6: Implement the server entrypoint dispatch**

Provide these signatures:

```rust
pub enum EntryMode { CargoLeptosServer, LocoCli }
pub fn entry_mode(args_len: usize, leptos_site_addr_present: bool) -> EntryMode;
pub async fn run() -> loco_rs::Result<()>;
```

`run()` invokes Loco CLI when a subcommand is present. With no subcommand and a cargo-leptos runtime environment, it boots `RyokaiApp` in `StartMode::ServerOnly` and serves on `LEPTOS_SITE_ADDR`. This preserves both `cargo loco start` and the existing `cargo leptos watch -p ryokai-web-ui` developer workflow.

- [x] **Step 7: Verify health behavior**

Run: `cargo test -p ryokai-web-ui --test loco_health -- --nocapture`

Expected: PASS with PostgreSQL available; the unavailable-database case contains no credential.

- [x] **Step 8: Commit**

```bash
git add .env.example Cargo.lock apps/web
git commit -m "feat(web): boot the backend with Loco"
```

### Task 4: Merge the existing Leptos application into Loco's Axum router

**Files:**
- Create: `apps/web/src/backend/leptos_host.rs`
- Modify: `apps/web/src/backend/app.rs`
- Modify: `apps/web/src/backend/mod.rs`
- Modify: `apps/web/src/backend/entrypoint.rs`
- Modify: `apps/web/src/main.rs`
- Create: `apps/web/tests/loco_leptos.rs`
- Modify: `apps/web/tests/hero.rs` only if imports changed

**Interfaces:**
- Consumes: `RyokaiApp`, Loco `AppContext`, `ui_app::App`, and the current static asset behavior.
- Produces: `leptos_host::router(ctx: &AppContext) -> axum::Router<AppContext>`; `leptos_host::shell(options: LeptosOptions) -> impl IntoView`; page fallback that excludes `/api/**`, `/_ping`, `/_health`, `/_readiness`, and static assets.

- [x] **Step 1: Write the failing host-boundary tests**

```rust
#[tokio::test]
async fn loco_serves_the_existing_leptos_document() {
    let app = support::TestApp::boot().await;
    let response = app.get("/").await;
    assert_eq!(response.status(), 200);
    assert!(response.text().contains("Your code"));
    assert!(response.text().contains("/pkg/ryokai-web-ui.css"));
}

#[tokio::test]
async fn unknown_api_route_is_not_rendered_as_a_leptos_page() {
    let response = support::TestApp::boot().await.get("/api/does-not-exist").await;
    assert_eq!(response.status(), 404);
    assert!(!response.text().contains("Page not found"));
    assert!(!response.headers()["content-type"].contains("text/html"));
}

#[test]
fn cargo_leptos_without_arguments_selects_server_mode() {
    assert_eq!(entry_mode(1, true), EntryMode::CargoLeptosServer);
    assert_eq!(entry_mode(2, true), EntryMode::LocoCli);
}
```

- [x] **Step 2: Run the integration test and verify it fails**

Run: `cargo test -p ryokai-web-ui --test loco_leptos -- --nocapture`

Expected: FAIL because Loco does not yet host Leptos.

- [x] **Step 3: Implement the Leptos host router**

Build the `LeptosOptions` from cargo-leptos runtime configuration, store or capture it without changing Loco's `AppContext`, and merge these concerns into Loco's router:

- generated Leptos page routes and streaming SSR shell;
- hydration scripts and meta tags;
- `/pkg/**`, `/fonts/**`, `/assets/**`, and the pinned Three.js module;
- the current Leptos 404 page for non-API browser routes;
- API and operational-route 404 responses that never fall through to Leptos HTML.

Use `Hooks::after_routes` for the merge. Do not create a second listener or nested service process.

- [x] **Step 4: Verify server rendering and route precedence**

Run:

```bash
cargo test -p ryokai-web-ui --test loco_leptos -- --nocapture
cargo test -p ryokai-web-ui --test hero -- --nocapture
```

Expected: host tests PASS; all existing hero/UI contract tests still PASS.

- [x] **Step 5: Verify hydration and the real development command**

Run:

```bash
cargo check -p ryokai-web-ui --no-default-features --features hydrate --target wasm32-unknown-unknown
cargo leptos build -p ryokai-web-ui
```

Then start `cargo leptos watch -p ryokai-web-ui`, request `/`, `/sign-in`, `/api/health`, and `/api/does-not-exist`, and stop the process.

Expected: build PASS; pages return HTML, health returns JSON, API miss returns non-HTML 404, and the globe hydrates after client-side navigation.

- [x] **Step 6: Commit**

```bash
git add Cargo.lock apps/web
git commit -m "feat(web): host Leptos inside Loco"
```

### Task 5: Replace obsolete Bun CI with foundation-level Rust checks

**Files:**
- Replace: `.github/workflows/ci.yml`
- Modify: `README.md`

**Interfaces:**
- Consumes: the root Rust workspace, nested worker workspace, Loco web package, SeaORM migration suite, and cargo-leptos build.
- Produces: passing CI jobs `format-and-lint`, `migrations`, `web`, and `workers`; accurate local commands in README.

- [x] **Step 1: Add a repository-policy assertion to the CI workflow**

The workflow must fail if tracked Node/TypeScript manifests or source return:

```bash
test -z "$(git ls-files '*.ts' '*.tsx' '*.js' '*.jsx' '*.mjs' '*.cjs' 'package.json' 'bun.lock' 'tsconfig*.json')"
```

- [x] **Step 2: Replace the deleted Bun jobs**

Create these independent jobs using the pinned `rust-toolchain.toml`:

- `format-and-lint`: `cargo fmt --all -- --check`, root clippy, and worker-workspace fmt/clippy;
- `migrations`: PostgreSQL service plus `cargo test -p ryokai-migration`;
- `web`: PostgreSQL and Valkey services, migration setup, web request/UI tests, hydrate check, and `cargo leptos build`;
- `workers`: `cargo test --manifest-path workers/Cargo.toml --all`.

Do not include Bun setup, package installation, deleted contract generation, or deleted TypeScript paths. Do not modify the cluster workflow in this foundation plan; its behavioral test replacement belongs to the final infrastructure plan.

- [x] **Step 3: Correct README setup and status claims**

Document Rust 1.94, `cargo loco start`, `cargo leptos watch -p ryokai-web-ui`, explicit migration commands, and current foundation status. Remove the claim that CI already runs deleted tests and make clear that feature APIs are restored in subsequent plans.

- [x] **Step 4: Validate workflow syntax and commands locally**

Run:

```bash
git diff --check
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p ryokai-migration
cargo test -p ryokai-web-ui
cargo check -p ryokai-web-ui --no-default-features --features hydrate --target wasm32-unknown-unknown
cargo fmt --manifest-path workers/Cargo.toml --all -- --check
cargo test --manifest-path workers/Cargo.toml --all
```

Expected: every command PASS and the CI file contains no `bun` invocation.

- [x] **Step 5: Commit**

```bash
git add .github/workflows/ci.yml README.md
git commit -m "ci: replace retired Bun checks with Rust"
```

### Task 6: Foundation acceptance gate

**Files:**
- Modify only for blocking corrections: files introduced or changed in Tasks 1–5
- Modify: `docs/superpowers/plans/2026-11-19-loco-foundation.md`

**Interfaces:**
- Consumes: all foundation tasks.
- Produces: an accepted base for the identity/RLS plan with no UI redesign or feature API implementation mixed in.

- [x] **Step 1: Run the clean foundation suite once**

Run:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo leptos build -p ryokai-web-ui
cargo test --manifest-path workers/Cargo.toml --all
git diff --check
```

Expected: all commands PASS.

- [x] **Step 2: Perform the four-route smoke check**

Start the app through `cargo leptos watch -p ryokai-web-ui` and verify:

```text
GET /                    200 text/html
GET /sign-in             200 text/html
GET /api/health          200 application/json
GET /api/does-not-exist  404 non-HTML
```

Confirm client-side navigation away from and back to `/` remounts the globe.

- [x] **Step 3: Confirm repository boundaries**

Run:

```bash
git ls-files | rg '\.(ts|tsx|js|jsx|mjs|cjs)$|(^|/)(package.json|bun.lock|tsconfig[^/]*\.json)$' && exit 1 || true
cargo tree -p ryokai-web-ui --no-default-features --features hydrate --target wasm32-unknown-unknown | rg 'loco-rs|sea-orm|sqlx|lettre|redis' && exit 1 || true
git status --short
```

Expected: no retired-language files; no server dependencies in WASM; only intentional plan changes and the pre-existing untracked `ryokai-logo.svg` remain.

- [x] **Step 4: Mark completed checkboxes and commit blocking corrections**

```bash
git add docs/superpowers/plans/2026-11-19-loco-foundation.md
git commit -m "docs: record Loco foundation completion"
```

