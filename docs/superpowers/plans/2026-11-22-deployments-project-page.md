# Deployments and the Project Page Implementation Plan

> **For agentic workers:** Execute task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Commit at the end of each task on `main`.

**Goal:** The project page, the deployment list and the deployment detail show real data. A person can deploy, watch the build log live, see revisions, and roll back without a rebuild. The project page opens with a header in the spirit of Netlify's: a picture of the live site's first screen, the project's name and status, its address with a one-click copy, where it deploys from and when it was last published, and the actions people reach for most. The same picture appears in the project list, so projects are easy to tell apart. This is the second half of the backend design's step 7.

**Architecture:** As before: services own transactions, flows add rate limits, and the API and server functions are thin. Live logs stay in the existing `relay` worker; the web app only mints the short-lived signed tokens `relay` already verifies (`workers/relay/src/token.rs`). Site pictures are taken by a new worker, `lens`, that never runs a browser itself. It hands each capture to a warm, credential-less headless Chromium pod, which uploads one image to a pre-signed object-storage URL. The web app serves pictures through a workspace-checked route.

**Tech Stack:** as before, plus `rusty-s3` (pre-signing only, no SDK) in the web app and `lens`, and a pinned headless Chromium image for the warm capture service.

**Spec:** `docs/superpowers/specs/2026-11-19-loco-rust-backend-design.md`, implementation-order step 7.

**Behavior inventory:** `549e49b^:apps/next-server/src/server/{deployments,logs}.ts` and their routes under `549e49b^:apps/next-server/src/app/api/workspaces/[slug]/{deployments,environments/[environmentId]/{deployments,revisions,rollback,log-stream}}`. Workers: `relay` (token format and stream URLs), `releaser` (marks a deployment `live`), `conductor` (hostnames).

## Global Constraints

- Everything from the earlier plans still holds: `ryokai_app` only, transaction-local scope, audit in the changing transaction, no secrets in logs or audit payloads, `hydrate` gains no server dependencies.
- **No placeholder data on a real project.** Panels whose data is not wired yet (sleep, domains, databases, metrics, environment variables) are not shown on a real project rather than shown with invented numbers. They return as their steps land (step 8 of the spec). The fixtures stay only where a page has no real counterpart yet.
- Rollback and deploy need `environment.deploy`; viewing needs `environment.view`.
- The web app never talks to Kubernetes. It writes rows; workers act on them.
- Two new migrations, forward-only, through the typed helpers: m0040 adds the index the workspace-wide deployment list needs, and m0041 adds `site_previews`.
- Out of scope: environment controls, secrets editing, domains, databases, metrics and sleep (step 8); private-repository cloning in `forge`; preview environments in the UI.

## Decisions taken (flag in review if you disagree)

1. **A new deploy cancels one still in flight** for the same environment, as before: the newer commit is the one wanted, and finishing the older build spends money on something nobody will use.
2. **Rollback is a pointer move, not a build.** It inserts a `rollback` deployment in `releasing`, points `environments.active_revision_id` at the chosen revision, and lets `releaser` confirm it like any other release. A revision from another environment is `not_found`.
3. **Log tokens match `relay` byte for byte:** `v1.<base64url JSON {k,i,w,e}>.<HMAC-SHA256 over "v1.<payload>">`, signed with the token signing key, valid for 5 minutes, scoped to one build or one environment. A contract test checks the token `relay`'s own test calls `MINTED_BY_THE_API`.
4. **Pictures are taken in a sandbox, never in a process holding credentials,** and from a warm browser so they are fast. Loading a customer's site is running a customer's code in a browser.
   - One long-lived capture pod keeps headless Chromium running, so a capture does not pay for scheduling a pod and starting a browser.
   - The pod has no service-account token, no database access and all capabilities dropped. A NetworkPolicy lets in only `lens` and lets out only the public internet (no cluster addresses).
   - Every capture gets a fresh, isolated browser context that is closed afterwards. The pod is restarted after a fixed number of captures and whenever it misbehaves, so nothing a site leaves behind outlives it for long.
   - `lens` sends it the site URL and one pre-signed `PUT` URL, which expires in two minutes; the pod uploads the image itself.
   - A picture never delays a release: it is taken after the deployment is `live`, off the critical path.
5. **What gets pictured:** production environments only, after a deployment goes `live`, at the environment's public URL. The page is loaded at 1280×800, the capture waits for the network to go quiet (at most 8 s), and the image is stored as a ~50 KB WebP resized to 640×400. Each new live deployment takes a new picture; the newest successful one is shown. Previews, sleeping and failing sites, and anything answering non-2xx keep the fallback.
6. **The fallback is designed, not a hole:** the project's initial on a soft gradient derived from its name, the same size as a picture. While a capture is pending the card says so quietly, never with a spinner over the whole card.
7. **The copy button is progressive.** Without the script, the address is a plain link you can select. With it, a small copy icon beside the address writes to the clipboard and changes to "Copied" for two seconds, announced to screen readers.

---

### Task 1: Entities for revisions, artifacts and build logs

**Files:**
- Create: `apps/web/src/backend/models/{revisions,artifacts,deployment_log_lines}.rs`
- Modify: `apps/web/tests/entity_schema.rs`, `db/SCHEMA.md` where it has fallen behind

- [x] **Step 1: Failing drift test** for the three tables.
- [x] **Step 2: Write the entities**, checking every later migration that alters them.
  - Outcome: the three tables already matched `db/SCHEMA.md` and every later migration; nothing had drifted.
- [x] **Step 3: Commit** `feat(web): add revision, artifact and build log entities`.

### Task 2: Reading projects and deployments

**Files:**
- Modify: `apps/web/src/backend/services/projects.rs`
- Create: `apps/web/src/backend/services/deployments.rs`, `apps/web/tests/deployments_read.rs`

**Interfaces:**
- `projects::detail(db, workspace_id, actor, slug) -> ProjectDetail`, carrying:
  - the project, repository and branch;
  - the production environment's id, status, region and public URL;
  - the active revision's version and when it went live;
  - the latest preview's key, if one exists.
- `deployments::list(db, workspace_id, actor, filter: { project, before }) -> Page<DeploymentRow>`, newest first, keyset paged like the audit log.
- `deployments::detail(db, workspace_id, actor, id) -> DeploymentDetail`, including timing for each stage (queued, building, built, released).
- `deployments::log(db, workspace_id, actor, id, after_sequence) -> Vec<LogLine>`, the persisted build log already redacted by `forge`.
- `deployments::revisions(db, workspace_id, actor, environment_id) -> Vec<RevisionRow>`, newest first, with which one is serving.

- [x] **Step 1: Failing tests:**
  - an observer can read all of it, and another workspace's deployment or project is `NotFound`;
  - list paging walks without repeats or gaps;
  - the log returns lines in sequence order from a cursor;
  - the serving revision is marked;
  - a project with no live deployment has no public URL.
- [x] **Step 2: Implement.**
  - Outcome: every query is an index lookup or a bounded range, except the workspace-wide deployment list, which had no index on `(workspace_id, queued_at)` and would have sorted a workspace's whole history. Migration m0040 adds it.
- [x] **Step 3: Commit** `feat(web): read projects, deployments, revisions and build logs`.

### Task 3: Deploying and rolling back

**Files:**
- Modify: `apps/web/src/backend/services/{deployments,audit}.rs` (`DeploymentQueued`, `EnvironmentRolledBack`), `apps/web/src/backend/flows/workspace.rs`
- Create: `apps/web/tests/deploy_rollback.rs`

- [x] **Step 1: Failing tests:**
  - a deploy cancels in-flight deployments for the environment and queues one at the environment's branch, with one audit entry;
  - an observer cannot deploy;
  - a rollback inserts a `releasing` rollback deployment, moves `active_revision_id`, and cancels anything in flight;
  - rolling back to the revision already serving is refused;
  - a revision of another environment is `NotFound`;
  - the API answers `403 forbidden` and `409 already_serving` as expected.
- [x] **Step 2: Implement.**
  - Outcome: deploy and rollback lock the environment row (`FOR UPDATE`), so two at once serialize instead of each cancelling the other's work. A deployment already `releasing` is never cancelled.
- [x] **Step 3: Commit** `feat(web): deploy and roll back environments`.

### Task 4: Log stream tokens

**Files:**
- Create: `apps/web/src/backend/services/log_streams.rs`, `apps/web/tests/log_streams.rs`
- Modify: config for `RELAY_ORIGIN` (default `http://localhost:8081`), `.env.example`

- [x] **Step 1: Failing tests:**
  - with the same key and payload as `relay`'s test, the minted token is byte-identical to `MINTED_BY_THE_API`;
  - a build stream needs `environment.view` on the deployment's workspace;
  - the URL is `<relay>/v1/builds/<id>/log?token=…` or `<relay>/v1/environments/<id>/log?token=…`;
  - expiry is five minutes.
- [x] **Step 2: Implement.**
  - Outcome: two traps the contract test guards against. `relay` signs with the base64-decoded key bytes, not the key text. And the payload's fields must stay in the order `k, i, w, e`: a JSON map would sort them alphabetically and break every signature, so the payload is a struct.
- [x] **Step 3: Commit** `feat(web): mint log stream tokens for relay`.

### Task 5: Site previews (`lens`)

**Files:**
- Create: `db/migration/src/m0041_site_previews.rs`. The table `site_previews (id, workspace_id, environment_id, deployment_id, status, object_key, width, height, failure_reason, requested_at, captured_at)` gets a tenant policy. `ryokai_app` gets SELECT and an INSERT for "take a new picture"; a `ryokai_lens` role gets SELECT/UPDATE and SELECT on `deployments` and `environments`.
- Create: `workers/lens/` (claim loop with `FOR UPDATE SKIP LOCKED`, pre-signing, the call to the capture service, completion), `workers/lens/README.md`
- Create: `workers/capture/` (a small Rust service driving a warm headless Chromium over CDP; it takes a site URL and an upload URL, captures, encodes WebP, uploads), its pinned image, and manifests for `lens`, `capture`, their NetworkPolicies and the `ryokai_lens` role
- Modify: `deploy/platform/30-workers.yaml`

**Behavior:**
- `lens` notices production deployments that went `live` without a preview row and queues one.
- For each queued row it sends the capture pod the site URL and an upload URL (decision 4), and records `captured` or `failed` with a reason a person can read: "The site answered 503", "It took longer than 30 seconds to load".
- A "Take a new picture" request from the web app is an inserted row, which `lens` picks up the same way. It is rate limited to one a minute per environment.

- [x] **Step 1: Failing tests** (workers, no cluster needed):
  - the claim takes each row once across two concurrent workers;
  - the capture pod's spec has no service-account token and drops all capabilities, its NetworkPolicy admits only `lens`, and a capture request carries only the two URLs;
  - the pre-signed URL expires in two minutes and allows `PUT` of `image/webp` only;
  - a non-2xx or timed-out capture becomes `failed` with its reason.
- [x] **Step 2: Implement**, and a migration test that `ryokai_app` cannot update `site_previews`.
  - Outcome: the picture takes about 1 s for a simple page and 2.6 s for a real site fetched over the internet, at 10 to 25 KB. The first real-site picture caught a large photo half-drawn; `capture` now also waits (at most 2.5 s) for fonts and every on-screen image to finish decoding.
  - Outcome: the `lens` database tests live in `workers/lens/db-tests`, a crate outside the workers workspace. Depending on the migration crate by path from inside `lens` would have broken the workers' image, which is built from `workers/` alone.
  - Not yet done: building the two images and running them in the cluster, which belongs to the acceptance gate.
- [x] **Step 3: Commit** `feat(lens): take pictures of live sites in a sandbox`, with the migration in its own `feat(db): add site previews` commit first.

### Task 6: The project page

**Files:**
- Create: `apps/web/src/ui/console/{project_header,copy_button,preview}.rs`
- Modify: `apps/web/src/ui/console/{project,projects,actions}.rs`, and the web app's picture route `GET /{workspace}/projects/{project}/preview` (workspace-checked; it streams the object or 404s)

**The header**, left to right:
- **The picture** (or the designed fallback), as a link that opens the site in a new tab.
- **Name** and a **status dot**: live, building, failed or sleeping.
- **Address** with the **copy button**.
- "Deploys from **GitHub** · `owner/repo` · `branch`", and "Published **Nov 22**", relative when recent.
- Buttons: **Visit site**, **Deploy**, and **Settings** (workspace settings until project settings exist).
- **Take a new picture** under the picture's menu.

Below the header: **Revisions** (with Roll back), **Recent builds** (linking to their detail pages) and **Logs** (Start watching, through `relay`). Nothing else until step 8.

The **project list** rows gain a small version of the picture.

- [x] **Step 1: Tests:**
  - the real project page shows the repository, branch and status, and no fixture names ("Storefront", "northstar");
  - the copy button's markup carries the URL, and the plain link is still there without the script;
  - the preview route returns the image for a member and 404 for anyone else;
  - a project with no picture renders the fallback;
  - Deploy and Roll back appear only for `environment.deploy`.
- [x] **Step 2: Implement.** Checking it by eye at phone width and in both colour schemes is part of the acceptance gate's manual smoke.
  - Outcome: the picture route (`/{workspace}/projects/{project}/preview.webp`) is linked as `?v=<picture id>` and served as immutable for a year, so a picture loads from cache after the first visit and a new picture always has a new address. The project list gets each project's latest picture in its one query, through a lateral join on the `site_previews` index. The placeholder panels were deleted rather than hidden; they return as real panels with step 8.
- [x] **Step 3: Commit** `feat(web): show the real project page with a site preview`.

### Task 7: The deployment pages

**Files:**
- Modify: `apps/web/src/ui/console/deployments.rs`

**Behavior:**
- The list shows real deployments, filterable by project.
- The detail page shows the stages as a progress line (queued, detecting, building, publishing, releasing, live), the failure reason in plain words, and the build log: persisted lines first, then live through `relay` while the build runs.

- [x] **Step 1: Tests** in the same style as Task 6.
- [x] **Step 2: Implement.**
  - Outcome: the build log starts from the stored lines and, while the build runs, follows `relay`, skipping any line already shown by its sequence number. When the stream ends the page refreshes its status and stages without a reload. A failure is marked on the stage it happened in, worked out from the last stage that has a time.
- [x] **Step 3: Commit** `feat(web): show real deployments and build logs`.

### Task 8: Acceptance gate

- [x] **Step 1: Full suite**, the workers' tests, and the release build.
  - Outcome: 461 tests passed, with clippy and the browser build clean, and both release builds made.
- [ ] **Step 2: Manual smoke** (the browser half done: deploy queues with its commit, the confirmation stays, the deployment page shows its stages; the cluster half waits on a Wi-Fi session, with `deploy/local/workers.sh` ready for it) with a public repository and `forge`, `releaser`, `relay` and `lens` running:
  - deploy, and watch the build log live;
  - see the picture appear on the project page and in the list, then copy the address;
  - roll back, and see the revision marked serving.
- [x] **Step 3: Docs:** README status, ROADMAP progress under phase 4, `workers/lens/README.md`, tick this plan.
- [ ] **Step 4: Commit** `docs: record deployments and project page completion`.

## Done when

A person opens a project and sees a picture of their site, its address with a working copy button, and where and when it was published. Deploying shows a build they can watch live, the picture updates when it goes live, and rolling back changes what is serving without a rebuild. No real project shows invented numbers.
