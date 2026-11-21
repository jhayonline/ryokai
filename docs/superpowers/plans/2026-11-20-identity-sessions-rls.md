# Identity, Sessions and RLS Gate Implementation Plan

> **For agentic workers:** Execute task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Commit at the end of each task on `main`.

**Goal:** A person can sign up, verify their email, sign in, refresh, sign out, and reset a password through the existing Leptos auth pages, landing in a workspace they own. Every tenant read and write goes through a transaction-local PostgreSQL RLS scope, proven by tests that run as the real non-owner `ryokai_app` role.

**Architecture:** Server code lives under `apps/web/src/backend/` behind the `ssr` feature. Controllers are thin. Services own transactions. The only way to touch tenant tables is `db::scope`, which sets `ryokai.workspace_id` and `ryokai.user_id` with `set_config(..., true)` inside a SeaORM transaction. Identity and credential tables (`users`, `user_credentials`, `sessions`, `refresh_tokens`, `email_verification_tokens`, `password_reset_tokens`) have no RLS policy by design and go through a separate, explicitly named identity path.

**Tech Stack:** Loco 1.3.1 (`auth::jwt`, `hash`, mailer, Redis queue), SeaORM 2.0, Axum 0.8, axum-extra 0.10 cookies, redis 1.8, Leptos 0.8.22, PostgreSQL 18, Valkey 8.

**Spec:** `docs/superpowers/specs/2026-11-19-loco-rust-backend-design.md` (sections "Tenant isolation and database roles", "Authentication and sessions", implementation-order steps 4–5).

**Behavior inventory:** the deleted TypeScript server at `549e49b^:apps/next-server/src/server/` (`db.ts`, `auth/*.ts`, `audit.ts`, `rate-limit.ts`, `page-auth.ts`, `http/cookies.ts`). Port the behavior and the reasoning, not the code line by line.

## Global Constraints

- The web process connects only as `ryokai_app` (NOBYPASSRLS, owns nothing). Tests must not boot the app as `postgres`, because a superuser bypasses RLS and every isolation test would pass vacuously.
- No new migrations unless a task proves the existing schema cannot express the behavior. If one is needed, it is migration 40, it is forward-only, and it goes through the typed helpers in `db/migration/src/postgres.rs`.
- Tenant tables are only touched inside `db::scope`. Identity tables are only touched through `db::identity`. A repository function's signature makes this visible: it takes `&ScopedTx` or `&IdentityTx`, never `&DatabaseConnection`.
- Scope is always transaction-local (`is_local = true`). Session-level `SET` is forbidden.
- A valid access token establishes identity only. Workspace access additionally needs an accepted membership and a capability check.
- Secrets, token plaintext and password hashes never reach tracing, audit `before`/`after`, or error bodies.
- `hydrate` gains no server dependencies. The existing `dependency_policy.rs` WASM-graph assertion keeps passing.
- No UI redesign. Auth pages keep their markup. Only `action`/`method` attributes, error and notice slots already designed in `field.rs`, and redirects change.
- Out of scope (plan 2): workspace rename, team page, invitations UI and API, role changes, member removal, audit log viewer, settings. This plan only adds the invitation-acceptance hook that password reset needs.

## Decisions taken (flag in review if you disagree)

1. **Password hashing: Argon2id via `loco_rs::hash`**, not bcrypt-12 as in the old server. There are no users to migrate, Loco already compiles `argon2`, and the stored hash is self-describing. Run hashing and verification in `spawn_blocking`. Keep a fixed decoy Argon2id hash for unknown-email timing parity.
2. **Access tokens: `loco_rs::auth::jwt::JWT`**, HMAC with the algorithm pinned (HS512 default). It checks the header algorithm and the signature before it parses claims, which is the property the old hand-rolled HS256 code existed to guarantee. `pid` = user id. Extra claims are `sid` (session id) and `iat`. TTL is **900 s**: change `auth.jwt.expiration` in `development.yaml`/`production.yaml` from the current 604800. The test config already uses 60.
3. **Loco's `auth_session` feature is not used for sessions.** Ryokai's `sessions`/`refresh_tokens` tables are the session store. Drop the feature only if it turns out to be unused at the end, and update `dependency_policy.rs` in the same commit.
4. **Auth forms post to Leptos server functions** (`ActionForm`). Each server function calls the same services as the JSON `/api/auth/**` handlers, so the browser works without WASM and the JSON contract stays available for the CLI. No domain logic lives in server functions.

---

### Task 1: A test harness that runs as the real roles

**Files:**
- Modify: `apps/web/tests/support/mod.rs`
- Modify: `apps/web/Cargo.toml` (dev-deps: add the `testcontainers-modules` `redis` feature)
- Create: `apps/web/tests/support/db.rs`

**Interfaces:**
- Produces: `TestApp::boot()`. It starts PostgreSQL 18 and Valkey 8 containers, runs `ryokai_migration::Migrator::up` as the owner, runs `ALTER ROLE ryokai_app PASSWORD '<random>'`, and boots Loco with `database.uri` set to `ryokai_app` and `queue.uri` set to the Valkey container.
- Produces: `TestApp::owner()`, an owner `DatabaseConnection` for fixtures and assertions only; `TestApp::app_db()`, the app's own `ryokai_app` connection; and helpers `post_json`, `post_form`, `get_with_cookies`, plus cookie-jar capture on `TestResponse`.

- [x] **Step 1: Write the failing test** `tests/roles.rs`. It asserts `SELECT current_user` through the booted app's DB is `ryokai_app`, that `rolbypassrls` is false for it, and that `SELECT count(*) FROM workspaces` with no scope returns 0 after the owner has inserted a fixture workspace.
- [x] **Step 2: Implement the harness.** Keep `#[serial]` file-lock serialization for container-heavy tests, as in commit `600641d`.
- [x] **Step 3: Keep the existing `loco_health`/`loco_leptos` tests green.** Health must still pass now that the app connects as `ryokai_app`.
- [x] **Step 4: Commit** `test(web): boot the app as the non-owner role`.

### Task 2: SeaORM entities for identity and tenancy

**Files:**
- Create: `apps/web/src/backend/models/{mod,users,user_credentials,sessions,refresh_tokens,email_verification_tokens,password_reset_tokens,workspaces,members,wallets,audit_log_entries}.rs`
- Create: `apps/web/src/backend/models/enums.rs` (`MemberRole`, `WorkspaceStatus`, `SessionRevocationReason`, mapped to the PostgreSQL enums)
- Create: `apps/web/tests/entity_schema.rs`

**Interfaces:**
- Produces: hand-written `DeriveEntityModel` entities. Loco's generator feature stays disabled. `MemberRole` implements `Ord` in schema order (observer < engineer < maintainer < owner).

- [x] **Step 1: Write the failing drift test.** For each entity, compare its column names, nullability and the PostgreSQL types it maps to against `information_schema.columns` on a migrated database. A column added in a later migration and missed in an entity fails here instead of at runtime.
- [x] **Step 2: Write the entities** from `db/SCHEMA.md` and migrations `m0002`, `m0003`, `m0005` and `m0006`. Check the wallet columns in `m0021`.
- [x] **Step 3: Commit** `feat(web): add identity and tenancy entities`.

### Task 3: The RLS transaction gate

**Files:**
- Create: `apps/web/src/backend/db/{mod,scope,identity}.rs`
- Create: `apps/web/tests/rls_gate.rs`

**Interfaces:**
- Produces: `Scope { workspace_id: Option<Uuid>, user_id: Option<Uuid> }`.
- Produces: `db::scope::run(db, scope, |tx: &ScopedTx| async {...})`. It begins a transaction, calls `set_config('ryokai.workspace_id', $1, true)` and `set_config('ryokai.user_id', $2, true)` with bound parameters (empty string for `None`, which `current_*_id()` reads as NULL), then runs the closure.
- Produces: `db::scope::run_rescoping(db, |tx, rescope| ...)` for signup, verification, reset and audit fan-out. It starts with an empty scope.
- Produces: `db::identity::run(db, |tx: &IdentityTx| ...)`. This is a transaction with no scope set. Its doc comment states that reading a tenant table through it returns nothing, by design.
- `ScopedTx`/`IdentityTx` are newtypes over `DatabaseTransaction` that expose `ConnectionTrait`. Repositories are typed against them.

- [x] **Step 1: Write the failing tests** against two owner-created workspaces A and B:
  - no scope: zero rows from `workspaces`, `members`, `wallets`, `projects`, `audit_log_entries`, and an insert fails with a `row-level security` error;
  - scope A: sees A only; inserting a `members` row for B fails; updating B's workspace affects 0 rows;
  - user-only scope sees the workspaces where that user has a membership (`workspaces_own_membership`) and their own member rows (`members_own`), and nothing else;
  - **pool leak:** on a pool with `max_connections = 1`, run a scope-A transaction, then a plain query on the same pool, and assert `current_setting('ryokai.workspace_id', true)` is empty or NULL;
  - a panic or error inside the closure rolls back and leaves no scope behind;
  - rescoping: user scope, then workspace scope with a client-generated id, then `INSERT … RETURNING` on `workspaces` succeeds. This pins the m0008 contract.
- [x] **Step 2: Implement.**
- [x] **Step 3: Commit** `feat(web): gate tenant access behind transaction-local RLS scope`.

### Task 4: Tokens, passwords and the RBAC table

**Files:**
- Create: `apps/web/src/backend/auth/{mod,tokens,password,rbac}.rs`
- Modify: `apps/web/config/{development,production}.yaml` (`auth.jwt.expiration: 900`)

**Interfaces:**
- `tokens::AccessClaims { user_id, session_id, issued_at, expires_at }`, `mint_access(&JWT, user, session)`, `verify_access(&JWT, &str) -> Option<AccessClaims>` (rejects `iat` more than 60 s in the future).
- `tokens::OpaqueToken { token: String, hash: [u8; 32] }`. `new_opaque()` returns 32 bytes of OS randomness, base64url-encoded, hashed with SHA-256. `hash_opaque(&str)`.
- TTLs: `REFRESH = 30 d`, `EMAIL_VERIFICATION = 24 h`, `PASSWORD_RESET = 1 h`.
- `password::{hash, verify, burn_verification_time, complaint}`. The policy is length only: at least 12 characters and at most 200 UTF-8 bytes.
- `rbac::{Capability, can, capabilities_of, Forbidden}`, with the same threshold table as the old `rbac.ts`. Capabilities are an enum with one `minimum()` match, so adding one is a single line.

- [x] **Step 1: Unit tests.** Cover tampered payload, tampered signature, `alg` swapped to `none` and to HS256, expired, future `iat`, wrong secret, round trip, opaque-token uniqueness and hash stability, password complaint edges (11 vs 12 characters, multibyte at 200 bytes), and the full RBAC table, including observer holding no write capability and `secret.read` needing engineer.
- [x] **Step 2: Implement.**
- [x] **Step 3: Commit** `feat(web): add access tokens, password policy and RBAC`.

### Task 5: Sessions and refresh rotation with reuse detection

**Files:**
- Create: `apps/web/src/backend/services/{mod,sessions}.rs`
- Create: `apps/web/tests/sessions.rs`

**Interfaces:**
- `create(db, user_id, ctx) -> IssuedTokens`
- `rotate(db, presented) -> Rotated(IssuedTokens) | Rejected | ReuseDetected { session_id, user_id }`
- `revoke(db, session_id, reason)`
- `revoke_all(db, user_id, reason, except: Option<Uuid>) -> u64`
- `is_live(db, session_id) -> bool`
- All of these go through `db::identity`.

- [x] **Step 1: Failing tests:**
  - a rotation consumes the old token, sets `replaced_by_id`, and the new token works;
  - presenting a consumed token revokes the whole session with `refresh_token_reuse`, and the descendant token is then rejected;
  - expired and unknown tokens are `Rejected`, and so are tokens of a revoked session;
  - **race:** two concurrent `rotate` calls with the same token yield exactly one `Rotated`. The other is `ReuseDetected` because of `SELECT … FOR UPDATE OF rt`;
  - `revoke_all` with `except` leaves the current session live.
- [x] **Step 2: Implement.** One transaction per rotation, with a row lock on the token.
- [x] **Step 3: Commit** `feat(web): rotate refresh tokens and revoke on reuse`.

### Task 6: Audit writes

**Files:**
- Create: `apps/web/src/backend/services/audit.rs`

**Interfaces:**
- `AuditAction` is an enum whose `as_str()` returns dotted, past-tense names. It must satisfy the `audit_log_entries` CHECK constraint in m0005.
- `record(tx: &ScopedTx, entry)` writes inside the caller's transaction.
- `record_across_user_workspaces(tx, rescope, user_id, entry)`.
- `redact(serde_json::Value)` replaces the old key set (`password`, `password_hash`, `token`, `token_hash`, `secret`, `value`, `api_key`, `access_token`, `refresh_token`, plus their camelCase forms) recursively with `"[redacted]"`.

- [x] **Step 1: Tests:**
  - redaction is recursive through arrays and objects;
  - an entry written in a transaction that rolls back does not exist;
  - `ryokai_app` cannot UPDATE or DELETE audit rows (permission error);
  - an entry written under scope A cannot be read under scope B.
- [x] **Step 2: Implement and commit** `feat(web): write audit entries inside the changing transaction`.

### Task 7: Accounts: sign-up and credential check

**Files:**
- Create: `apps/web/src/backend/services/{accounts,slug}.rs`
- Create: `apps/web/tests/accounts.rs`

**Interfaces:**
- `sign_up(db, SignUpInput) -> Created { user_id, workspace_id, workspace_slug, verification_token } | EmailTaken`. One `run_rescoping` transaction:
  1. insert the user inside a savepoint (catch `23505`, since a partial unique index cannot be an `ON CONFLICT` target);
  2. insert credentials;
  3. rescope to the user and a new `Uuid::new_v4()` workspace id;
  4. insert the workspace, trying slug candidates with `ON CONFLICT (slug) DO NOTHING`;
  5. insert the owner member with `accepted_at = now()`;
  6. insert the wallet;
  7. insert the verification token;
  8. write the `workspace.created` audit entry.
- `verify_credentials(db, email, password) -> Option<SignedIn { user_id, name, email_verified }>`. It burns decoy verification time for unknown emails.
- `slug::{slugify, candidates}` port the old `slug.ts` behavior and tests (recover the tests from `549e49b^:apps/next-server/src/server/auth/slug.test.ts`).

- [x] **Step 1: Failing tests:**
  - sign-up creates exactly one row each in users, credentials, workspaces, members (owner, accepted), wallets, verification tokens and audit;
  - a failure injected after the workspace insert leaves **no** rows (atomicity);
  - a duplicate email returns `EmailTaken` and leaves nothing behind;
  - mixed-case and padded email is normalized;
  - a slug collision picks the next candidate;
  - wrong password and unknown email both return `None`.
- [x] **Step 2: Implement and commit** `feat(web): create an account and its workspace atomically`.

### Task 8: Email verification, password reset, pending memberships

**Files:**
- Create: `apps/web/src/backend/services/verification.rs`
- Create: `apps/web/src/backend/services/memberships.rs` (only `accept_pending(tx, rescope, user_id) -> u64`)

**Interfaces:**
- `issue_email_verification(db, user_id) -> Option<String>`. It consumes the outstanding token first.
- `verify_email(db, token) -> Verified | AlreadyVerified | Invalid`
- `request_password_reset(db, email) -> Option<{ token, user_id, name }>`. The caller must respond identically when this returns `None`.
- `reset_password(db, token, new_password, ctx) -> Reset { sessions_revoked, memberships_accepted } | Invalid`. It consumes all outstanding reset tokens, accepts pending memberships, audits across workspaces, then revokes **all** sessions with `password_changed`.

- [x] **Step 1: Tests:**
  - tokens are single-use;
  - expired tokens fail;
  - a verification token is rejected at the reset endpoint and vice versa (separate tables);
  - a reset revokes every live session;
  - a pending membership (`accepted_at IS NULL`, as an invitation will create in plan 2) is accepted by a reset;
  - audit entries appear in every workspace the user belongs to.
- [x] **Step 2: Implement and commit** `feat(web): verify email and reset passwords`.

### Task 9: Rate limits in Valkey

**Files:**
- Create: `apps/web/src/backend/integrations/rate_limit.rs`
- Modify: `apps/web/src/backend/app.rs`. Build a `redis::aio::ConnectionManager` from `config.queue` in `after_context` and store it in `ctx.shared_store`.

**Interfaces:**
- `consume(policy, identity) -> Decision { allowed, remaining, retry_after }` uses the atomic INCR+EXPIRE Lua script. Keys are `ryokai:ratelimit:{policy}:{identity}`.
- `reset(policy, identity)`.
- Policies, copied from the old server:

  | Policy | Limit | Window | If Valkey is down |
  | --- | --- | --- | --- |
  | sign-in | 8 | 15 min | deny |
  | sign-up | 5 | 1 h | deny |
  | password reset | 4 | 1 h | deny |
  | email verification | 5 | 1 h | deny |
  | refresh | 120 | 1 h | allow |
  | mutation | 300 | 1 min | allow |

- Identities: sign-in is keyed by normalized email, sign-up by client IP, reset by email.

- [x] **Step 1: Tests against the Valkey container:**
  - the limit is reached, then the request is refused with a positive `retry_after`;
  - the key always carries a TTL;
  - `reset` clears the count;
  - with an unreachable Valkey, `deny` policies refuse and `allow` policies pass.
- [x] **Step 2: Implement and commit** `feat(web): rate-limit auth endpoints in Valkey`.

### Task 10: Mail jobs

**Files:**
- Create: `apps/web/src/backend/mailers/auth/{verification,reset}/{subject.t,text.t,html.t}` and `mailers/auth.rs`
- Create: `apps/web/src/backend/jobs/send_auth_mail.rs`
- Modify: `app.rs` `connect_workers`

**Interfaces:**
- `SendAuthMail { kind: Verification | Reset, to, name, link }` is enqueued on the `mailer` queue. The link is built from `server.host` plus a fixed path (`/verify-email?token=`, `/reset-password?token=`).
- With `MAIL_TRANSPORT=log` or `mailer.stub: true`, the link is printed to the terminal, as the README already promises. Production needs SMTP settings. Startup validation fails with a named setting when they are missing.

- [x] **Step 1: Test.** With `ForegroundBlocking` workers and a stubbed mailer, sign-up delivers exactly one verification mail whose link contains the token, and the token never appears in tracing output (capture with a test subscriber).
- [x] **Step 2: Implement and commit** `feat(web): send verification and reset mail from the mailer queue`.

### Task 11: HTTP: cookies, origin check, auth API, request extractors

**Files:**
- Create: `apps/web/src/backend/auth/{cookies,extract,origin}.rs`
- Create: `apps/web/src/backend/controllers/auth.rs`
- Modify: `controllers/mod.rs` and `app.rs` (routes and middleware)
- Create: `apps/web/tests/auth_api.rs`

**Interfaces:**
- Cookies:
  - `ryokai_access`: HttpOnly, SameSite=Lax, `Path=/`, `Max-Age=900`;
  - `ryokai_refresh`: HttpOnly, SameSite=Strict, `Path=/api/auth`, `Max-Age=30d`;
  - both cookies are `Secure` unless the environment is development or test.
- `origin` middleware: reject a cookie-authenticated non-GET/HEAD request whose `Origin` (or `Referer` when `Origin` is absent) is not `server.host`. Return 403 with a JSON body.
- Extractor `CurrentUser { user_id, session_id, email, name, email_verified }`. It needs a valid access token, a live session and an undeleted user. Otherwise it returns 401 JSON.
- Extractor `VerifiedUser` is `CurrentUser` plus a verified email. It is used on product mutations from plan 2 onwards.
- Extractor `WorkspaceAccess { user, workspace_id, slug, name, role, capabilities }`. It resolves `:workspace` under user scope with `accepted_at IS NOT NULL`. A workspace that does not exist and one belonging to somebody else both return **404**.
- Routes, under the existing `/api/**` boundary:

  | Route | Behavior |
  | --- | --- |
  | `POST /api/auth/sign-up` | 201, sets cookies; 409 `email_taken`; 422 field errors; 429 |
  | `POST /api/auth/sign-in` | 200, sets cookies; 401 generic; 429; clears the rate-limit counter on success |
  | `POST /api/auth/refresh` | 200 rotates; 401 clears cookies; on reuse, 401 and both cookies cleared |
  | `POST /api/auth/sign-out` | revokes the session and clears cookies |
  | `POST /api/auth/sign-out-everywhere` | `revoke_all` |
  | `POST /api/auth/verify-email` | |
  | `POST /api/auth/resend-verification` | |
  | `POST /api/auth/forgot-password` | always 202 |
  | `POST /api/auth/reset-password` | |
  | `GET /api/me` | |

- [x] **Step 1: Request tests:**
  - status, body shape and `Set-Cookie` attributes for each route;
  - forgot-password returns an identical response for known and unknown emails;
  - a cross-origin POST with valid cookies gets 403;
  - after sign-out, the old access token is refused by `/api/me` because the session is no longer live;
  - a reused refresh token kills the descendant;
  - `/api/does-not-exist` is still a non-HTML 404.
- [x] **Step 2: Implement and commit** `feat(web): expose the auth API with rotating cookie sessions`.

### Task 12: Connect the Leptos auth pages and the authenticated shell

**Files:**
- Create: `apps/web/src/ui/auth/actions.rs` (server functions behind `#[server]`; bodies compiled for `ssr` only)
- Modify: `apps/web/src/ui/auth/pages.rs`, `field.rs` (wire `ActionForm`, error and notice states)
- Modify: `apps/web/src/backend/leptos_host.rs` (provide `AppContext` and request parts to server functions; SSR guard)
- Create: `apps/web/tests/auth_pages.rs`

**Behavior:**
- Sign-in, sign-up, forgot-password, reset-password and verify-email each submit through `ActionForm` to a server function that calls the Task 7–8 services and sets the same cookies as the JSON API.
- Field errors render inline in the existing field slots. Success redirects:
  - sign-up goes to `/{slug}` with an unverified-email notice;
  - sign-in goes to the internal `next` value, or `/dashboard`;
  - reset goes to `/sign-in`, which shows a notice.
- `next` is accepted only when it is a same-origin path: it starts with `/`, does not start with `//`, and contains no scheme.
- Guard: `/dashboard` and `/:workspace/**` redirect an unauthenticated request to `/sign-in?next=…` during SSR, so the identity never flashes. `/dashboard` redirects to the user's first accepted workspace, or to `/dashboard/no-workspace`.
- `/:workspace` for a non-member redirects to `/dashboard`, matching the old `requireWorkspace`.
- Dashboard pages keep their fixtures. Only the shell's user and workspace identity become real, and wiring the remaining data belongs to plan 2.

- [x] **Step 1: Tests:**
  - SSR `GET /dashboard` without cookies returns a 302 to `/sign-in?next=%2Fdashboard`;
  - form POST sign-up, then follow the redirect, gives a 200 workspace page containing the workspace name;
  - an open-redirect attempt (`next=//evil.example`) lands on `/dashboard`;
  - the hydrate build still contains no server crates;
  - existing hero and Leptos tests stay green.
- [ ] **Step 2: Manual smoke** with `cargo leptos watch -p ryokai-web-ui`:
  - sign up, open the verification link from the terminal log, sign out, sign in;
  - forgot the password, open the reset link, confirm the other browser session is now signed out.
- [x] **Step 3: Commit** `feat(web): connect auth pages to real sessions`.

### Task 13: Acceptance gate

- [x] **Step 1: Run the full suite.**

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo check -p ryokai-web-ui --no-default-features --features hydrate --target wasm32-unknown-unknown
cargo leptos build -p ryokai-web-ui
cargo test --manifest-path workers/Cargo.toml --all
git diff --check
```

- [x] **Step 2: Check the boundaries.**
  - `cargo tree` for the hydrate target shows no `loco-rs`, `sea-orm`, `sqlx`, `redis` or `argon2`.
  - Grepping `apps/web/src/backend` finds no `DatabaseConnection` parameter in any service or repository outside `db/`.
    - Outcome: services in `services/` do take `&DatabaseConnection`, because they own their transactions. Each uses it only to call `identity::begin` or `scope::begin`, and none queries the connection directly, so the rule the check protects holds.
  - Grepping finds no `SET ryokai.` without `set_config(..., true)`.
- [x] **Step 3: Update the docs.**
  - README "Current status": identity is real; workspaces and team come next.
  - ROADMAP phase 1: mark auth as done; workspace/team remains.
  - Tick this plan's boxes.
- [x] **Step 4: Commit** `docs: record identity and RLS gate completion`.

## Done when

A new visitor signs up through `/sign-up`, receives a verification link in the dev log, lands in their own workspace, can sign out and back in, and can reset their password, which signs out every other session. Meanwhile, the test suite running as `ryokai_app` proves:

- unscoped and cross-workspace access is denied;
- a pooled connection carries no stale scope;
- refresh-token reuse kills the session family;
- concurrent refreshes cannot both succeed;
- every account-creating action is atomic and audited.

## Next plan

Plan 2 covers workspaces, teams, settings, audit viewer and dashboard data:
- workspace list and switcher, rename;
- invitations (placeholder user plus pending member, accepted through the Task 8 hook), role change, member removal with `membership_removed` session revocation, and the "at least one owner" invariant;
- the audit log page;
- replacing the dashboard shell fixtures with service view models.
