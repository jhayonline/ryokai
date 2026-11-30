# Ryokai — Architecture

**Status:** design. No implementation yet.
**Date:** 2026-10-27

A Ghana-focused, cloud-native application hosting platform. Connect GitHub, pick a repository, deploy. Usage-based billing in cedis, paid from a prepaid mobile-money wallet, with idle applications sleeping automatically so they cost nothing to run while nobody is using them.

Companion document: [ROADMAP.md](./ROADMAP.md) — the phased build order.

---

## 1. Product shape

Three commitments drive every decision below.

**Deploying is one decision, not twenty.** The developer picks a repository. Ryokai works out the framework, the build, the start command, the port, the certificate and the domain. Configuration is available for the minority that needs it and absent for the majority that does not.

**Cost is never a surprise.** Pricing is shown in cedis before the first deploy, metered continuously, visible live in the dashboard, and bounded by a spending limit the customer sets. The wallet is prepaid, so the ceiling on a bad month is the balance — not a bill that arrives afterwards.

**It is operated locally.** Infrastructure runs on capacity Ryokai controls, reachable at Ghanaian latency, paid for in Ghanaian currency, supported in a Ghanaian timezone.

### Stack

| Layer | Technology |
| --- | --- |
| Marketing site and dashboard | Rust, Leptos |
| HTTP API | Rust (replacement pending) |
| Infrastructure workers | Rust |
| Runtime | Kubernetes (k3s) |
| Platform datastore | PostgreSQL |
| Work distribution | Redis Streams |
| Tenant databases | CloudNativePG (PostgreSQL), Valkey |
| Edge | ingress + TLS via cert-manager, KEDA's HTTP interceptor holding requests for sleeping workloads |
| Metrics / logs | VictoriaMetrics, Vector |
| Object storage | SeaweedFS (S3 API) |

---

## 2. Domain model

The vocabulary is deliberate; it is the vocabulary the API, the dashboard, the CLI and the database all use.

```
Workspace ─┬─ Member (role)
           ├─ Wallet ── LedgerEntry
           ├─ BudgetRule
           └─ Project ──┬─ Environment ──┬─ Deployment ── Artifact
                        │                 ├─ Revision ──┬─ SecretBundle
                        │                 │             └─ RuntimeProfile
                        │                 ├─ Replica (observed)
                        │                 ├─ Hostname
                        │                 ├─ Datastore
                        │                 ├─ UsageTick
                        │                 └─ SleepWindow
                        └─ GitSource
```

**Workspace** — the tenant. Owns the wallet, the team and the projects. Billing, quotas and spending limits all attach here. Every query in the system is scoped by workspace; nothing is global.

**Member** — a user's place in a workspace. Roles: `owner` (billing and deletion), `maintainer` (settings, secrets, domains), `engineer` (deploy, rollback, read secrets), `observer` (read-only, no secret values).

**Project** — a connected repository. Holds the GitSource (GitHub App installation, repository ID, default branch) and the settings shared across environments: detected framework, root directory for monorepos, build overrides.

**Environment** — a running copy of a project. `production` by default; `preview` environments can be created per pull request. The environment, not the project, is the unit that has a URL, secrets, a runtime profile, a database and a bill. This is the one structural choice worth stating plainly: putting the deployable unit one level below the repository is what makes preview environments, staging and promotion natural instead of bolted on later.

**Deployment** — one attempt to make an environment run new code. Triggered by a push, a manual action or an API call. It is a state machine with a log: `queued → detecting → building → publishing → releasing → live`, or `failed` / `cancelled` at any step. A Deployment is the thing a developer watches.

**Artifact** — the output of a successful build: an OCI image referenced by digest, never by tag. Digest pinning means a Revision is reproducible and a rollback is exact.

**Revision** — the immutable deployable unit: one Artifact, one SecretBundle, one RuntimeProfile, numbered per environment. Rolling back creates no new build. If the variables have not changed since, it promotes the earlier Revision itself. If they have, the customer chooses: by default, a new Revision with the same Artifact and RuntimeProfile and the current SecretBundle; or, if a change to the variables is what went wrong, the earlier Revision with its own. The default is the current ones because old variables can hold a password that has been replaced, or a leaked key that still works. Old variables come back only when a customer asks for them, so a failed deploy that goes back automatically follows the same rule (see step 5, Release). Separating Revision from Deployment is what makes "change an env var and restart" a one-second operation rather than a rebuild.

**SecretBundle** — a versioned, encrypted collection of environment variables. Encrypted with AES-256-GCM under a per-workspace data key, which is itself wrapped by the platform root key. Values are decrypted exactly once, by the worker that writes the Kubernetes Secret. They are never returned in bulk by the API, never written to a log, and never visible to an `observer`.

**RuntimeProfile** — the shape of the running application: process list (`web`, `worker`, `scheduler`), size per process, replica floor and ceiling, health check path, sleep eligibility and idle threshold.

**Replica** — a record of a pod that actually exists, keyed by pod UID. Observed state, written by the controller from the cluster, never desired state written by the API. This is the join point for metering, log attribution and the dashboard's instance list.

**Hostname** — a custom domain claim: hostname, verification token, verification state, certificate state.

**Datastore** — a provisioned managed database or cache belonging to an environment, with its connection string injected as a secret.

**UsageTick** — one minute of one billable resource, append-only.

**SleepWindow** — a recorded sleep: when it started, when it ended, what woke it, how long the wake took.

**LedgerEntry** — one movement of money in a wallet, append-only.

### Sizes

Process sizes are named, not numeric, so pricing can be stated as a table in cedis per hour:

| Size | Memory | CPU |
| --- | --- | --- |
| `nano` | 256 MB | 0.1 vCPU |
| `micro` | 512 MB | 0.25 vCPU |
| `small` | 1 GB | 0.5 vCPU |
| `medium` | 2 GB | 1 vCPU |
| `large` | 4 GB | 2 vCPU |

---

## 3. Service topology

```
  ┌───────────────────────────────────────────────────────────┐
  │ Rust / Leptos                                             │
  │   marketing · dashboard · REST API · GitHub App webhooks   │
  │   auth · authorization · validation · wallet top-up flow   │
  └──────────┬─────────────────────────────────┬──────────────┘
             │ writes desired state            │ reads state
             ▼                                 ▼
  ┌───────────────────────────────────────────────────────────┐
  │ PostgreSQL  (authoritative desired + observed state)      │
  │ Redis Streams  (work handoff, consumer groups)            │
  └──────────┬─────────────────────────────────▲──────────────┘
             │ claims work                     │ records outcome
             ▼                                 │
  ┌──────────────────────────────────────────────────────────┐
  │ Rust workers                                              │
  │                                                           │
  │  conductor  Revision → Kubernetes objects; reconcile       │
  │  forge      source → build Job → Artifact by digest        │
  │  warden     idle detection, sleep, wake, wake accounting   │
  │  meter      pods, builds, databases → UsageTick            │
  │  treasury   UsageTick → LedgerEntry, limits, notifications │
  │  relay      pod logs + metrics → storage, live tail        │
  └──────────────────────────┬───────────────────────────────┘
                             │ Kubernetes API
                             ▼
  ┌──────────────────────────────────────────────────────────┐
  │ k3s                                                       │
  │  namespace per environment · quota · default-deny network  │
  │  ingress + activator · build Jobs · registry · datastores  │
  └──────────────────────────────────────────────────────────┘
```

### Why the tiers split where they do

**The web tier never holds cluster credentials.** The Rust API writes desired state to PostgreSQL and publishes to a Redis stream. It cannot create a pod, read a Secret or touch a namespace. A dashboard vulnerability therefore cannot become a cluster compromise — the blast radius of the internet-facing tier is one database role.

**Rust owns anything with a loop or a clock.** Reconciliation, metering, sleep decisions and log shipping run for weeks, hold Kubernetes watch connections, and must not pause unpredictably. They are also the processes where a mistake is expensive: a metering bug bills the wrong customer, a reconcile bug stops a running application.

**PostgreSQL is authoritative; Kubernetes is a projection.** The controller's job is to make the cluster match the database, and to write back what it observes. This ordering means the controller is restartable with no state of its own, and rollback semantics are exact because they are a database operation.

**The release step is its own process, added in phase 4.** The architecture above
originally had the builder hand finished work straight to the controller, and building
it showed why that cannot be: the builder must not be able to create a revision, or a
compromised builder puts an arbitrary image into production, and the controller must
not either, or a controller bug can lose the rollback target an incident depends on.
So the step that turns "an image exists" into "this is what production should be" is a
third process with a third narrow grant — it can insert a revision and point an
environment at one, and nothing else. It holds no cluster credentials at all.

**One exception, decided up front:** live log tailing and live build output are long-lived streaming connections. `relay` exposes its own SSE endpoint on a separate subdomain and the browser connects to it directly, authenticated by a short-lived scoped token minted by the API. Keeping streaming separate also keeps thousands of open sockets away from the request API.

### Work handoff

Redis Streams with consumer groups, not a plain list: each worker type is a consumer group, delivery is at-least-once with explicit acknowledgement, and a message not acknowledged within its visibility window is reclaimed by another consumer. Every handler is written to be idempotent, because at-least-once delivery means every handler will eventually run twice.

Streams are intent only (`deployment.requested`, `revision.promoted`, `environment.wake`). They carry IDs, never state. The state is in PostgreSQL, and the worker reads it after claiming the message. A replayed message therefore cannot act on stale data.

---

## 4. The deploy path

What happens between "Deploy" and a live URL.

**1. Connect.** A GitHub App installation, not an OAuth token. The App grants per-repository access the customer controls, survives the connecting user leaving the workspace, and provides webhooks and short-lived installation tokens. OAuth-only access is a long-lived credential for every repo a user can see; it is the wrong tool here.

**2. Select.** Repositories come from the installation. The developer picks one, picks a branch, and optionally a root directory for monorepos.

**3. Detect.** `forge` shallow-clones and inspects. Detection is ordered and explicit, never guessed:

| Signal | Framework | Build | Start |
| --- | --- | --- | --- |
| `next.config.*` | Next.js | `next build` | `next start`, or static export if configured |
| `nuxt.config.*` | Nuxt | `nuxt build` | `nuxt start` |
| `artisan` + `composer.json` | Laravel | `composer install`, `npm run build` if present | php-fpm + nginx |
| `manage.py` | Django | `pip install`, `collectstatic` | gunicorn |
| `config/application.rb` | Rails | `bundle install`, `assets:precompile` | puma |
| `go.mod` | Go | `go build` | the built binary |
| `package.json` with a `start` script | generic Node | `npm ci`, `npm run build` if present | `npm start` |
| `index.html`, no server signal | static site | optional build | served by the edge, no pod, no compute charge |
| `Dockerfile` | explicit | the Dockerfile | its `CMD` |

Detection results are shown before the first deploy and are editable. A `Dockerfile` always wins, because a developer who wrote one has already made the decision.

Static sites deserve the explicit row: they need no pod at all, so they cost nothing to run and never cold-start. For a market where many first projects are static, this matters more than it looks.

**4. Build.** A Kubernetes Job in an isolated build namespace, using Cloud Native Buildpacks for detected frameworks and BuildKit for Dockerfiles. The Job gets no cluster API access, a CPU and memory ceiling, a hard timeout, and a layer cache keyed on the lockfile hash. Output is pushed to the internal registry and pinned by digest.

A builder holds a Postgres session lock on the deployment it is building, and Postgres releases it if the builder stops. A build runs in its own Job, so restarting or updating `forge` does not interrupt it: the next builder follows the same Job and publishes its image, provided the Job is building the commit the deployment records. If nothing had run yet, the deployment is queued again. If the build had started and its Job is gone, the deployment fails. Each deployment can be taken over three times, because a build may be what stops the builder. The next builder reads the Job's output from the beginning, through the redactor, and skips the lines already stored; starting partway could store the rest of a private key. This needs `forge` to connect to Postgres directly, not through a transaction-level pooler. A new deploy or a rollback cancels a build in progress, and a cancellation is final: the builder stops the Job, and can change a deployment's status only while it is still `detecting`, `building` or `publishing`. A new deploy leaves one already `releasing` to finish, then replaces it. A rollback also cancels one that is `releasing` but has no revision yet.

**A release is checked before the environment is switched to it.** The controller starts a copy of the release's web process beside what is running, with the release's own image, size and probes, its own variables except where noted below, and data of its own. Its process label is its own, so it gets no traffic and nothing else adopts or scales it. Only when that copy is ready, and what is live has been tried on the data it changed (below), does the release step point the environment at the revision. If it is not ready in time, the copy goes and the environment is untouched. It can sleep as usual, costs nothing more, and after a suspension starts the same version again. This is how bad variables are kept away from what is running, whether or not it is awake. A rollback is checked in the same way. Two things are switched to at once: a first release, because there is nothing to protect, and a retry of the revision the environment is already set to.

- A check passes only on a ready pod recorded against its own deployment, never one left from another check or still serving.
- Starting does not show that a password works, and only the customer's code knows what it depends on. So an environment can have a **release check page**: a path on the site that uses its database and other services, and answers 200 if they work or 503 if any does not. The copy must answer it successfully as well as start. Kubernetes counts a redirect as success, so the page must not need signing in. Pods that serve are never asked for it, because a brief outage would take them all out of service. Without a page, a wrong password the app does not use as it starts can still go live.
- Each revision keeps the page it was released with, and is checked with that one. Older code may not have a newer page, and could then never be rolled back to.
- If a deploy fails its check and the customer has replaced the running version's variables, that version's code is checked once with the new ones. Otherwise the replaced ones could stay in use only because the new code was broken.
- A suspension ends the check. The release has to be started again after a top-up.
- The copy is not charged for now, and neither is the copy that tries what is live. Both are still recorded, because the release step reads how they did, and `meter` leaves out any replica with a `checking_deployment_id`. What is live is charged as usual. A rollback has no build, so repeating failed ones uses capacity for free: add a limit before launch.
- Workers are not checked. They have no probe to pass, and a second one would take jobs.

**A check never uses the real managed data.** Starting the copy runs the customer's code, which often changes the database. If the release then failed, those changes would stay, and what is live might not work with them.

- `steward` copies each managed Postgres database for the check, with a login of its own, and gives each cache a new user and an empty key prefix. Everything is deleted when the check ends, however it ends. `release_check_data` records each check before anything is made for it and until all of it is gone, and has no foreign keys, so a copy is never forgotten.
- The copy's pod never refers to `ryokai-datastores`. It reads a Secret made for its deployment, and cannot start without it. `conductor` does not start it until `steward` records the data as ready, and the release step does not switch before then even if a pod is ready. The check's time is counted from then.
- **If the data cannot be made, the release fails and what is live stays. This applies to rollbacks too.** It never falls back to the real data. That includes databases over the size limit (`RYOKAI_CHECK_COPY_MEGABYTES`, 512 by default, for all of a release's databases together), a copy that fails or takes over 15 minutes, and data not ready within 45 minutes. Until the limit is raised, an environment over it can only retry the revision it is already set to. Copies share a disk with every customer's database, so only `RYOKAI_CHECK_COPIES_AT_ONCE` releases (2 by default) have them at a time, and the rest wait. Both limits together must fit in the shared cluster's free space. The size is only checked before copying: a release's start-up code can then make its copy larger.
- **Copying never uses the superuser.** A database holds functions its customer wrote, and restoring it can run them. `pg_restore --role` does not contain them, because a function can reset the role. So a temporary login reads the real database. It is a member of that customer's role, so it can connect to no other customer's database, and it bypasses row-level security so that no rows are missed. Another login owns only the copy and restores into it. Reading holds ordinary read locks while it runs, and gives up after a minute if it cannot get one.
- A customer may have put a real connection string in a variable of their own. One that contains the name of a managed database or role is replaced with the check's own if it is a URL, and is otherwise left out. This cannot recognise one built by their code, or a name that has been encoded.
- The check proves the copy's login works, not the real one.

**Everything else a check uses is real**, and Ryokai cannot isolate it: databases hosted elsewhere, email, payments and other services. Customers can set values that only checks use (`release_check_variables`, sealed like any others), and code can see `RYOKAI_RELEASE_CHECK=1`. Without those, a check can still change them. Whatever they replace is not tested.

**What is live must work on the data a release changed.** A release that passes makes its changes to the real data once it is switched to. A rollback brings back code and variables, not data, and the old version goes on serving while the new one starts. So once the release's copy is ready, a copy of what is live, with its own variables and release check page, takes its place on the same data. If that is not ready in time, the release is stopped before the real data has been touched, and is marked `breaks_previous`.

- Someone who can deploy can choose **Release anyway**. It makes a new deployment that records who chose it, uses the newest variables, skips only this test, and must still pass its own check on a new copy. It is offered only while the same code is live, with no newer deploy and nothing being checked.
- It is skipped if what is live never went live successfully; if there is neither a managed Postgres database nor any values for checks; and for code the environment has been switched to before, so that a broken version cannot stop a rollback away from it. Being a rollback is not enough, because any build can be chosen for one, including one this stopped.
- A customer's own test database keeps its changes between checks. One left changed by a failed release can fail this test, so it should be reset between checks.
- **It does not make changes reversible.** It tests only what the old version's start-up and release check page use. It cannot see data that was deleted or altered but that they do not look at, changes made after the check, such as by a worker or a background job, or changes to real data since it was copied. The old version's own start-up code also runs, and could hide a problem by changing the data back. Restoring a backup would undo the changes, but also everything customers saved since, so Ryokai never does it automatically.

**The console says no more about an app than is known.** An environment's status describes the revision it points at, so an older one can still be serving while that says `deploying` or `failed`, and it stays as it was if `conductor` stops. So `health.rs` works out what is live from the pods that serve the app: the web process's if it has one, never a check's, and only those seen in the last two minutes. Anything older is *not confirmed*. Having no pods counts as asleep only for an app that may sleep, and nothing then shows that it will wake. *Running* means Kubernetes finds a pod ready. It does not mean that every page or domain works.

Each failed deployment records what it failed at (`failure_kind`), because that cannot be worked out from its times and decides what the customer is told to do. It stays the one to fix until something newer that a person released goes live, unless the revision it was for turns out to be running after all. Being replaced is nothing to fix. A return to earlier code that the release step starts itself is marked `automatic`, and going live does not clear the failure: the customer's change is still not live.

What follows applies after the switch, if a version that passed its check then does not start.

The release step must never undo a rollback. Before releasing a deployment it locks the environment, then checks that the deployment is still waiting; the web tier takes its locks in the same order. A deploy that does not start goes back to the latest revision that went live or that the customer chose in a rollback, and only if the environment still points at the failed one. If the customer has replaced its variables since, that code with the current ones is checked, as a new Revision with a `rollback` deployment of its own, and the environment stays where it is until that passes. If it does not pass, nothing falls back to replaced variables. Variables the customer asked for in a rollback are kept until they save others. A rollback that does not start is marked failed but stays where the customer put it; Kubernetes keeps the old pods serving until the new ones are ready. The revision rolled back from can therefore go on serving, so the failure message says which one is, and the console reports `serving` from ready pods rather than from where the environment points. The customer can try the rollback again, which also replaces the pods: the revision is unchanged, so nothing else would.

Keeping the old pods up takes two more things while a release is undecided, or has failed and left the environment on a version that has not served:

- **Each SecretBundle has a Kubernetes Secret of its own.** A container reads its variables each time it starts. When every revision shared one Secret, a working pod that restarted read the new revision's, and if those were the fault it broke too. Pods released from the shared Secret keep it until their next release, so nothing restarts for the change. The controller removes a set once every rollout in the namespace has finished and no pod or Deployment reads it.
- **The environment does not sleep.** Going to zero would lose the old pods for good, because on waking the cluster starts only the newest version. It is kept at one while a release is undecided, which also starts one that was asleep. It stays there while the chosen version has not served and an earlier version's working pods are still up, or were within the last ten minutes. The customer pays for those pods.

Both matter only between the switch and the new version serving. Before the switch, the check leaves what is running alone.

A rollback made in the console carries the revision the person was shown as the current one. If the environment has been set to another since, the web tier refuses it and changes nothing.

Only the treasury lifts a suspension. The controller, the warden, the release step and the web tier each leave a `suspended` status alone, and the controller records a status only if the environment still points at the revision it looked at. A rollback's time to start is counted from the rollback, not from when its revision was made.

Each environment builds one deployment at a time, and a push that arrives meanwhile is queued behind it; only a deployment still queued can stand in for a new push, because it has not read the branch yet.

Build logs are redacted line by line by `forge` as it reads them and written to Postgres with a sequence number; `relay` serves them from there, by cursor, so a developer who opens the page mid-build gets the backlog and then the live tail from the same endpoint. Redaction happens before the insert, so the stored line never contained the credential — a stronger claim than deleting it afterwards.

*As built, this differs from the original plan of streaming through `relay` directly. A build's output has to be durable anyway — someone will read it an hour later — so writing it once to the durable store and serving every reader from there means one copy and one redaction point, rather than a live path and an archive path that can disagree.*

**5. Release.** A Revision is created from the Artifact, the current SecretBundle and the RuntimeProfile. `conductor` materialises it: namespace, Secret, Deployment per process type, Service, Ingress, HorizontalPodAutoscaler, PodDisruptionBudget.

**6. Route.** Every environment gets `<environment>-<project>-<workspace>.ryokai.app` immediately, with a wildcard certificate so there is no per-deploy certificate wait. Custom hostnames are verified by DNS TXT record, then issued a certificate by cert-manager via ACME DNS-01. The dashboard shows the exact records to add, with instructions written for the registrars Ghanaian customers actually use.

**7. Health and cut over.** A readiness probe on the configured path decides when new pods take traffic. Old pods drain, then stop. A readiness failure rolls back automatically, keeps the previous Revision live, and surfaces the failing probe output — not a generic error.

---

## 5. Isolation

Multi-tenancy is the security boundary that matters most, and it is enforced in three independent layers so that a mistake in one does not expose a tenant.

**Data layer.** Every table carrying tenant data has a `workspace_id`. Row-level security is enabled with a policy keyed on a session variable set per request, so a query that forgets its `WHERE` clause returns nothing rather than everything. The application's database role has no `BYPASSRLS`. Tests assert the policy, because an RLS policy that is defined but not enforced is worse than none.

**Cluster layer.**

| Mechanism | Setting |
| --- | --- |
| Namespace | One per environment, named from the environment UUID so renames are not migrations |
| ResourceQuota | Memory, CPU, pod count, PVC count and total storage, from the RuntimeProfile |
| LimitRange | Defaults and maxima, so a container without explicit limits cannot be unbounded |
| NetworkPolicy | **Default-deny ingress and egress.** Allowed: ingress from the ingress controller; egress to DNS, to the public internet, and to that environment's own datastores. Denied: all cross-namespace traffic, the Kubernetes API, node IPs, and the cloud metadata endpoint |
| PodSecurity admission | `restricted` on every tenant namespace: non-root, no privilege escalation, no host namespaces, no host paths, seccomp `RuntimeDefault` |
| ServiceAccount | No role bindings, token automounting disabled. A tenant pod has no reason to reach the Kubernetes API |

**Two things that are easy to get wrong and silent when wrong:**

k3s ships flannel, which **does not enforce NetworkPolicy**. The objects apply successfully and do nothing. Install with `--flannel-backend=none --disable-network-policy` and run Cilium. Then verify enforcement with a real cross-namespace connection attempt, and keep that test in CI forever.

The cloud metadata endpoint (`169.254.169.254`) must be blocked in egress policy. Reachable, it hands any tenant pod the node's instance credentials.

**Kernel layer.** Buildpack-produced images are generated from known builders, so a shared kernel is a defensible boundary for v1. The moment Ryokai accepts arbitrary customer-supplied container images on shared nodes, that stops being true: add gVisor as the runtime class for untrusted workloads, or schedule them onto dedicated nodes. Decide this before the feature ships, not after.

---

## 6. Scale-to-zero

The most distinctive feature and the one most likely to be judged on a single number: how long the first request after idle takes.

### Mechanism

Three parts, and the hard one is the middle:

1. **Idle detection** — no request for the environment's idle threshold, default 10 minutes.
2. **Request holding** — something at the edge that accepts a request for a sleeping environment, holds the connection open, triggers a wake, waits for readiness, and forwards. Without this, scale-to-zero means the first visitor gets a 502, which is a bug, not a feature.
3. **Accounting** — compute billing stops at sleep and resumes at wake, and the ledger can prove it.

| Option | Verdict |
| --- | --- |
| **KEDA HTTP add-on** | Its interceptor already holds requests and scales a Deployment 0→1, and its scaler already tracks request-based idleness. Works on plain Deployments, so the Revision model is untouched. **Recommended for v1.** |
| **Knative Serving** | Native scale-to-zero with a mature activator, but it replaces Deployments with its own Revision concept — which duplicates and fights the Revision model that is this platform's core abstraction — and it is a large control plane for a small cluster. Rejected. |
| **Own activator in Rust** | Maximum control, and it is where this eventually wants to go: the activator is the natural owner of wake latency measurement and sleep accounting. But connection holding under concurrent load, thundering-herd suppression when many requests arrive at once, and timeout semantics are the genuinely difficult parts. Writing them while also standing up Kubernetes is how this phase slips. v2. |

The split for v1: KEDA owns the mechanism, `warden` owns the policy. `warden` decides eligibility, sets thresholds, records every `SleepWindow`, measures wake latency, and tells `meter` when compute billing stops and starts. Keeping policy in Rust means replacing KEDA later is a component swap, not an architecture change.

### Eligibility

"Eligible applications" needs a written rule, shown in the dashboard before deploy:

- **Eligible:** stateless `web` processes receiving traffic through the platform edge.
- **Not eligible:** `worker` and `scheduler` processes — no request exists to wake them; environments holding long-lived connections (WebSocket, SSE, queue consumers); environments with a replica floor above zero; anything on a reserved-capacity plan.
- **Never sleeps, never charged for compute:** static sites. No pod to sleep.

### Cold start, honestly

A wake is: scale the Deployment, schedule the pod, pull the image if it is not cached on the node, boot the runtime, pass readiness. Realistically **1–8 seconds**, dominated by image pull and runtime boot. A JVM or Rails application sits at the slow end; a Go binary at the fast end.

Mitigations worth building rather than promising around: keep the last Artifact's layers cached on the node after sleep so a wake is not a registry pull; pre-pull on deploy; set readiness probes that are accurate rather than optimistic. Then publish the measured p50 and p95 per framework and keep them current. An **always-warm** option — a replica floor of one, priced accordingly — is both an honest upsell and the correct answer for anyone who finds cold starts unacceptable.

Every wake writes its latency to the `SleepWindow`. When a customer says "it was slow once," there is a record.

**What the first measurements said.** The prediction above was 1–8 seconds "dominated by image pull and runtime boot", and the first real wake came in at 7.0 seconds — inside the range, and for the wrong reason. Broken down, the pod was scheduled immediately, the container was running inside a second, and the remaining six were the readiness probe: its first attempt arrived a fraction too early and its next was five seconds behind it. The image was on the node throughout.

A startup probe at a one-second cadence took it to 3.0 seconds. So the first of the mitigations above — layer caching and pre-pull — addresses something that was not the bottleneck on a single-node cluster, and the third, "readiness probes that are accurate rather than optimistic", turned out to mean *frequent* rather than accurate. Pre-pull is worth revisiting when there is a multi-node cluster where the image genuinely may not be local, and not before: the reason the probe cadence went unnoticed for a whole phase is that it was never measured, and building the pre-pull would have made the same mistake twice.

Two numbers are worth keeping apart. The measurement in `SleepWindow` runs from the pod's creation to its first readiness, which is what the platform controls. The visitor also waits for the interceptor's queue and for TLS, and saw 3.7 seconds against the recorded 3.0. Neither figure is wrong; the published one is the one the platform can be held to.

---

## 7. Billing

### Metering

One `UsageTick` per billable resource per minute, append-only, unique on `(subject_id, resource, minute_start)`. A meter that restarts and re-reads a minute cannot double-bill, which is the only idempotency property that matters here.

The subject is a **replica**, not an environment. Two replicas of different sizes running in the same minute are two ticks; keying uniqueness on the environment would collapse them into one and under-bill by however many replicas were running. Build minutes are subject to the deployment.

Accrual is an `INSERT ... SELECT` over `generate_series` with `ON CONFLICT DO NOTHING`, so the unique constraint decides what has already been counted and there is no cursor to lose. The database also checks the arithmetic: `amount = quantity × rate` is a constraint, because nobody reviews a number that looks plausible.

Each tick carries the resource shape and the rate applied **at the time of accrual**, not a foreign key to a rate table. Rates change; history must not. The shared Rust domain definitions in `workers/shared` keep the recorded amount and the figure shown to a customer aligned.

Amounts are **micropesewas** — a millionth of a pesewa. A nano process minute costs 0.069 pesewas, so an integer-pesewa rate at minute resolution would round every tick to zero and meter nothing. The wallet and the ledger stay in integer pesewas; the rounding happens once, when accrued usage is settled into a debit.

Billable resources:

What is charged, and what is not, is decided from observed state rather than intent:

- a minute is charged when a replica **overlapped any part of it**, since rounding the other way would make a pod that lived entirely inside one minute free;
- a running replica's window ends at `last_seen_at`, not now, so a controller that has stopped reconciling stops the accrual rather than billing minutes nobody confirmed;
- `pending` is not charged — scheduled, but no container, so no compute — while a crash-looping pod is, because it is holding the capacity it was given;
- build minutes come from the build Job's own window, not the deployment's, because the deployment's spans the release step waiting on a readiness probe. They stop at the Job's deadline even when its end was never recorded, and `forge` fills in a missing end from the Job itself.

| Resource | Charged | While asleep |
| --- | --- | --- |
| Process compute (per size, per minute) | while a replica is running | **not charged** |
| Persistent volume (per GB-month, prorated) | **not yet**: priced, not metered | not charged yet |
| Managed database (per size, per minute) | while provisioned | charged |
| Egress bandwidth (per GB) | **not yet**: priced, not metered | n/a |
| Build minutes | while a build Job runs | n/a |
| Reserved capacity / always-warm | always | charged |
| Static hosting | nothing yet, apart from its builds | no compute |

Minute resolution is the deliberate choice: it is finer than any sleep threshold a customer can observe, and it keeps row volume manageable. Per-second accrual would be defensible and is not worth the cost at this scale.

### Wallet

A prepaid balance plus an append-only ledger, in **pesewas as integers**. No floating point anywhere in the money path, ever.

LedgerEntry kinds: `topup` (with provider reference), `usage_debit` (referencing the accrual window it settles), `adjustment` (support credit, with actor and reason, mirrored to the audit log), `refund`, `reversal`.

The invariant: **balance equals the sum of the ledger.** A scheduled reconciliation recomputes it and alerts on drift rather than trusting the cached total. A wallet whose balance has silently diverged from its history cannot be explained to a customer, and is the one class of bug that destroys trust in a prepaid product permanently.

`treasury` rolls accrued ticks into debits on a short cycle. Each tick records when it was settled, so one written after later minutes were settled is still charged, once. The dashboard's live figure is **balance − accrued-not-yet-debited**, which is both honest and cheap to compute.

Usage accrues in micropesewas and the ledger is in whole pesewas, so every settlement leaves a remainder. It is **carried on the wallet, not rounded**: a nano minute costs 0.069 pesewas, and rounding each settlement would move money on every pass in the same direction every time. Carrying means settling every minute and settling ten hours at once reach the same total. The carry and the settlement cursor are only ever read under the wallet's row lock — a stale carry is a wrong bill.

Reconciliation **reports drift and does not correct it**. Rewriting a balance to match its ledger, or the reverse, destroys the evidence of which one was wrong. The alert on it is the one that should never fire.

Before the wallet exists, the usage page shows month-to-date, a projection and a burn rate. The projection is the **current burn applied to the minutes left in the month**, not a straight-line extrapolation of the month so far: an environment created yesterday would otherwise project as though it had run since the first. The burn rate is reported as *unknown* rather than zero when no ticks exist in the recent window, because an account with nothing running and an account whose meter has stopped produce the same figure and are completely different situations.

### Limits and the zero-balance path

Enforcement lives in `treasury`, not the API, because it must happen whether or not anyone is logged in.

| Condition | Action |
| --- | --- |
| Projected balance crosses the low threshold | Notify by email **and SMS**. SMS is not optional in this market. Throttled per workspace so a draining wallet does not message hourly |
| Burn rate implies depletion within 48 hours | Notify with a projected date and the top-up link |
| BudgetRule reached | Apply the customer's declared action: notify only, or stop compute. Default to notify-and-stop, chosen explicitly when the rule is created |
| Balance reaches zero | Scale compute to zero, mark the environment suspended. **Volumes, databases, images, secrets and configuration are retained** |
| Suspended for 14 days | Warn on a schedule with explicit dates |
| Suspended for 30 days | Final notice, then storage reclamation |

Never delete a customer's data on a first payment lapse. Mobile money balances run dry for ordinary reasons, and instant deletion converts a recoverable support interaction into a permanent loss of a customer.

**The interaction worth designing for now:** databases keep charging while compute sleeps, so a sleeping environment can drain a wallet to zero with no traffic at all. Storage will too, once it is charged. That path must be explicit in the pricing disclosure and in the notification copy, or it will be received as a hidden charge.

### Disclosure before deploy

A real screen, not a link to a pricing page. Before the first deploy of an environment: the hourly and projected monthly cost of the selected sizes, **which components continue charging while asleep**, the estimated cost of the build itself, and how many days the current balance funds at that burn rate.

### Mobile money

Top-ups via MTN MoMo, Telecel Cash and AT Money, plus card and bank transfer.

A card is **not** a diaspora option, and describing it as one was wrong. A Visa or Mastercard debit card from a Ghanaian bank settles through exactly the same path, and plenty of the people this platform is for keep their money in a bank rather than on a phone. The interface presents mobile money and bank methods as two equal groups rather than burying the second in a dropdown.

Which channels a deployment can actually offer is **declared by the provider at runtime**, not fixed in the schema. A Ghanaian Paystack account settles mobile money and cards; bank transfer is a channel Paystack runs in other markets. A method the aggregator has not switched on never appears and is refused by the API if asked for anyway — offering something that fails at the last step is worse than not offering it, because by then the customer has already decided to pay.

**Integrate through an aggregator** — Paystack or Hubtel — and present the three networks as channels, behind one internal `PaymentProvider` interface so a second aggregator is configuration rather than a rewrite. One integration, one webhook format, one reconciliation flow, one set of credentials, and no direct commercial relationship with three telcos to negotiate and maintain. Direct telco integration is a decision to make later, from revenue data, not from the start.

It also keeps Ryokai out of regulated territory: collecting through a licensed aggregator avoids becoming a payment service provider in the eyes of the Bank of Ghana. Confirm the current transaction levies and charges on MoMo at the time of building, and show them in the top-up flow — a customer who tops up ₵50 and sees ₵50 credited while their phone says something else will open a ticket.

Non-negotiables:

- **Verify webhook signatures before trusting any payload.** An unverified top-up webhook is a free-money endpoint for anyone who finds the URL. This is the most exploited gap in homegrown billing systems.
- **Idempotency on the provider reference**, with a unique index. Providers retry; a retried top-up must not credit twice.
- **Webhooks are the source of truth, not the browser redirect.** Users close tabs.
- **Decide the pending-top-up experience deliberately.** Mobile money confirmation can take tens of seconds, and the customer is often standing there because their environment is suspended. Either credit optimistically with a reversal path, or show a genuine pending state with progress. Pick one; do not let it emerge from timing.

*Chosen: a genuine pending state.* Optimistic credit on a prepaid product is a hole — anyone willing to abandon a charge can spend money that never arrived, and the reversal path is exactly the code least likely to be exercised before it matters. The attempt is recorded before the provider is called, because a delivery can arrive before that call returns, and a confirmation for a payment nobody had written down would be filed as a payment for nothing.

### As built

The web tier verifies the signature and appends the delivery to `payment_events`; the treasury matches it to a top-up and credits. This is the same handoff `git_events` uses, for the same reason: the endpoint is public, and the role behind it cannot move money or read another workspace's rows. A free-money endpoint needs both a missing signature check **and** a role that can credit, and this design removes the second one independently of the first.

Two guards stop a retried delivery crediting twice — the treasury checks the status, and a unique index on `top_up_id` makes a second credit impossible even under a race.

`ON CONFLICT DO NOTHING` is deliberately **not** used on either webhook table. The clause reads the arbiter index, so Postgres requires SELECT, and granting that would let a bug in a request handler enumerate every customer's deliveries on the two endpoints most exposed to the internet. The insert is attempted and the unique violation is treated as the success it is.

---

## 8. Managed services

**PostgreSQL** via the CloudNativePG operator. v1 provisions a database and a role on a shared, hardened cluster per node pool — the economics of one Postgres pod per environment do not work at small scale. Dedicated clusters are a paid upgrade and the same operator handles both, so the upgrade path is a migration, not a rebuild. Connection strings are injected as secrets; the customer never sees a host they could point at from elsewhere, and network policy only permits the owning environment to connect.

**Valkey** for cache and queues, same shape: shared by default, dedicated on request.

The shape turned out not to be quite the same, and the difference is worth stating. Valkey has no equivalent of a database, so the wall between two tenants is an ACL user confined to a key prefix — enforced by the server, but only meaningful if the application uses the prefix. It therefore arrives as a variable of its own next to the connection string, and that constraint belongs on the page rather than in a footnote. The alternative, a Valkey pod per environment, costs more memory than the cache is worth at this scale.

The default user is switched off outright. Left on it is an unauthenticated account with access to every key on an instance holding every customer's cache, and eviction is set to `allkeys-lru` rather than the default refusal, because a full cache that rejects writes is an application outage rather than a cache.

**Backups.** Continuous WAL archiving plus nightly base backups to S3-compatible object storage, with point-in-time recovery.

What recovery actually costs was not obvious until it was built. CloudNativePG recovers a *cluster*, not a database, so pulling one customer's database out of a shared cluster means standing up a second copy of that whole cluster at the chosen moment, taking the one database out, and loading it into a fresh datastore on the live one. Roughly ninety seconds on a development cluster with one small database; longer in proportion to the whole cluster, not to the customer's share of it. Restoring the shared cluster in place was never an option — it would roll every other customer back to a moment they did not choose.

**A restore never opens a customer's database as the superuser.** A database holds functions its customer wrote, and restoring it can run them. `pg_restore --role` does not contain them, because a function can reset the role to whoever logged in. When that was the superuser, a customer could make themselves one on the cluster every customer shares. So the Job has two steps. The first has the recovered cluster's superuser password, connects only to `postgres`, which customers cannot, and makes a temporary login to read with. It also makes the customer's role there an ordinary one, in case it was a superuser at the moment recovered to. The second step has no superuser password: it reads with that login and writes with another, which belongs only to the target customer's role. `steward` makes the second login, refuses to make one that belongs to a superuser, and removes it when the restore ends, however it ends; its password also expires after a day.

The restore lands in a new datastore beside the original, never over it, because a restore to a misjudged moment is only recoverable while the original is still there. The archive is what makes the precision real: restoring to 11:50:22 and to 11:50:25 gave different answers in testing, because the table in question was created in between.
 Retention is 7 days on entry tiers, 30 on paid. One-click restore into a new environment, which is the only restore path customers will actually use and also the only way the backup gets tested regularly. Quarterly restore drills on the platform's own database, scheduled and recorded. An untested backup is not a backup.

**Monitoring.** VictoriaMetrics for metrics — materially lighter than Prometheus at this cluster size — scraping cAdvisor and application endpoints. Customer-facing: request rate, p50/p95 latency, error rate, CPU and memory against the size ceiling, sleep and wake events. Internally: the same, plus queue depth, reconcile lag, wake latency distribution and ledger drift.

**Logs.** Vector as a DaemonSet, shipping to object storage for retention, keyed by environment then date so one environment's logs are a prefix listing rather than a scan. Thirty days, with retention by tier to follow. Secret redaction happens in the pipeline, before persistence.

Live tail does not go through Vector: `relay` reads pod logs from the Kubernetes API directly. Two reasons. The retention path is batched on a one-minute timer, which is the wrong latency for someone watching a deploy; and routing the live stream through the shipper would make a developer's ability to see their own logs depend on the archive being healthy, when the two have nothing to do with each other.

The consequence is that redaction exists twice — in Rust for the build log, in VRL for the archive — and a pattern that drifts leaves one path masking less than the other. The patterns are therefore defined once, as constants in `workers/shared/src/redact.rs`, copied verbatim into the Vector config, and a test fails if the two stop matching. Vector is itself Rust and uses the same regex crate, which is what makes the text portable.

---

## 9. Where it runs

The brief commits to locally operated infrastructure, which is a latency promise and a trust promise at once. It also constrains the options.

| Option | Latency from Accra | Trade-off |
| --- | --- | --- |
| Colocation in Accra | ~1–10 ms | Honest "local" story; peering at GIX keeps domestic traffic domestic. Capital up front, hands-on operations, single-site failure domain |
| Ghanaian / West African IaaS | ~5–30 ms | Local billing and support, less capital, less control; provider maturity varies and must be assessed on real failure behaviour, not a marketing page |
| `af-south-1` (Cape Town) or Azure South Africa North | ~80–140 ms | Mature platform, nothing to run; not local, often USD-billed, and the latency is noticeable on a chatty first-paint |
| Europe (cheap ARM capacity) | ~130–180 ms | Cheapest compute per cedi; undercuts the central promise |

**Recommendation:** start with a single Accra presence — colocation or a local provider — sized for the first cohort, with the control plane and tenant nodes separated from day one. Keep the architecture region-aware from the first migration (`region` on Environment, node labels, a registry per region) so a second site is capacity, not a rewrite. Peer at GIX early: the difference between locally served and Europe-routed traffic is the most visible thing a Ghanaian developer will notice, and it is the clearest demonstration of the platform's reason to exist.

**The rule that holds regardless of venue:** tenant pods never share a node with the control plane. The k3s server, PostgreSQL, Redis, the registry and the Rust workers sit on their own nodes; tenant workloads run on agent nodes. One customer's runaway process must not be able to starve the API server, or a single infinite loop takes down every other customer and the dashboard with it.

Budget the control plane honestly before fixing node sizes: a k3s server, PostgreSQL with WAL archiving, Valkey, an OCI registry, Cilium and six Rust workers is a real footprint. Three control planes — Kubernetes, PostgreSQL, registry — is where this architecture meets physics first.

### The web tier runs in the cluster

Not on a platform-as-a-service. It was briefly deployed to Vercel, which is what forced
the question.

Every dynamic page and all of the API routes read PostgreSQL, so running the dashboard
anywhere but beside its database means giving PostgreSQL a public interface. That is the
largest change to the isolation story since row-level security, bought for the
convenience of not operating one container. `requestContext` assumes the same thing from
the other side: `x-forwarded-for` is only trustworthy because the platform's own ingress
is what sets it.

The content-delivery argument does not survive contact with the audience. Vercel has no
Ghanaian point of presence, so a visitor in Accra is served from Europe or South Africa
— which is the routing this platform exists to avoid. The edge network optimises for the
readers who are not the customers.

**Accepted in exchange:** the dashboard shares a failure domain with the cluster it
administers. The thing that must survive an Accra outage is the status page, which phase
11 hosts elsewhere deliberately. A dashboard that stays up without its database is an
error page with better uptime figures.

The public page is still published on its own, as a link worth sending before there is
anywhere to sign up. `RYOKAI_PREVIEW=1` closes the account pages on such a deployment
instead of rendering a form with no database behind it. That is a brochure, and it is
not the web tier.

---

## 10. Security

- **Multi-tenancy in every query**, enforced by row-level security as well as by application code (section 5).
- **Secrets** encrypted with AES-256-GCM under per-workspace data keys wrapped by a root key held outside the database. Decrypted once, by `conductor`, when writing a Kubernetes Secret. Never returned in bulk, never logged, never visible to `observer`.
- **No shells.** Every external command runs through `std::process::Command` with separate arguments. A repository name, branch or environment variable must never be able to become shell syntax.
- **Archive and path safety.** Every extracted path validated to stay inside its target directory before writing.
- **Secret scanning** on build log streams before persistence, and a warning when customer source contains committed credential files.
- **Rate limits in Redis**, not process memory, on login, signup, password reset, deploy triggers and top-up initiation. In-memory limits reset on restart and are per-replica, which means no limit at all.
- **Audit log** for every privileged action — secret change, domain change, member change, billing change, deletion — with actor, timestamp and before/after. This is needed for support disputes and for every future compliance conversation with a payment partner.
- **Sessions:** short-lived access tokens, rotating refresh tokens with reuse detection, revocation on password change and on member removal.
- **Dependency hygiene:** `cargo audit` and `npm audit` on every commit; a supply-chain failure in the build tier reaches every customer's source.
- **Account deletion** that is documented, executable and complete, including backups. Ghana's Data Protection Act (2012) applies and the Data Protection Commission expects a named process, not an intention.

---

## 11. Repository layout

A monorepo. Shared types between the API and the workers are the point.

```
ryokai/
├── apps/
│   └── web/              Rust/Leptos — marketing, auth and dashboard UI
├── workers/              Rust cargo workspace
│   ├── conductor/        Kubernetes reconciliation
│   ├── forge/            build orchestration
│   ├── warden/           sleep and wake policy
│   ├── meter/            usage accrual
│   ├── treasury/         wallet, limits, notifications
│   ├── relay/            logs, metrics, live tail
│   └── shared/           domain types, database access, queue client
├── db/
│   ├── migration/        SeaORM, forward-only; includes the migration CLI
│   └── SCHEMA.md         generated database contract reference
├── deploy/
│   ├── cluster/          k3s, Cilium, cert-manager, CloudNativePG, KEDA
│   └── platform/         Helm charts for Ryokai's own services
└── docs/                 ARCHITECTURE.md, ROADMAP.md, runbooks
```

Leptos components live inside `apps/web` until a second Rust UI needs them. A shared
UI crate with one consumer is indirection without a reason; it earns its place when
another application starts reusing the dashboard's pieces. Shared backend domain
types live in `workers/shared`; the remaining backend replacement will be Rust.

---

## 12. Risks

| Risk | Mitigation |
| --- | --- |
| Cold-start latency disappoints and defines the platform's reputation | Measure from day one, publish real per-framework numbers, cache layers on nodes, sell always-warm. Section 6 |
| NetworkPolicy silently unenforced under flannel | Cilium at install time; enforcement verified by a CI test that attempts a real cross-namespace connection. Section 5 |
| Control plane and tenant workloads competing for the same small capacity | Separate node pools from day one; do the arithmetic before fixing sizes. Section 9 |
| A metering or ledger bug bills the wrong amount | Append-only ticks with a unique minute key, rate captured at accrual, scheduled balance-versus-ledger reconciliation with alerting. Section 7 |
| MoMo settlement delay while an environment sits suspended | Decide the pending-top-up experience before building the wallet. Section 7 |
| A wallet drains to zero from databases alone while asleep | Explicit in pricing disclosure and notification copy; defined retention schedule with no silent deletion. Sections 6, 7 |
| Framework detection gets a popular stack wrong | Detection is shown and editable before deploy; `Dockerfile` always wins; log every misdetection as a product bug. Section 4 |
| Laravel's build is the fiddliest of the detected frameworks (php-fpm, nginx, queue workers, scheduler) | Treat Laravel as a first-class target with its own integration test, given it is both the inspiration and a common local stack. Section 4 |
| Learning Kubernetes, Rust and scale-to-zero concurrently | Phase order in ROADMAP.md isolates one unknown per phase |
| Single Accra site is a single failure domain | Region-aware from the first migration; document the honest SLA rather than implying redundancy that does not exist. Section 9 |
