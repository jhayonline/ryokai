# Project Settings and Environment Variables Implementation Plan

> **For agentic workers:** Execute task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. Commit at the end of each task on `main`.

**Goal:** The **Settings** button on a project page opens real project settings. A person can:
- change the branch it deploys from and the folder it builds;
- add, replace, reveal and remove **environment variables**, which are encrypted at rest and reach the running site on its next deploy.

This is the last missing piece of the roadmap's Phase 4: "SecretBundle management: encrypted env vars, versioned, decrypted only by `conductor`."

**Architecture:** As before: services own transactions and audit, flows add rate limits, and server functions stay thin.
- **Variables:** each environment's variables are stored as one encrypted set per version in `secret_bundles`, which already exists. `releaser` already attaches the newest version to each new revision, and `conductor` already decrypts it into a Kubernetes Secret. Nothing changes in the workers.
- **The web app** encrypts and decrypts with the same key as `conductor` (`RYOKAI_SECRET_KEY`), in the same byte layout: `nonce(12) || ciphertext || tag(16)`, AES-256-GCM over a JSON object of strings.

**Tech Stack:** as before, plus `aes-gcm` 0.10 in the web app (already used by `conductor`).

**Behavior inventory:** `549e49b^:apps/next-server/src/server/secrets.ts`, its routes under `549e49b^:apps/next-server/src/app/api/workspaces/[slug]/environments/[environmentId]/secrets`, and `549e49b^:apps/web/src/components/secrets-editor.tsx`. Worker side: `workers/conductor/src/secrets.rs`, `workers/releaser/src/store.rs`.

## Global Constraints

- **Earlier plans still hold:**
  - the web app connects as `ryokai_app` only, with scope set per transaction;
  - audit entries are written in the transaction that makes the change;
  - **no secret value in any log, error, audit entry or page that didn't ask for it.**
- **Permissions** use the capabilities that already exist:
  - `secret.list` to see variable names;
  - `secret.read` to reveal one value;
  - `secret.write` to add, replace or remove one;
  - `environment.deploy` to change the branch or the folder.
- One new migration (m0042), forward-only, through the typed helpers.
- **Out of scope:** deleting a project, custom domains, preview environment settings, per-branch variables, and bulk import from a `.env` file (a natural follow-up).

## Decisions taken (flag in review if you disagree)

1. **Versions are never edited.** Each change writes a new version of the whole set, and the old versions stay exactly as they were. That's what lets a rollback restore a revision's configuration along with its code. m0042 enforces it: `ryokai_app` loses `UPDATE` and `DELETE` on `secret_bundles`.
2. **One variable per change, merged on the server.** The browser never holds the full set.
   - "Set `API_URL`" and "remove `OLD_KEY`" each run in one transaction: lock the environment row, read and decrypt the newest version, change one key, and write it back encrypted as the next version.
   - The row lock means two people editing different variables at the same moment can't lose each other's change. The old whole-set API could.
3. **Names are visible, values are not.**
   - The page lists names, when the set last changed, and who changed it.
   - **Reveal** fetches one value on request and writes a `secret.revealed` audit entry naming the variable, never its value.
   - Values are never sent to the page until revealed, and are never prefilled into a form.
4. **The rules for names, unchanged from before:**
   - letters, digits and underscores, not starting with a digit;
   - `PORT`, `RYOKAI_ENVIRONMENT` and `RYOKAI_REVISION` are reserved, because shadowing `PORT` makes a site that builds and never becomes ready;
   - at most 100 variables, and values of at most 32 KB each, since a Kubernetes Secret holds 1 MB at most.
5. **Changes apply on the next deploy, and the page says so.** After a save, the notice reads "Saved. It takes effect on the next deploy." with a **Deploy now** button beside it. Restarting without a rebuild comes later, with restarts in general.
6. **The audit log records names, never values:** `secret.updated` with the names before and after, and the version.
7. **The key:**
   - `RYOKAI_SECRET_KEY` must be base64 of exactly 32 bytes; the web app refuses to start in production without it.
   - Development has a fixed default, the same one `deploy/local/workers.sh` gives `conductor`, so local deploys decrypt.
   - A contract test opens the bundle sealed by the old API that `conductor`'s own test pins (`SEALED_BY_THE_API`), and seals one that `conductor`'s decryption accepts.
8. **Branch and folder changes:**
   - The branch is checked against GitHub before saving: a branch that doesn't exist is refused with that reason, rather than failing on the next build.
   - The folder must be a plain relative path: no `..` and no leading `/`.
   - Both apply to the next deploy and are audited as `environment.updated`, with the old and new values.

---

### Task 1: Append-only variable sets

**Files:**
- Create: `db/migration/src/m0042_secret_bundles_append_only.rs`
- Modify: `db/migration/src/lib.rs`, migration count tests, `db/SCHEMA.md`

- [x] **Step 1: Failing test:** as `ryokai_app`, an `UPDATE` or `DELETE` on `secret_bundles` is refused, while `INSERT` and `SELECT` within scope still work.
- [x] **Step 2: Migration:** `REVOKE UPDATE, DELETE ON secret_bundles FROM ryokai_app`.
- [x] **Step 3: Commit** `feat(db): make environment variable versions append-only`.

### Task 2: Sealing and the variables service

**Files:**
- Create: `apps/web/src/backend/services/secrets.rs`, `apps/web/tests/secrets.rs`
- Modify: `apps/web/Cargo.toml`, `apps/web/config/*.yaml`, `.env.example`

**Interfaces:**
- `seal(key, &BTreeMap<String,String>) -> Vec<u8>` and `open(key, &[u8]) -> Result<BTreeMap<..>>`, matching `conductor`'s layout.
- `list(db, ws, actor, env) -> Listing{version, names, updated_at, updated_by}` (`secret.list`).
- `reveal(db, ws, actor, env, name) -> Option<String>` (`secret.read`; audited).
- `set(db, ws, actor, env, name, value, request)` and `remove(db, ws, actor, env, name, request)`, each returning the new version (`secret.write`; locked; audited).

- [x] **Step 1: Failing tests:**
  - **Encryption:**
    - a round trip;
    - opening the old API's pinned bundle with key `[7; 32]`;
    - the wrong key or a tampered byte is refused, with a message that doesn't say which.
  - **Permissions:**
    - an observer can list names but can't reveal or set;
    - another workspace sees nothing.
  - **Versions and audit:**
    - set, then set again, then remove, gives versions 1, 2 and 3, each holding the expected set;
    - two concurrent sets of different names both survive;
    - reveal writes `secret.revealed`, and no audit payload contains a value.
  - **Rules:** reserved names, bad names, the count limit and the size limit are each refused with their reason.
- [x] **Step 2: Implement.**
- [x] **Step 3: Commit** `feat(web): store environment variables encrypted and versioned`.

### Task 3: Branch and folder

**Files:**
- Modify: `apps/web/src/backend/services/projects.rs` (or a new `environments.rs`), `apps/web/src/backend/flows/workspace.rs`
- Create: `apps/web/tests/project_settings.rs`

- [x] **Step 1: Failing tests** (against the fake GitHub):
  - changing the branch to one that exists is saved and audited;
  - a branch that doesn't exist is refused with "There is no branch called …";
  - a folder with `..` or a leading `/` is refused;
  - without `environment.deploy`, the change is refused.
- [x] **Step 2: Implement.** The GitHub check runs outside the transaction, as Deploy's head-commit lookup does.
- [x] **Step 3: Commit** `feat(web): change a project's branch and build folder`.

### Task 4: The settings page

**Files:**
- Create: `apps/web/src/ui/console/project_settings.rs`
- Modify: `apps/web/src/ui/console/{actions,project,mod}.rs`, routes

**Layout:** at `/{workspace}/projects/{project}/settings`, linked from the project page's **Settings** button.
- **Build and deploy:** the repository (read-only, linking to GitHub), then branch and folder in one form with **Save**.
- **Environment variables:**
  - **Table:** one row per variable, showing the name, a masked value, and **Reveal**, **Replace** and **Remove**. Revealing swaps the mask for the value and a copy button. Remove asks for confirmation.
  - **Add a variable:** a form below the table, with a name and a multi-line value.
  - **When nothing is set:** "No variables yet. They're encrypted, and your site reads them as ordinary environment variables."
  - **After any change:** a notice that it applies on the next deploy, with **Deploy now**.
- People without `secret.write` see the names and no editing controls. People without `secret.list` don't see the section at all.

- [x] **Step 1: Tests:**
  - the page renders the real branch and folder, and lists names but no values;
  - reveal returns the value only to `secret.read`;
  - the project page's Settings button links here;
  - an observer sees no forms.
- [x] **Step 2: Implement**, with server functions as in earlier pages (`load_project_settings`, `save_build_settings`, `set_variable`, `remove_variable`, `reveal_variable`).
  - Outcome: the page shows when the variables last changed but not who changed them; who is in the audit log. Replace and Remove open in place with `<details>`, so they work without the script. Reveal needs it.
- [x] **Step 3: Commit** `feat(web): add project settings with environment variables`.

### Task 5: Acceptance gate

- [x] **Step 1:** Full suite, clippy, browser build and release build.
  - Outcome: all green. One run had `project_page`'s sign-up fail under the load of the whole suite; it passed alone three times and in a full rerun of the web suite (250 tests), so it is recorded here in case it recurs.
- [ ] **Step 2:** Manual check in the browser:
  - add `HELLO=world`, reveal it, replace it and remove it;
  - change the branch to a non-existent one and see the refusal;
  - check the audit log shows names only.

  With the cluster (on Wi-Fi), a deploy should then show the variable in the running pod's environment.
- [x] **Step 3: Docs:** README status and ROADMAP Phase 4 progress; tick this plan.
- [ ] **Step 4: Commit** `docs: record project settings completion`.

## Done when

A person opens Settings on their project, adds an API key their site needs, and the next deploy runs with it. Nobody without permission can read it, nothing logs it, and rolling back brings back the variables that revision shipped with.
