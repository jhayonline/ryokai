# Workspaces, Team and Audit Implementation Plan

> **For agentic workers:** Execute task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Commit at the end of each task on `main`.

**Goal:** Close phase 1. A signed-in user can create and switch between workspaces, rename one, invite a member, change roles, remove a member or leave, read the workspace's audit log, and see a real (empty) project list. Every change is audited in the transaction that makes it, and every rule that spans rows (keep an owner, never grant more than you hold) is enforced on the server and proven by tests running as `ryokai_app`.

**Architecture:** Same layering as the identity plan. Services own transactions and go through `db::scope`. `backend::flows` adds a `workspace` module that applies rate limits, calls services and sends mail, and returns `Outcome<T>`. The JSON API (`/api/workspaces/**`) and Leptos server functions are both thin callers of those flows. Pages resolve `WorkspaceAccess` once and hide what the role cannot do; the server re-checks on every mutation regardless.

**Tech Stack:** unchanged from `2026-11-20-identity-sessions-rls.md`.

**Spec:** `docs/superpowers/specs/2026-11-19-loco-rust-backend-design.md`, implementation-order step 6.

**Behavior inventory:** `549e49b^:apps/next-server/src/server/workspaces.ts` and the routes under `549e49b^:apps/next-server/src/app/api/workspaces/[slug]/{route,members,members/[memberId],audit-log,projects}`. Port the rules and the reasoning in their comments.

## Global Constraints

- Everything from the identity plan still holds: `ryokai_app` only, transaction-local scope, repositories typed on `&ScopedTx`/`&IdentityTx`, no secrets in logs or audit payloads, `hydrate` gains no server dependencies.
- No new migrations expected. `members`, `workspaces`, `audit_log_entries`, `projects` and the `users` read path already exist. If one becomes necessary it is migration 40 and goes through `db/migration/src/postgres.rs`.
- Authorization happens on the server for every mutation, with `rbac::require` and the cross-row rules below. Hiding a control in the UI is a convenience, never the check.
- A workspace that does not exist and one the user cannot see return the same answer (404 on the API, redirect to `/dashboard` on pages), as `workspaces::access` already does.
- No UI redesign. Team, Settings and the overview keep their markup and replace fixtures with data. The audit log page and the workspace switcher are new, so they reuse existing classes (`console__bar`, table styles from Team, `plate`).
- Out of scope: projects, environments and deployments beyond a read-only list (phases 2–4), usage and billing data (phases 6–7), workspace deletion (needs the account-deletion design from phase 11), and email-change flows.

## Decisions taken (flag in review if you disagree)

1. **Removing a member does not revoke their sessions.** The previous plan's note suggested `membership_removed` revocation. Sessions are per user, not per workspace, so revoking them would sign the person out of every other workspace they belong to. It is also unnecessary: `workspaces::access` checks an accepted membership on every request, so a removed member loses access on their next request. `SessionRevocationReason::MembershipRemoved` stays unused until there is a session bound to one workspace (CLI tokens, perhaps).
2. **Existing accounts are added immediately; new addresses get a shell user.** This is the old behavior. An existing account's membership is accepted at once and they get a short "you were added to X" email with no token. A new address gets a credential-less user, a pending membership and a password-reset token sent as an invitation email that links to `/accept-invitation`. Completing that reset accepts the membership through the existing `memberships::accept_pending` hook.
3. **Nobody grants or touches authority above their own.** An invite or role change may not target a role above the actor's. A role change or removal may not target a member above the actor. You cannot change your own role. Leaving is always allowed, subject to the owner invariant.
4. **The last-owner invariant takes a lock.** `assert_another_owner_remains` runs `SELECT … FROM members WHERE workspace_id = $1 AND role = 'owner' FOR UPDATE` before it counts. Without the lock, two owners demoting each other at the same moment both pass the check and leave the workspace ownerless. The old TypeScript had this race.
5. **Slugs never change on rename**, as the existing Settings copy already promises.
6. **Creating another workspace** reuses the slug allocation and owner-membership insert that sign-up already does. That code is extracted from `accounts::sign_up` into `workspaces::create`, and sign-up calls it, so the two paths cannot drift.
7. **Invitation links last 7 days** (`INVITATION_TTL_SECONDS`), not the 1-hour password-reset lifetime the old code reused. They are stored as password-reset tokens either way, so completing one runs the same reset path and acceptance hook.
8. **The audit log page is paginated by keyset** (`created_at, id` descending, 50 per page, `?before=<id>`), not offset. The table is append-only and grows forever.

---

### Task 1: Extract workspace creation, add list, create and rename

**Files:**
- Modify: `apps/web/src/backend/services/{workspaces,accounts}.rs`
- Create: `apps/web/tests/workspaces.rs`

**Interfaces:**
- `workspaces::create(tx: &ScopedTx, owner: Uuid, name: &str) -> NewWorkspace`: allocates the slug, inserts the workspace, the owner membership (accepted), the wallet, and a `workspace.created` audit entry, all in the caller's transaction.
- `workspaces::create_for(db, user_id, name) -> Result<NewWorkspace, Vec<FieldError>>`: a transaction around `create`, with the name validation sign-up uses.
- `workspaces::rename(db, access: &WorkspaceAccess, actor: Uuid, name) -> Result<WorkspaceSummary, Refusal-like>`: requires `WorkspaceUpdate` and writes `workspace.updated` with `before`/`after` names. The slug is untouched.

- [x] **Step 1: Failing tests:**
  - sign-up still creates exactly one workspace, owner membership, wallet and audit entry (the existing `accounts.rs` tests must stay green, unchanged);
  - `create_for` gives a second workspace with a distinct slug, and `list_for` returns both, oldest first;
  - rename as a maintainer changes the name, keeps the slug, and writes one `workspace.updated` entry with both names;
  - rename as an engineer is `Forbidden(WorkspaceUpdate)` and changes nothing;
  - rename of workspace B while scoped to A affects nothing (RLS, not only the service check).
- [x] **Step 2: Implement.**
- [x] **Step 3: Commit** `refactor(web): share workspace creation between sign-up and the console`, then `feat(web): rename workspaces and create more of them`.

### Task 2: Members: list, role change, removal and the owner invariant

**Files:**
- Modify: `apps/web/src/backend/services/memberships.rs`
- Create: `apps/web/tests/memberships.rs`

**Interfaces:**
- `MemberView { id, user_id, name, email, role, accepted_at, created_at }`.
- `memberships::list(db, access) -> Vec<MemberView>`: requires `MemberView`. Ordered by role descending, then `created_at`. Pending members are included and marked.
- `memberships::change_role(db, access, actor, member_id, role)`.
- `memberships::remove(db, access, actor, member_id) -> Removed { user_id, was_self }`.
- `MembershipRefusal { Forbidden(Capability), CannotGrant(MemberRole), OutranksYou(MemberRole), OwnRole, LastOwner, NotFound, AlreadyMember }`.

- [x] **Step 1: Failing tests:**
  - an observer can list members but cannot change roles or remove anyone;
  - a maintainer cannot promote anyone to owner, and cannot demote or remove an owner;
  - nobody can change their own role;
  - the sole owner cannot leave or be demoted (`LastOwner`); with two owners, one may leave;
  - **race:** two owners of a two-owner workspace demote each other concurrently, and exactly one succeeds;
  - a pending (unaccepted) owner does not count as the remaining owner;
  - each successful change writes one audit entry (`member.role_changed` with before/after role, `member.removed` with the removed user and role), and a refused change writes none;
  - a member id from workspace B is `NotFound` from A.
- [x] **Step 2: Implement.** One transaction per change, with the owner lock from decision 4.
- [x] **Step 3: Commit** `feat(web): change member roles and remove members`.

### Task 3: Invitations

**Files:**
- Modify: `apps/web/src/backend/services/memberships.rs`, `apps/web/src/backend/mailers/auth.rs` (+ templates), `apps/web/src/backend/integrations/rate_limit.rs`
- Create: `apps/web/tests/invitations.rs`

**Interfaces:**
- `memberships::invite(db, access, actor, email, role) -> Invited { member_id, user_id, email, new_account: bool, setup_token: Option<String> }`. The shell user, membership, reset token and `member.invited` audit entry are written in one `run_rescoping` transaction. The audit `after` carries email, role and `new_account`, never the token.
- `AuthMailKind::Invitation` (link to `/accept-invitation?token=…`) and `AuthMailKind::AddedToWorkspace` (no token, links to `/<slug>`).
- `Policy::Invitation`, keyed by actor user id: 20 per hour.

- [x] **Step 1: Failing tests:**
  - inviting a new address creates a user with no credentials, a pending membership and one reset token, and enqueues one invitation mail whose link is `/accept-invitation`;
  - that user cannot sign in, and `access` for them returns `None` until they accept;
  - completing the reset with the token accepts the membership, and the workspace appears in `list_for`;
  - inviting an existing account accepts immediately and enqueues the "added" mail, with no token created;
  - inviting someone already in the workspace (pending or accepted) is `AlreadyMember`;
  - an engineer cannot invite; a maintainer cannot invite an owner;
  - email is normalized (`Ama@Example.COM ` matches `ama@example.com`);
  - the 21st invitation in an hour is rate limited.
- [x] **Step 2: Implement.** Mail is sent after commit, as in the auth flows.
- [x] **Step 3: Commit** `feat(web): invite people to a workspace`.

### Task 4: Audit log reads and the project list

**Files:**
- Modify: `apps/web/src/backend/services/audit.rs`
- Create: `apps/web/src/backend/services/projects.rs`, `apps/web/src/backend/models/projects.rs`
- Create: `apps/web/tests/audit_read.rs`

**Interfaces:**
- `audit::page(db, access, before: Option<Uuid>) -> AuditPage { entries: Vec<AuditRow>, next: Option<Uuid> }`: requires `AuditRead`. `AuditRow` carries the actor's name and email (null for the platform) and runs `before`/`after` through `redact` again on the way out.
- `projects::list(db, access) -> Vec<ProjectSummary { id, name, slug, created_at }>`: requires `ProjectView` and excludes soft-deleted rows. Environment and status columns come in phase 4.
- Add `projects` to the `entity_schema.rs` drift test.

- [x] **Step 1: Failing tests:** an engineer is refused the audit log and a maintainer gets it; pages are newest first and `next` walks to the end without repeats or gaps across equal `created_at` values; workspace B's entries never appear in A; the project list is empty for a new workspace and excludes deleted projects.
- [x] **Step 2: Implement.**
- [x] **Step 3: Commit** `feat(web): read the audit log and project list`.

### Task 5: Workspace flows and the JSON API

**Files:**
- Create: `apps/web/src/backend/flows/workspace.rs` (move `flows.rs` to `flows/{mod,auth}.rs` first, in its own commit)
- Create: `apps/web/src/backend/controllers/workspaces.rs`
- Create: `apps/web/tests/workspace_api.rs`

**Routes** (all need `CurrentUser`, plus an origin check on mutations):
- `GET /api/workspaces` lists; `POST /api/workspaces` creates.
- `GET /api/workspaces/:slug` returns the workspace, your role and your capabilities; `PATCH` renames it.
- `GET|POST /api/workspaces/:slug/members`; `PATCH|DELETE /api/workspaces/:slug/members/:member_id`.
- `GET /api/workspaces/:slug/audit-log?before=`.
- `GET /api/workspaces/:slug/projects`.

Errors: 404 for an unknown or invisible slug or member; 403 `{ code: "forbidden", capability }` or with a message for the rank rules; 409 for `last_owner` and `already_member`; 422 for invalid fields; 429 with `Retry-After`.

- [x] **Step 1: Failing tests,** one per route for the success path and for each error code above, plus: a cross-origin `PATCH` is refused; a removed member's next `GET` is 404.
- [x] **Step 2: Implement.**
- [x] **Step 3: Commit** `refactor(web): split flows by area`, then `feat(web): add the workspace and team API`.

### Task 6: Settings and Team pages on real data

**Files:**
- Create: `apps/web/src/ui/console/actions.rs` (server functions: `rename_workspace`, `invite_member`, `change_role`, `remove_member`, `sign_out_everywhere`, plus a `workspace_view` resource carrying the role and capability names)
- Modify: `apps/web/src/ui/console/workspace.rs`

- Settings: the name form posts `rename_workspace`, and the address and role come from the resource. "Sign out everywhere" calls the existing flow and redirects to `/sign-in`. A role without `WorkspaceUpdate` sees the name as text, not an input.
- Team: members come from `memberships::list`; pending members show "invited". The role `<select>` and Remove are rendered only where the server would allow them (capability, rank, not own row). Each row is a small form so it works without WASM. The invite form shows field problems and a notice inline, using `FormState`. "Leave" on your own row confirms through a second submit and redirects to `/dashboard`.

- [x] **Step 1: Tests** in `auth_pages.rs` style: an SSR `GET /:ws/team` as owner contains every member's email and the invite form; as an observer it contains no `<select>` and no invite form; a form `POST` of `invite_member` then `GET` shows the new pending row; leaving as the sole owner shows the last-owner message inline.
- [x] **Step 2: Implement.**
- [x] **Step 3: Manual smoke:** invite a second address, open the link from the dev log in a private window, set a password, and land in the workspace as that role.
  - Outcome: found that the first password never saved (reset only updated an existing credentials row; an invited account has none). Fixed in `7a84a25`, after which the invitee signed in as engineer with the expected controls hidden.
- [x] **Step 4: Commit** `feat(web): run settings and team from real data`.

### Task 7: Audit log page, workspace switcher and the real project list

**Files:**
- Create: `apps/web/src/ui/console/audit.rs`
- Modify: `apps/web/src/ui_app.rs` (route `/:workspace/audit`, `UI_ROUTES` grows to 19), `apps/web/src/ui/console/{shell,projects}.rs`, `apps/web/src/backend/page_guard.rs` if it lists routes
- Modify: `apps/web/src/ui/auth/pages.rs` (`NoWorkspacePage` "start a new one" posts `create_workspace`)

- Audit: a table of time, actor, action and subject, with `before → after` rendered as compact key/value text and a "Older" link driven by `next`. Its nav item appears only with `AuditRead`. A direct visit without it renders a short refusal naming the role it needs, not a redirect, so a demoted maintainer understands what happened.
- Switcher: the shell's workspace name becomes a `<details>` menu listing `list_for` with the current one marked, and a "New workspace" entry leading to a small form (`create_workspace`) that redirects to the new slug.
- Overview: the project list comes from `projects::list`. Empty, it shows a new empty state (one sentence saying what a project is, and the existing "New project" link), built from the page's existing classes. The fixture rows are deleted.

- [x] **Step 1: Tests:** SSR audit page as maintainer lists the sign-up's `workspace.created` entry; as engineer the nav has no Audit link and the page shows the refusal; the switcher lists two workspaces after `create_workspace`; a fresh workspace's overview shows the empty state and no fixture project names.
- [x] **Step 2: Implement.**
- [x] **Step 3: Commit** `feat(web): add the audit log page`, `feat(web): switch and create workspaces from the console`, `feat(web): show the workspace's real project list`.

### Task 8: Acceptance gate

- [x] **Step 1: Run the full suite** (same commands as the identity plan's Task 13, with `DOCKER_HOST` pointed at Colima).
- [x] **Step 2: Check the boundaries:** no `DatabaseConnection` queried directly outside `db/`; every new mutation path has a refused-case test that asserts no audit entry was written; the hydrate `cargo tree` is still free of server crates.
- [x] **Step 3: Update the docs.** ROADMAP phase 1 gets marked done, with a one-paragraph note of anything the build taught. README "Current status": workspaces and team are real; the remaining dashboard fixtures (deployments, usage, billing) belong to phases 4–7. Tick this plan's boxes.
- [x] **Step 4: Commit** `docs: record phase 1 completion`.

## Done when

The phase 1 line in the roadmap holds: a user signs up, creates a second workspace, invites a member who accepts through the emailed link, and sees an empty project list, with every one of those actions in the audit log page. The tests running as `ryokai_app` additionally prove:

- no role can grant or remove authority above its own;
- a workspace cannot lose its last owner, even under concurrent demotion;
- a removed member's next request is refused;
- an unaccepted invitation grants nothing.
