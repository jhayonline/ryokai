# Ryokai Rust Full-Stack Migration Design

Status: Draft for approval

## Intent

Replace the Next.js and TypeScript web tier with a Rust full-stack application while
preserving the current product exactly from a user's point of view. The completed
repository will use Rust for authored application and operational tooling code. The
reason for the migration is to use one language across Ryokai's stack, reduce contract
drift between the web tier and workers, and improve runtime efficiency and interaction
smoothness without redesigning the product.

The current Next.js application remains the visual and behavioral reference until the
Leptos UI has proved parity. It is not deleted, modified, or removed from service during
the UI phase. Backend replacement starts only after that UI gate has passed, and no
production routing changes until the complete Rust stack is ready for an atomic cutover.

## Current state

The web tier is not only a frontend. It currently contains:

- 18 rendered pages and 38 API route handlers;
- 65 TSX page/component files, including 32 interactive client components;
- authentication, sessions, email verification, authorization and tenant guards;
- PostgreSQL access protected by transaction-local row-level-security scope;
- GitHub App, Paystack, email, Redis, webhook, SSE, deployment, billing, secrets,
  hostname, datastore, metrics and sleep-management behavior;
- approximately 20,000 non-test source lines and 1,830 test lines;
- 3,733 lines of authored CSS, 856 component class assignments, responsive layouts,
  animations and reduced-motion behavior;
- a custom animated Three.js globe and generated geographic/technology data.

TypeScript also exists outside `apps/web` in database commands and tests, cluster and
deployment tests, notification tooling, and the cross-language contract generator.
Three tracked JavaScript files exist under the web application's vendored assets.

The existing Rust workers are a nested Cargo workspace under `workers/`. PostgreSQL
SQL migrations remain the durable schema history and include extensive RLS, monetary,
idempotency and tenancy invariants.

## Goals

1. Replace the entire Next.js web/server tier with Leptos SSR and hydration on Axum.
2. Use SeaORM as the application ORM and database connection abstraction.
3. Preserve all current user-visible UI, copy, layout, colors, typography, responsive
   behavior, animations, accessibility behavior and interaction states with no
   intentional design change.
4. Preserve existing production data, page URLs, API paths, webhook endpoints,
   cookies, redirects, status codes, JSON shapes, SSE behavior and authorization
   semantics unless a compatibility test proves a path is private and safely removable.
5. Preserve PostgreSQL RLS as a mandatory defense boundary, including transaction-local
   workspace and user scope and the special sign-up rescoping flow.
6. Replace tracked TypeScript and JavaScript throughout the repository with Rust.
7. Use Tailwind utility classes in Leptos views with no authored `.css` files.
8. Keep Three.js for exact globe fidelity through Rust-authored `wasm-bindgen`
   bindings. JavaScript generated for WASM and the pinned Three.js distribution are
   build artifacts, not tracked source.
9. Consolidate shared contracts and operational commands into the Rust workspace so
   web and worker code share Rust types directly.
10. Keep the existing service usable as the reference throughout development and make
    the production cutover reversible.
11. Meet or improve the current application's measured server-response, hydration and
    interaction performance under equivalent conditions.

## Non-goals

- No visual refresh, copy rewrite, information-architecture change or new product
  feature is part of this migration.
- No PostgreSQL schema redesign is planned merely to suit SeaORM.
- No replacement of Three.js with a Rust renderer is planned; the objective is exact
  behavior with Rust-authored application code, not a JavaScript-free browser runtime.
- No replacement of Kubernetes, PostgreSQL, Redis, Paystack, GitHub or the existing
  Rust worker responsibilities is planned.
- No broad rewrite of proven SQL into ORM expressions is required where explicit SQL
  is safer or clearer.
- Declarative infrastructure and data formats such as SQL, YAML, TOML, JSON and
  Markdown are not considered application-language violations.

## Anti-goals

The migration is a failure if it technically uses Rust but changes the product's UI,
weakens tenancy or monetary invariants, breaks integrations, requires a long outage,
ships a temporary mixed production architecture as the final state, or hides generated
JavaScript in source control merely to make the build work.

## Constraints and settled decisions

- The selected delivery approach is a parallel replacement with a strict UI-first
  sequence: Next.js remains the oracle while the Leptos UI is completed, then the Rust
  backend is implemented behind the approved UI.
- The UI phase uses deterministic typed fixtures for all page, role, empty, loading,
  success and failure states. It does not add temporary read APIs to Next.js or bind
  Leptos components to server contracts that are scheduled for deletion.
- Completing UI parity does not authorize deleting the Next.js tree. It becomes a
  read-only reference after the parity gate and remains recoverable until the final
  full-stack cutover and stabilization window have passed.
- Leptos provides SSR and browser hydration; Axum owns HTTP routing and middleware.
- SeaORM is used for entities, relations, connection pooling and ordinary CRUD.
- Complex PostgreSQL operations may use SeaQuery or parameterized raw SQL through the
  SeaORM connection/transaction. Wallet settlement, metering, advisory locking,
  PostgreSQL-specific expressions and RLS setup must remain explicit where appropriate.
- The existing SQL migrations stay authoritative initially. A Rust migration runner
  replaces `db/migrate.ts`; the migration files themselves are retained.
- All tenant data access goes through a scoped transaction abstraction that calls
  `set_config('ryokai.workspace_id', ..., true)` and
  `set_config('ryokai.user_id', ..., true)` before queries. Transaction-local scope is
  required so pooled connections cannot leak one request's scope into another.
- Identity queries that legitimately precede tenant scope have a deliberately narrow
  unscoped path. Tenant repositories cannot receive an unscoped connection.
- The repository contains no tracked `.ts`, `.tsx`, `.js`, `.jsx` or `.mjs` source at
  completion. Generated WASM glue, Tailwind output and fetched third-party JavaScript
  live under ignored build directories.
- A pinned Tailwind standalone build tool scans Rust view sources. Its minimal input
  and final CSS asset are generated during the build, so no CSS source file is tracked.
  Exceptional keyframes or theme declarations are generated from Rust-owned build
  configuration rather than placed in a CSS source file.
- Three.js is version-pinned and integrity-checked when fetched during the build. Rust
  owns the globe lifecycle, scene setup, events and animation through `wasm-bindgen`
  bindings. Shader source may remain embedded as Rust string constants.
- The browser necessarily executes generated JavaScript glue and Three.js. "Rust-only"
  refers to authored and tracked application code, as agreed.
- Build artifacts are not committed. If an artifact ever must be committed for a
  deployment constraint, it is marked accurately as generated in `.gitattributes`.

### Calls made during builder review

- **Reference freeze:** the current Next.js UI is under a feature freeze for the
  migration. Critical security and production fixes may still land, but each such fix
  must be classified as UI-affecting or backend-only; UI-affecting fixes require a new
  baseline and the equivalent Leptos change before parity can be approved. The existing
  Next.js security advisory warning is tracked under this rule: an upgrade is handled
  as a separate security change and refreshes affected baselines rather than being
  silently mixed into the UI port.
- **Session continuity:** active users must remain authenticated through cutover and
  rollback. The Rust service must decode the existing cookie/token format or implement
  a dual-codec rotation/exchange path. A planned mass sign-out is not acceptable.
- **Visual matrix:** required viewport baselines are 1440×1000, 1280×800, 768×1024,
  390×844 and 360×800. Stable comparisons use device-pixel ratio 1; representative
  mobile checks also run at native high DPR. The matrix covers observer, engineer,
  maintainer and owner roles plus unauthenticated routes. The current single visual
  theme is tested, along with normal and reduced-motion modes. Static surfaces use an
  exact diff; font and canvas pixels may use a maximum one-channel delta of 2/255 on no
  more than 0.05% of pixels, provided no geometry, text wrapping or visible artifact
  differs.
- **Performance gate:** compare representative SSR and API p50/p95 latency, TTFB, LCP,
  INP, CLS, hydration-ready time, browser memory after steady state, and compressed
  WASM/CSS/JavaScript transfer size. Measurements use the same release hardware,
  fixtures and browser, with warm and cold runs separated. Five test batches establish
  confidence; a regression greater than 10% beyond observed baseline variance blocks
  cutover, and Core Web Vitals may not move to a worse rating.
- **Rollback window:** retain the known-good Next.js image, compatible database/event
  formats and operational rollback for seven days after cutover. Roll back immediately
  for any tenancy/security breach, monetary invariant failure, unrecoverable session
  incompatibility, or critical workflow failure; sustained error-rate or latency
  regression outside the performance/error budget also triggers rollback.
- **Test resources:** ordinary parity tests run from deterministic fixtures against
  local production-like PostgreSQL roles/RLS, Redis and provider fakes. Integration
  smoke tests use existing provider sandboxes where credentials are available. Chromium
  is automated in CI; Firefox and Edge are automated where supported; Safari receives
  a required pre-cutover run on macOS infrastructure. Missing external credentials do
  not block implementation, but the corresponding production smoke gate remains open
  until an authorized environment is available.

## Approaches considered

### 1. Parallel replacement with UI-first parity — selected

Build a Rust application beside the unchanged Next.js application, but settle the
visible product first. Port every route and interactive state to Leptos using typed,
deterministic reference fixtures. Run both UIs at separate origins and compare them
continuously. Once UI parity is approved, freeze the Leptos view contract and replace
the backend with Axum, SeaORM and the existing external integrations. Connect real data
through providers whose view models already match the fixture types.

This retains a trustworthy visual oracle, gives the 1:1 requirement an independent
acceptance gate, and avoids shipping temporary Next-to-Leptos APIs. The fixture provider
is test infrastructure, not a production adapter: the production provider is added in
the backend phase. This temporarily duplicates the UI and requires discipline to keep
the fixture view models free of backend-specific assumptions.

### 2. Backend-first replacement — rejected

Replace Next.js route handlers with Axum/SeaORM while keeping React, then port the UI.
This validates high-risk server behavior early, but it introduces a temporary
TypeScript-to-Rust boundary, makes cookies and error contracts serve two architectures,
and requires adapter work that is discarded after the Leptos migration.

### 3. Leptos directly coupled to existing Next.js APIs — rejected

Build Leptos against the existing Next.js APIs, then replace those APIs with Rust.
This produces visible progress quickly, but forces authentication, SSR and server
function decisions around a backend scheduled for deletion. It creates the most
throwaway integration work and gives weak assurance about full-stack behavior.

## Target architecture

The final repository is one top-level Cargo workspace. During migration the existing
`apps/web` Next.js application stays in place and the Rust replacement lives at a
temporary distinct path such as `apps/web-rs`. During the UI phase, a fixture-backed
preview binary renders the complete Leptos route tree without calling the Next backend.
At final cutover the Next.js tree is removed and the Rust web crate takes the canonical
`apps/web` role.

The exact crate names are a builder decision, but the architecture must keep these
boundaries:

- **Web application:** Leptos components, routes, server functions, hydration entry and
  Axum server assembly.
- **UI view models:** serializable, presentation-shaped types and provider traits shared
  by deterministic reference fixtures and the later production application services.
  Leptos components never depend on SeaORM entities or Next.js response types.
- **Domain contracts:** shared serializable types, money units, enums, validation and
  wire-format rules used by web and workers.
- **Data access:** SeaORM entities, repositories, scoped transaction gate and explicit
  PostgreSQL query modules.
- **Application services:** authentication, workspaces, deployments, usage, billing,
  secrets, hostnames and datastores, independent from Leptos components.
- **Integrations:** GitHub, Paystack, mail, Redis, notifications and cryptography behind
  traits that can use sandbox implementations in tests.
- **Operational tooling:** Rust binaries or an `xtask` replacing Bun database,
  notification, contract-generation, asset-generation and cluster-test utilities.
- **Workers:** the current worker crates, incorporated into the top-level workspace and
  consuming the same domain and data crates where their privilege boundaries allow it.

Leptos server functions may be used for internal UI operations, but they do not replace
stable public or integration-facing HTTP contracts. Axum routes retain health checks,
webhooks, SSE issuance/streaming and any existing API contract needed for compatibility.
Authorization remains in the service/HTTP boundary, not only in UI routing.

## UI and visual-parity contract

The Next.js application is the visual oracle. Before porting, the migration captures a
baseline matrix for every page and significant component state at agreed desktop,
tablet and mobile viewports. The matrix includes authenticated roles, loading, empty,
success, validation, server-error, disabled, hover, focus, expanded, streaming and
reduced-motion states where applicable.

Leptos markup is styled with Tailwind utility tokens directly in `view!` macros.
Arbitrary values are acceptable when required to reproduce an existing measured value;
the migration must not round the current design to a nearby Tailwind default. Reusable
Rust constants or components may centralize repeated utility strings without creating
a second styling system.

Visual regression runs both applications with the same fonts, fixture data, viewport,
browser build, color scheme and deterministic clock. Animations are paused or captured
at named deterministic frames. Layout, text, color and static imagery are expected to
match exactly. Canvas and font-antialiasing comparisons may use only a small documented
per-pixel tolerance to ignore renderer noise; no perceptible or structural difference
is accepted. There are no approved intentional UI differences.

The Three.js globe keeps the same geometry, shaders, camera, colors, breakpoints,
animation timing, pointer behavior and reduced-motion behavior. Rust code owns event
listener cleanup and renderer disposal so repeated Leptos mounting does not leak GPU or
browser resources.

Accessibility parity includes semantic elements, labels, keyboard navigation, focus
visibility, live updates and reduced-motion handling. Existing behavior is the floor;
fixing an unrelated accessibility defect is a separately reviewed change unless needed
to make the Rust implementation function correctly.

## Data and security design

SeaORM entities are generated or written against the existing database rather than
driving a new schema. Domain/wire models are separate from database entities so API
compatibility and secret exclusion do not depend on table layout.

The scoped transaction abstraction is the only sanctioned entry for tenant
repositories. It must support:

1. fixed workspace/user scope for ordinary requests;
2. transaction-local rescoping for account creation and invitation flows;
3. explicitly unscoped identity/credential queries that cannot access tenant
   repositories;
4. nested service operations sharing the same transaction;
5. tests proving scope is cleared when a pooled connection is reused.

Existing database roles stay non-owner and `NOBYPASSRLS`. The rewrite must retain or
improve tests for cross-tenant reads/writes, missing scope, role capabilities,
idempotency, monetary arithmetic, wallet locking and webhook replay. No floating point
enters money paths. Secret, password and token values remain redacted from logs and
excluded from serializable public models.

## Compatibility design

The Rust application preserves every current route and behavior by default. Black-box
contract tests compare Next.js and Rust responses for method, path, status, headers,
cookies, redirect destination and normalized response body. Mutation tests use separate
equivalent database instances so the applications cannot affect each other's result.

Webhook tests replay the same signed fixtures. SSE tests compare authentication,
reconnect/cursor semantics, event ordering and terminal behavior rather than timing
individual packet boundaries. External provider tests use the existing sandbox/fake
implementations and do not send real payments, email or GitHub mutations.

Existing session cookies remain valid across cutover if their cryptographic format and
keys allow it. If the present format cannot be consumed safely in Rust, the cutover
must provide a deliberate compatibility/rotation path rather than silently logging out
everyone; this is verified before production switch.

## Rust-only repository conversion

The migration removes the Next.js tree, root JavaScript workspace files, Bun lockfile,
TypeScript configs and tracked vendored JavaScript after cutover. Non-web TypeScript is
replaced as follows:

- database migration and role commands become Rust CLI subcommands;
- database isolation and API tests become Rust integration tests;
- cluster/platform tests become Rust test binaries or `xtask` commands;
- notification dispatch becomes a Rust command or worker entry point;
- geographic and technology asset generation becomes Rust build/xtask functionality;
- cross-language contract generation is retired in favor of shared Rust domain types,
  with any still-useful schema-document generation implemented in Rust.

Shell scripts that only orchestrate commands may remain temporarily during the
parallel phase. For the final Rust-only application-language result, meaningful
operational logic moves to Rust; small declarative bootstrap wrappers may remain only
where the host environment requires shell. GitHub language reporting is checked on the
final tracked tree, and generated or vendored artifacts are excluded only when that
classification is truthful.

## Migration sequence

### Phase 0: establish the oracle

- Freeze the current route, API and UI inventory.
- Capture deterministic visual baselines and black-box API fixtures.
- Record current performance, bundle, accessibility and browser behavior.
- Add parity harnesses that can target two application origins.

### Phase 1: UI mapping and immutable reference

- Approve the route/component/state mapping in the companion UI mapping design.
- Record the exact DOM semantics, computed visual tokens, fonts, assets, breakpoints,
  motion formulae, focus states and role-dependent visibility of the Next UI.
- Create deterministic fixtures for every state in the visual matrix.
- Keep `apps/web` unchanged and runnable at its own origin throughout this phase.

### Phase 2: Leptos UI parity

- Create the top-level Cargo workspace and parallel Rust web crate.
- Establish Axum, Leptos SSR/hydration, the fixture provider, route shell and error
  boundaries. No SeaORM or production backend behavior is added in this phase.
- Establish Tailwind generation with no tracked CSS and the generated-asset policy.
- Port shared primitives, auth routes, workspace console routes and the public landing
  route in the order defined by the UI mapping design.
- Port Three.js through Rust/WASM bindings and reproduce all lifecycle, motion and
  reduced-motion behavior.
- Pass the complete visual, responsive, interaction, keyboard and accessibility parity
  matrix. The user approves this gate before backend work begins.
- Stop active Next UI development after approval, but retain the source and runnable
  reference. Do not delete it or change production routing yet.

### Phase 3: Rust backend replacement

Implement production providers for the frozen UI view models. Complete each service
slice through database, HTTP/server function, integrations and tests without changing
the approved UI. The expected order is:

1. health, configuration and error/response primitives;
2. authentication, sessions, verification, password reset and invitation acceptance;
3. dashboard routing, workspace shell, navigation, team and settings;
4. projects, GitHub connection, deployments, build logs and runtime logs;
5. environments, revisions, rollback, metrics, sleep and always-warm controls;
6. secrets, hostnames and datastores;
7. usage, wallets, budgets, top-ups and payment webhooks;
8. landing-page live price and wake-latency data.

Slices may be implemented in parallel internally only when they do not share unsettled
contracts. Each slice replaces its fixture provider with an application-service
provider and must preserve the frozen view model. They are not routed to production
individually; the production architecture remains coherent until the final cutover.

### Phase 4: repository tooling and deployment

- Replace remaining TypeScript commands, tests and generators with Rust.
- Update CI to format, lint, build and test the unified Cargo workspace, compile WASM,
  generate Tailwind/Three.js assets and run browser parity suites.
- Build a production Rust web image and update Kubernetes manifests, health checks and
  local Compose tooling.
- Remove Node/Bun installation from the production image and from CI steps that no
  longer need an external frontend build tool.

### Phase 5: acceptance and cutover

- Pass all Rust unit, integration, database, contract, browser and visual tests.
- Run security and cross-tenant suites with the actual application database role.
- Compare performance against the Phase 0 baseline and investigate regressions.
- Deploy the Rust service beside Next.js, perform production-like smoke tests, then
  atomically switch service routing.
- Retain the last known-good Next.js container image and rollback procedure through a
  defined stabilization window.
- After successful stabilization, remove all tracked TypeScript/JavaScript, the Next.js
  application, Bun/Node workspace metadata and obsolete generated assets.
- Re-run repository language, clean-build and deployment verification from a fresh
  checkout.

## Verification and acceptance gates

The migration is complete only when all of the following hold:

- every existing page route renders and behaves correctly in Rust;
- every retained API/webhook/SSE route passes black-box compatibility tests;
- all visual-baseline states pass with no perceptible difference and no intentional
  design delta;
- Chromium visual tests and current Firefox/Safari/Edge functional smoke tests pass;
- keyboard, labeling, focus and reduced-motion checks meet the existing behavior;
- authentication/session migration and rollback have been exercised;
- RLS isolation and database-role tests pass using pooled connections;
- wallet, usage, payment and webhook idempotency tests pass;
- release builds contain no server secrets or server-only code in the browser WASM;
- generated JS/CSS/WASM and Three.js are reproducible, pinned and absent from Git;
- no tracked TypeScript or JavaScript source remains;
- CI, local development, Docker and Kubernetes deployment work from a clean checkout;
- measured server and interaction performance is no worse than the recorded baseline,
  subject to documented test noise rather than an assumed improvement.

## Error handling and observability

HTTP and server-function errors map to stable public responses while internal errors
retain structured context in tracing. Sensitive values are never included in traces.
Every external integration has explicit timeout and retry behavior matching current
semantics. Panics do not become the ordinary error path. Browser-visible failures keep
the current copy and interaction behavior so parity includes failure handling, not only
happy paths.

Metrics and health endpoints continue to support the existing deployment probes and
operational dashboards. The Rust service exposes enough version/build metadata to
distinguish parallel and cutover deployments without changing customer-visible pages.

## Rollback

The production routing change is reversible to the retained Next.js image during the
stabilization window. The rewrite avoids irreversible schema changes as part of the
cutover. If a schema change becomes necessary, it must be backward compatible with both
applications until the rollback window closes. Session, webhook and queued-event
formats must likewise be readable by both sides during that window.

## Estimated size

This is a project, not a small change. The current estimate is 17–27 focused working
days, including full-repository TypeScript/JavaScript removal and visual/security
verification. External credentials, undocumented production-only behavior or visual
baseline instability may extend that range; they do not justify skipping acceptance
gates.

## Builder decisions left open

The implementer may choose exact crate names and low-level module layout, specific Rust
test libraries, internal error types, tracing subscriber configuration, and the exact
pinned compatible versions of Leptos, Axum, SeaORM, `wasm-bindgen`, Tailwind and
Three.js after a foundation compatibility check. Those choices must respect the
boundaries, language policy, compatibility requirements and acceptance gates above.
