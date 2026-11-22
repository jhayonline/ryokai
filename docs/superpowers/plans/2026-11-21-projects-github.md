# Projects and GitHub Implementation Plan

> **For agentic workers:** Execute task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Commit at the end of each task on `main`.

**Goal:** A maintainer or engineer connects GitHub to a workspace, picks a repository, and gets a project with a production environment and a queued first deployment, which the existing `forge` worker picks up. Pushes and pull requests reach `forge` through verified webhooks. This is the first half of the backend design's step 7; deployments, revisions, rollback and live logs are the next plan.

**Architecture:** Same layering as the earlier plans. A new `integrations::github` module owns everything that talks to GitHub (app JWT, installation tokens, the REST calls, webhook signatures) behind a base URL that tests point at a fake. Services own the transactions. The webhook writes `git_events` and nothing else, exactly as before: matching an event to environments is a read across every workspace, which `ryokai_app` must never be able to do, so `forge` does it (`workers/forge/src/store.rs::process_git_events`).

**Tech Stack:** as before, plus `reqwest` (rustls, no native TLS) for GitHub calls and `jsonwebtoken` for the RS256 app JWT.

**Spec:** `docs/superpowers/specs/2026-11-19-loco-rust-backend-design.md`, implementation-order step 7.

**Behavior inventory:** `549e49b^:apps/next-server/src/server/github/{app,api,connect,webhook}.ts`, `549e49b^:apps/next-server/src/app/api/webhooks/github/route.ts` and `549e49b^:apps/next-server/src/app/api/workspaces/[slug]/{github,github/installations,github/repositories,projects}/route.ts`. Port the reasoning in their comments; the two places this plan deliberately departs from them are decisions 1 and 2.

## Global Constraints

- Everything from the earlier plans still holds: `ryokai_app` only, transaction-local scope, audit in the changing transaction, no secrets in logs, audit payloads or error bodies, `hydrate` gains no server dependencies.
- No network call to GitHub inside a database transaction. Read first, then open the transaction, as the old `connectRepository` did.
- No new migrations expected. `github_installations`, `git_sources`, `environments`, `deployments` and `git_events` (with `ryokai_app` holding INSERT only) already exist. If one is needed it is migration 40.
- GitHub credentials are optional configuration. Without them the app boots, the API answers `github_not_configured`, and the New project page says GitHub is not set up, rather than failing at boot.
- Tests never call github.com. `GITHUB_API_URL` points the client at an in-process fake GitHub (an Axum router in `tests/support`) that serves fixed installations, repositories, branches and commits, and records what it was asked.
- Out of scope: deployments beyond inserting the first one, the deployment state machine in the UI, logs, rollback (next plan); private-repository cloning in `forge`, which today builds from the public clone URL (`workers/forge/src/main.rs:173`) and is a worker change.

## Decisions taken (flag in review if you disagree)

1. **An installation is verified with GitHub, not trusted from the browser.** The old callback checked the signed `state` but then accepted the installation id and account name the browser posted. Anyone could post someone else's installation id into their own workspace and list or deploy that person's private repositories. The app now has "Request user authorization (OAuth) during installation" enabled. The setup callback exchanges the `code` for a user token, calls `GET /user/installations`, and records the installation only if it is in that list, taking the account login and type from GitHub's answer. The user token is used once and never stored. This needs the app's client id and secret.
2. **A repository is verified against the workspace's installations.** The old project route accepted `installationId`, `repositoryId` and `fullName` from the request and only checked their shape. Creating a project now looks the repository up through the installation (which must belong to the workspace and not be suspended or removed), and takes the full name and default branch from GitHub.
3. **The `state` is signed with a key derived from the token signing key** (HMAC-SHA256 over `github-install:<workspace id>`, with the derivation label in the key), and it expires after one hour (`<workspace id>.<issued at>.<mac>`). The old state never expired.
4. **Installation webhooks are still not acted on.** `installation.deleted` or `suspend` would have to find the workspace by installation id, a cross-workspace read the web role must not do. Instead, a 404 from GitHub when minting a token marks that installation removed, so a stale one stops appearing in the repository list. Forwarding these events to `forge` the way pushes are is a later worker change.
5. **The first deployment's trigger is `manual`** and its commit comes from GitHub's head of the chosen branch. If that lookup fails, the deployment is still created with an empty commit, as before, and `forge` resolves the branch when it clones.
6. **Region comes from configuration** (`RYOKAI_REGION`, default `accra-1`), recorded on the environment at creation and immutable.

---

### Task 1: GitHub configuration and client

**Files:**
- Modify: `apps/web/Cargo.toml` (`reqwest`, `jsonwebtoken` under `ssr`), `apps/web/config/*.yaml`, `.env.example`
- Create: `apps/web/src/backend/integrations/github/{mod,config,app,api}.rs`
- Create: `apps/web/tests/support/fake_github.rs`, `apps/web/tests/github_client.rs`

**Interfaces:**
- `GithubConfig { api_url, app_id, app_slug, private_key, webhook_secret, client_id, client_secret }` from `GITHUB_*` variables. `GithubConfig::from_env() -> Option<Self>`, stored in the shared store at boot.
- `app::app_jwt(&config, now) -> String`: RS256, `iat` backdated 60 s, 9-minute expiry.
- `app::InstallationTokens`: a per-process cache that renews 5 minutes early. `token(installation_id) -> Result<String, GithubError>`.
- `api::{repositories(installation), repository(installation, id), branches(installation, full_name), head_commit(installation, full_name, branch), user_installations(user_token), exchange_code(code)}`.
- `GithubError { InstallationMissing, Unavailable, NotFound, NotConfigured }`. Response bodies from GitHub are logged (truncated), never returned.

- [x] **Step 1: Failing tests** against the fake: the app JWT verifies with the public key, has `iss` = app id and expires within 10 minutes; a token is minted once and reused until 5 minutes before expiry; a 404 on minting is `InstallationMissing`; repositories page through `per_page=100`; a 500 from GitHub is `Unavailable` and its body is not in the error's text; with no configuration every call is `NotConfigured`.
- [x] **Step 2: Implement.**
- [x] **Step 3: Commit** `feat(web): add the GitHub App client`.

### Task 2: Entities for the build path

**Files:**
- Create: `apps/web/src/backend/models/{github_installations,git_sources,environments,deployments}.rs` and the enums they need (`environment_kind`, `environment_status`, `deployment_trigger`, `deployment_status`, `git_provider`, `builder`, `framework`, `sleep_blocker`)
- Modify: `apps/web/tests/entity_schema.rs`

- [x] **Step 1: Failing drift test** for the four tables.
- [x] **Step 2: Write the entities** from `db/SCHEMA.md` and migrations `m0004`, `m0011`, `m0016`, `m0027`, `m0029` and `m0039`.
  - Outcome: the drift test caught `environments.source_pull_request` (m0039), which `db/SCHEMA.md` did not list; the entity and the reference now include it. A second test now checks every entity enum's values against PostgreSQL's, in order.
- [x] **Step 3: Commit** `feat(web): add project, environment and deployment entities`.

### Task 3: Connecting GitHub to a workspace

**Files:**
- Create: `apps/web/src/backend/services/github.rs`
- Modify: `apps/web/src/backend/services/audit.rs` (`GithubConnected`, `ProjectConnected`)
- Create: `apps/web/tests/github_install.rs`

**Interfaces:**
- `github::install_url(&config, workspace_id, now) -> String` and `github::verify_state(&config, state, now) -> Option<Uuid>`.
- `github::connect(db, &client, workspace_id, actor, setup: Setup { installation_id, code, state })`, which requires `project.create` and:
  - checks the state is for this workspace and unexpired;
  - exchanges the code and confirms the installation is in `GET /user/installations`;
  - upserts `github_installations` with GitHub's account login and type, clearing `removed_at` and `suspended_at`;
  - writes `github.connected`.
- `github::installations(db, workspace_id, actor)` requires `project.view` and lists live installations.

- [x] **Step 1: Failing tests:**
  - a valid setup records the installation with GitHub's account name, even when the browser sent another;
  - an installation the user cannot see on GitHub is refused and writes nothing;
  - a state for another workspace, a tampered state and an expired state are each refused;
  - a repeated callback for the same installation is idempotent, with one row and one more audit entry;
  - an engineer can connect; an observer cannot;
  - another workspace never sees the installation.
- [x] **Step 2: Implement.** GitHub calls happen before the transaction opens.
- [x] **Step 3: Commit** `feat(web): connect a workspace to GitHub`.

### Task 4: Listing repositories and creating a project

**Files:**
- Modify: `apps/web/src/backend/services/{github,projects}.rs`
- Create: `apps/web/tests/connect_repository.rs`

**Interfaces:**
- `github::repositories(db, &client, workspace_id, actor) -> Result<Vec<RepositoryView>, Refused>` lists across the workspace's live, unsuspended installations. An `InstallationMissing` marks that installation removed and skips it; `Unavailable` is a refusal the page can show.
- `projects::connect(db, &client, workspace_id, actor, ConnectInput { installation_id, repository_id, branch, root_directory }) -> Result<ConnectedProject, Refused>`, which requires `project.create`:
  - looks up the repository through the installation and takes its name and default branch from GitHub, then reads the head commit;
  - in one transaction, inserts the project (slug from the repository name, with the same candidate fallback as workspaces), the git source, the production environment and the first queued deployment, and writes `project.connected`.
- `Refused` gains `Github(GithubProblem)` for "not configured", "GitHub unavailable" and "that repository is not in this workspace's installations".

- [x] **Step 1: Failing tests:**
  - a connect creates exactly one row in each of the four tables, with the deployment `queued`, trigger `manual` and the head commit;
  - a second connect of the same repository name gets a suffixed slug;
  - a repository id that is not in the installation is refused, and so is an installation of another workspace;
  - nothing is written when GitHub fails mid-way;
  - observers cannot connect;
  - the project appears in `projects::list`.
- [x] **Step 2: Implement.**
  - Outcome: project slugs use `slug::project_candidates`, which skips the workspace reserved-word list. A reserved word only matters for a slug that starts a URL path, so a repository called `docs` keeps its name.
- [x] **Step 3: Commit** `feat(web): create a project from a repository`.

### Task 5: The webhook

**Files:**
- Create: `apps/web/src/backend/controllers/github_webhook.rs`, `apps/web/src/backend/integrations/github/webhook.rs`
- Create: `apps/web/tests/github_webhook.rs`

**Behavior:** `POST /api/webhooks/github` takes the raw body and checks `X-Hub-Signature-256` with a constant-time compare (wrong length is `false`, never a panic). It requires `X-GitHub-Delivery`, parses the payload, and answers 204 to everything except the following, which are inserted into `git_events` in a savepoint that swallows only the unique violation:
- a push to a branch with a non-empty commit;
- a pull request that was `opened`, `reopened`, `synchronize`d or `closed`, with a branch and a number.

A redelivery is therefore a 204, not a 500 (the old bug that made GitHub redeliver forever). The fork check compares repository ids, not names.

- [x] **Step 1: Failing tests:**
  - a bad, missing or wrong-length signature is 403 and writes nothing;
  - a valid push writes one event with the branch stripped of `refs/heads/` and the first line of the message;
  - the same delivery twice writes one row and answers 204 both times;
  - a tag push, a branch deletion and a `labeled` pull request write nothing;
  - a fork pull request is recorded with `from_fork = true`;
  - a cross-site POST without an `Origin` match still reaches the handler, and the same-origin check still applies everywhere else;
  - unparseable JSON with a valid signature is 400.
- [x] **Step 2: Implement.**
  - Outcome: `auth/origin.rs` needed no exemption. The same-origin check only applies to requests that carry an `Origin` header or a session cookie, and GitHub sends neither, so the endpoint is reachable as it stands and every test exercises that. `db/SCHEMA.md` gained the `git_events` section it was missing.
- [x] **Step 3: Commit** `feat(web): record verified GitHub webhooks`.

### Task 6: API and pages

**Files:**
- Create: `apps/web/src/backend/controllers/github.rs` (`GET /api/workspaces/{slug}/github`, `GET …/github/repositories`, `POST /api/workspaces/{slug}/projects`)
- Create: `apps/web/src/ui/console/github.rs` (setup page), and modify `apps/web/src/ui/console/{projects,actions}.rs` and `apps/web/src/ui_app.rs`

**Pages:**
- **New project** (`/:workspace/new`): no installation means a "Connect GitHub" button linking to the install URL. Otherwise, a real repository list (name, private or public, default branch) and a form with branch and root directory that creates the project and goes to the overview, where it now appears. GitHub being unavailable or not configured each gets a sentence, not an error page. The cost lines stay as they are; pricing is a later step.
- **Setup callback** (`/dashboard/github/setup`, the GitHub App's Setup URL): signed in, it runs `github::connect` during SSR and redirects to `/<workspace>/new`. A refusal is shown in plain words.

- [x] **Step 1: Tests** in `console_pages.rs` style, with the fake GitHub:
  - the New project page shows "Connect GitHub" before an installation and the repositories after;
  - posting the form creates the project and the overview lists it;
  - the setup page with a forged state shows the refusal and records nothing;
  - the API routes return the same data and the same error codes as the earlier API.
- [x] **Step 2: Implement.**
  - Outcome: the setup page lives at `/dashboard/github/setup`, not `/github/setup`. The page guard reads a first path segment as a workspace slug, and `github` is not reserved. The repository filter is a plain GET form (`?q=`), so it works without the script.
- [x] **Step 3: Commit** `feat(web): connect GitHub and create projects from the console`.

### Task 7: Local GitHub App and acceptance gate

- [x] **Step 1: Document local setup** in the README:
  - registering a development GitHub App: Contents and Metadata read permissions; push and pull_request events; Callback URL `http://localhost:3001/dashboard/github/setup` with "Request user authorization during installation" on (GitHub then disables the separate Setup URL and returns to the Callback URL);
  - forwarding webhooks with `gh webhook forward` or smee.io;
  - the `GITHUB_*` variables in `.env.example`.
- [ ] **Step 2: Manual smoke:** connect the development app to a test account, pick a public repository, create the project, and see a `queued` deployment in the database. Then push to the branch and see a `git_events` row; with `forge` running, a second deployment is queued from it.
  - Outcome, 2026-11-22: connected a development app (`ryokai-dev-jhay`), listed its repository, and created `latest-react-portfolio`. The project, production environment (default branch `master` read from GitHub) and a `queued` manual deployment at the real head commit were written together, with `github.connected` and `project.connected` in the audit log. GitHub does carry the signed `state` through "Request user authorization during installation".
  - Found on the way and fixed in `faa4a0f`: the install link trusted `GITHUB_APP_SLUG`. A slug naming another account's app sent the installer to that app, which then held write access to a private repository. The slug now comes from GitHub's answer for the app id.
  - Still to do: the push half (webhook through smee into `git_events`), and a build by `forge`, which needs a public repository until it clones with installation tokens.
- [x] **Step 3: Full suite and boundary checks** as in the previous plan's Task 8.
- [x] **Step 4: Docs.** README status, ROADMAP progress note under phase 3, tick this plan.
- [x] **Step 5: Commit** `docs: record projects and GitHub completion`.

## Done when

A person connects GitHub from the New project page, picks a repository, and the project appears on the overview with a queued deployment that `forge` claims. A push to its branch reaches `git_events` through a verified webhook. The tests prove that an installation or repository cannot be attached to a workspace whose members cannot see it on GitHub, and that a webhook without a valid signature changes nothing.

## Next plan

Deployments: the deployment list and detail pages from real rows, the state machine as something worth watching, build logs from `deployment_log_lines`, revisions, promotion and rollback, and live log streaming through `relay`.
