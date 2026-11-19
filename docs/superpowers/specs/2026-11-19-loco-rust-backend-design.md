# Ryokai Loco Backend Design

Status: Proposed for implementation approval

## Intent

Replace the removed Next.js server with a Rust backend built on Loco. Loco owns the
application lifecycle, configuration, SeaORM connection, controllers, application
jobs, and mailers. The existing Leptos application remains the only web UI and is
served from the same process. Low-level HTTP behavior is implemented with Axum inside
Loco rather than by creating a second backend service.

This choice is intended to recover the complete Ryokai product behavior quickly while
keeping the final repository Rust-authored, avoiding repeated infrastructure work for
authentication, job queues, mail, configuration, and request plumbing.

## Goals

- Make `apps/web` a single deployable Loco, Axum, Leptos, and SeaORM application.
- Preserve the existing Leptos markup, styling, routes, motion, and hydration behavior.
- Restore every required API, webhook, and streaming capability removed with the
  temporary Next.js backend.
- Use Loco for application structure, generated conventions, configuration, queues,
  jobs, mailers, and ordinary authentication plumbing.
- Retain Ryokai's stronger security requirements: rotating refresh tokens with reuse
  detection, PostgreSQL row-level security, narrow database roles, webhook signature
  verification, and idempotent money movement.
- Keep the infrastructure workers independently deployable with their current narrow
  privileges.
- Run the Leptos UI and backend on one origin and in one server process.
- Keep unnecessary runtime and compile-time features disabled.

## Non-goals

- Redesigning the approved Leptos UI.
- Replacing the existing infrastructure workers with Loco jobs.
- Replacing PostgreSQL RLS with application-level tenant filters.
- Rewriting the migration history through Loco generators.
- Introducing a separate API microservice for work that can live inside Loco.
- Restoring compatibility with active Next.js sessions; there is no production Ryokai
  database or session population that must be preserved.

## Anti-goals

The backend migration is unsuccessful if it creates two competing web servers,
silently weakens tenant isolation, treats a valid JWT as sufficient authorization,
allows generated migrations to diverge from `db/migration`, pushes infrastructure
worker privileges into the web process, or changes the approved UI to fit backend
scaffolding.

## Approaches considered

### Loco application shell with Axum escape hatches — selected

Loco owns boot, configuration, SeaORM, application routes, jobs, mailers, and tests.
Leptos routes and specialized Axum handlers are merged into Loco's underlying Axum
router through application hooks. This obtains Loco's batteries without losing access
to native Axum behavior.

### Plain Axum with individually selected libraries — rejected

This gives maximum control and the smallest framework surface, but recreates the
configuration, CLI, authentication scaffolding, job administration, mailer wiring,
and project conventions that Loco already supplies. Ryokai has enough specialized
domain work without also maintaining framework plumbing.

### Separate Loco API and Leptos SSR services — rejected

This makes the boundary visually tidy but adds a second process, cross-service session
and CSRF concerns, duplicated health and deployment configuration, and avoidable
network hops. Ryokai has no independent public API scaling requirement that justifies
that cost.

## Application shape

`apps/web` remains the canonical web package. Its two compilation modes remain
separate:

- `hydrate` builds the browser WASM and includes only shared view models, Leptos
  components, and browser interop;
- `ssr` includes Loco, Axum, SeaORM, integrations, jobs, mailers, controllers, and the
  Leptos SSR host.

Server modules are guarded by the `ssr` feature so backend dependencies and secrets
cannot enter the WASM artifact. The current Leptos `App` component is renamed or
re-exported as needed to avoid ambiguity with Loco's application `Hooks` type; its
route tree and rendered output do not change.

The intended server-side module boundaries are:

```text
apps/web/src/
  app.rs                 Loco Hooks and application assembly
  controllers/           HTTP, webhook, health, and SSE endpoints
  models/                SeaORM entities and domain-facing model helpers
  services/              auth, workspace, project, deployment, billing, etc.
  repositories/          database access through scoped transactions
  db/                     RLS scope and transaction boundary
  auth/                   cookies, access/refresh tokens, authorization
  integrations/           GitHub, Paystack, mail/provider adapters, Redis
  jobs/                   Loco application-level background jobs
  mailers/                verification, reset, and invitation mail
  ui/                     existing Leptos UI
  leptos_host.rs          SSR/hydration router integration
```

Exact filenames may be adjusted while preserving these ownership boundaries.

## Loco and Axum boundary

Loco remains the only application framework and owns the server lifecycle. Specialized
behavior uses the Axum types Loco already exposes:

- the Leptos SSR router is merged through Loco's routing hooks;
- SSE endpoints use Axum's native streaming response types;
- webhook handlers retain raw-body and signature-header access;
- custom request extractors resolve sessions, workspace membership, and RLS scope;
- Tower middleware implements origin/CSRF checks, request context, sensitive logging
  filters, and any proxy-specific behavior not supplied by Loco;
- static assets and the pinned Three.js module are served from the same origin.

There is no separate raw-Axum binary. If a capability cannot be expressed through a
Loco controller, route, middleware, extractor, or hook, the design is revisited before
adding another service.

The first implementation step is a narrow integration spike proving that the current
Leptos SSR route tree and hydration bundle can be hosted by Loco's Axum router with
Loco `AppContext` available to server handlers. The spike becomes production code only
after it proves route fallback order, assets, hydration, cookies, and error handling.

## SeaORM and migrations

Loco's active release line uses SeaORM 2. The existing migration crate currently pins
SeaORM Migration 1.1.19. Before backend entities are introduced, the migration crate
is upgraded to the same SeaORM major version used by the selected pinned Loco release.
The existing 39-version history and its observable PostgreSQL schema remain unchanged.

`db/migration` stays authoritative. Loco boots with the existing `Migrator`; generated
Loco migrations must not create a second history. Schema parity, RLS, database roles,
constraints, and down/up behavior are verified before and after the dependency upgrade.

SeaORM entities model ordinary relations and CRUD. They do not become wire or UI view
models. Shared domain types continue to represent money, states, roles, and messages.

## Tenant isolation and database roles

Loco's optional tenant-query helpers are defense-in-depth only. They do not replace
PostgreSQL RLS.

All tenant repositories receive a scoped transaction, never a bare pooled connection.
The transaction sets these PostgreSQL settings locally before any tenant query:

```text
ryokai.workspace_id
ryokai.user_id
```

The scope is transaction-local so a pooled connection cannot leak identity between
requests. Tests must prove missing scope is denied, cross-workspace reads and writes
are denied, and a returned pooled connection carries no previous scope.

The Loco web connection uses the non-owner application role. Migration and role
administration use a separate owner connection only in explicit CLI operations.
Existing worker roles and grants remain separate. Signup and invitation flows use the
already-designed narrow rescoping path rather than granting the web role broad access.

## Authentication and sessions

Loco supplies user/password conventions, hashing support, JWT primitives, route
extractors, verification, reset, and mailer structure. Ryokai adapts those foundations
to its existing schema and does not blindly install a generated user schema.

Ryokai keeps the stronger session contract:

- short-lived signed access tokens;
- access tokens transported in secure, HTTP-only, same-site cookies for the browser;
- opaque refresh tokens stored only as hashes in PostgreSQL;
- refresh-token rotation on every successful refresh;
- token families so reuse of an old token revokes the entire family;
- explicit sign-out and sign-out-everywhere revocation;
- email verification checks on protected product actions;
- rate limits for login, signup, reset, verification, and refresh;
- origin and CSRF protection for cookie-authenticated state changes.

A valid Loco JWT establishes identity, not workspace authorization. Protected handlers
must additionally resolve membership, role, and workspace scope before calling a
service.

## Controllers and application services

The removed API surface is restored under its established paths. Controllers remain
thin: parse and validate input, authenticate, establish RLS scope, call a service, and
map the result to a stable response.

Services own transactions and business rules for:

1. authentication, verification, password reset, and invitations;
2. workspaces, members, roles, settings, and audit events;
3. projects and GitHub App installation/repository selection;
4. deployments, revisions, rollback, logs, metrics, and sleep controls;
5. secrets, hostnames, and managed datastores;
6. usage, wallets, budgets, top-ups, and payment webhooks;
7. landing-page live pricing and wake-latency data.

Leptos server functions may call the same services for UI-only interactions, but they
must not duplicate domain logic or replace webhook/public HTTP contracts. Existing UI
routes remain page routes; `/api/**`, health endpoints, server-function endpoints, and
static assets are registered before the Leptos page fallback.

## Leptos integration

The approved UI remains presentation-shaped. Static fixture values are replaced by
serializable view models produced by application services. SeaORM entities never enter
Leptos components directly.

Forms gain progressive server behavior first, then hydrated enhancements:

- auth forms work as ordinary POST flows and receive inline validation state;
- dashboard mutations use Leptos actions/server functions where appropriate;
- polling or SSE is used only for genuinely live state;
- unauthenticated page requests redirect safely to sign-in with an internal return
  destination;
- authenticated SSR loads the workspace shell without a client-side identity flash.

The globe and other browser interop retain their current mount/unmount behavior and do
not depend on Loco.

## Jobs, mailers, and queues

Loco's Redis queue is used for web-application work:

- verification, password-reset, and invitation email;
- non-critical webhook follow-up;
- notification delivery and retry where it belongs to the web application;
- periodic cleanup of expired application credentials and sessions.

Named queues separate `mailer` from ordinary application work. Production runs queue
consumers independently from HTTP replicas so web autoscaling does not multiply job
execution. Queue keys use an explicit Ryokai namespace.

The infrastructure deployment pipeline is not moved into Loco jobs. `forge`,
`releaser`, `conductor`, `relay`, `meter`, `treasury`, `warden`, and `steward` keep
their separate binaries, database roles, queues/streams, and operational boundaries.

## Feature and dependency policy

Pin one reviewed Loco release in `Cargo.lock`. Disable default features and enable only
the PostgreSQL, auth, CLI, queue, and middleware capabilities Ryokai uses. Do not enable
SQLite, Tera rendering, in-memory cache, or storage providers by default merely because
the starter includes them. Test-only Loco features stay in development dependencies.

This reduces duplicate database drivers, compile work, binary size, and idle memory.
Runtime memory and startup time are measured in release mode after the first complete
service slice rather than assumed from framework choice.

## Configuration and secrets

Loco environment configuration replaces the deleted Next server configuration layer.
Development, test, and production configs contain structure but no committed secrets.
Environment variables supply database URLs, token keys, Redis, SMTP, GitHub, Paystack,
encryption, and public-origin values.

Startup validation fails with a specific error when a required production setting is
missing. Secrets and token material are redacted from tracing. The browser WASM build
is inspected to ensure server configuration is absent.

## Testing strategy

The restored backend is accepted through layers:

- service unit tests for validation and state transitions;
- SeaORM repository tests against PostgreSQL containers;
- RLS and role-capability tests using the real non-owner roles;
- complete access/refresh rotation and reuse-detection tests;
- request tests for status, headers, cookies, redirects, and response bodies;
- signed GitHub and payment webhook replay/idempotency tests;
- wallet locking and exact integer-money tests;
- SSE reconnect, cursor, ordering, and terminal-event tests;
- Leptos SSR and hydration smoke tests;
- a small browser suite covering signup, login, workspace navigation, project creation,
  deploy, rollback, and top-up states.

The deleted TypeScript tests are treated as a behavior inventory recoverable from Git,
not as code to port line by line.

## CI and deployment

The obsolete Bun jobs are removed from CI. The replacement pipeline:

1. formats and lints the unified Rust workspace;
2. builds the Leptos SSR binary and browser WASM;
3. builds generated Tailwind output and pinned Three.js assets;
4. runs migration and PostgreSQL security tests;
5. runs web request and browser tests;
6. runs the existing worker tests;
7. runs the cluster suite when `workers/**`, `db/migration/**`, deployment manifests,
   or relevant web-server code changes.

Production receives a Rust multi-stage image with the Loco/Leptos binary and generated
assets, plus separate web and Loco-job-worker deployments. Health and readiness routes
come from the Loco application and verify the dependencies appropriate to each probe.
No Node or Bun runtime is installed.

## Implementation order

1. Pin Loco features and prove Loco can host the current Leptos SSR/hydration app.
2. Upgrade the SeaORM migration crate to Loco's SeaORM major and prove migration parity.
3. Add Loco configuration, health/readiness, structured errors, and test harness.
4. Add entities, repositories, database roles, and the scoped RLS transaction gate.
5. Implement auth, refresh rotation, verification, reset, invitations, and mail jobs;
   connect the existing auth UI.
6. Implement workspaces, teams, settings, and audit; connect the dashboard shell.
7. Implement projects, GitHub, deployments, revisions, rollback, and live logs.
8. Implement environment controls, secrets, hostnames, datastores, metrics, and sleep.
9. Implement usage, wallet, budget, top-up, and payment webhook flows.
10. Replace landing fixtures that should be live, repair CI, and add production images
    and manifests.
11. Run security, end-to-end, clean-build, and release performance verification; then
    correct README and roadmap claims to match the executable system.

Each slice must be usable through the existing Leptos UI before the next large slice
starts. Infrastructure worker refactors are not mixed into these slices unless a
shared contract genuinely requires them.

## Acceptance criteria

- One Loco-owned Rust server serves the Leptos application and all required HTTP paths.
- No separate raw-Axum service exists; specialized handlers run within Loco's router.
- Auth forms and dashboard actions operate against real services, not static fixtures.
- Refresh rotation and reuse detection are verified.
- Every tenant operation is protected by membership authorization and PostgreSQL RLS.
- GitHub and payment webhook signatures and idempotency are verified.
- Existing infrastructure workers retain their privilege boundaries.
- The 39-version SeaORM migration history produces the same schema after the SeaORM
  major-version alignment.
- CI contains no obsolete Bun/Next jobs and watches `db/migration/**`.
- A clean checkout builds the SSR binary, WASM, assets, migrations, workers, and
  production image without Node or Bun.
- The current Leptos UI remains visually unchanged except for real dynamic data and
  interaction states already designed for it.

## References

- Loco documentation: <https://loco.rs/docs/>
- Coming from Axum: <https://loco.rs/docs/explanation/coming-from-axum/>
- Hooks: <https://loco.rs/docs/reference/hooks/>
- Authentication: <https://loco.rs/docs/tutorials/saas-with-auth/>
- Queue backends: <https://loco.rs/docs/how-to/choose-queue-backend/>
- Multi-tenancy scope and limitations: <https://loco.rs/docs/how-to/multi-tenancy/>
- Feature flags: <https://loco.rs/docs/reference/feature-flags/>

