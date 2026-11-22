# Ryokai — Build Order

Companion to [ARCHITECTURE.md](./ARCHITECTURE.md). Phases are ordered so that **no phase introduces more than one genuinely unfamiliar thing**, and so that the system is demonstrable end-to-end as early as possible rather than correct in pieces for months.

Durations assume a small team and are deliberately not optimistic. The two phases that always take longer than planned are 3 (builds) and 8 (scale-to-zero); everything else is comparatively ordinary integration work.

---

## Phase 0 — Lock the decisions that are expensive to change

**Duration:** 1 week, mostly not coding.

Four decisions are load-bearing and cheap now, expensive in month four:

1. **Where it runs.** Accra colocation, local IaaS, or a regional cloud. This sets the latency story, the cost floor and the operational burden. ARCHITECTURE.md §9 recommends an Accra presence; the arithmetic has to be done against real quotes.
2. **The payment aggregator.** Paystack or Hubtel. Open a test account, push a MoMo test transaction through all three networks, read the webhook payloads, confirm settlement timing and current transaction charges. Decide on evidence, not documentation.
3. **The pricing table.** Cedis per hour per size, per GB-month of storage, per GB egress, per build minute. Nothing downstream — not the disclosure screen, not the metering, not the landing page — can be built without real numbers, and the numbers depend on the answer to decision 1.
4. **Capacity budget.** Memory and CPU for k3s server, PostgreSQL, Valkey, registry, Cilium and six workers, written down and summed, before any node is bought or sized.

**Done when:** all four are written down with the reasoning, and a test MoMo payment has reached a test webhook.

---

## Phase 1 — Foundations

**Duration:** 3–4 weeks.

The monorepo, the schema and the parts of the product that have nothing to do with Kubernetes. Build this first because it is the part where mistakes are cheapest to fix and because everything else needs it.

- Monorepo per ARCHITECTURE.md §11, with shared Rust types in `workers/shared` kept aligned with the database schema from the first commit.
- PostgreSQL schema, forward-only SeaORM migrations: Workspace, Member, Wallet, Project, Environment, GitSource. PostgreSQL-specific DDL is centralized behind typed helpers, with row-level security policies and **tests that assert them** (§5).
- Auth: signup, login, email verification, password reset, short-lived access tokens, rotating refresh tokens with reuse detection. Rate limits in Redis.
- Workspace and team management with the four roles.
- Leptos app shell: marketing page, dashboard layout, settings, empty states.
- Audit log, written from the first privileged action rather than added later.

**Done when:** a user can sign up, create a workspace, invite a member, and see an empty project list — with every action audit-logged and tenant isolation proven by a test that tries to read another workspace's rows.

**Done.** Auth ([plan](./superpowers/plans/2026-11-20-identity-sessions-rls.md)) and workspaces, teams and the audit log ([plan](./superpowers/plans/2026-11-21-workspaces-team-audit.md)) are built, with every privileged action audited in the transaction that makes it and tenant isolation proven by tests running as `ryokai_app`.

**What building it taught.** The rules that matter most here span rows, so no constraint can hold them: a workspace keeps an accepted owner, and nobody grants more than they hold. The first test of the owner rule passed with the protecting lock removed, because two short transactions simply ran one after the other. The test now holds the member rows itself until both changes are in flight, and it fails without the lock. A concurrency test that cannot fail is worth checking for before it is trusted.

---

## Phase 2 — The cluster, and a controller that does one thing

**Duration:** 3–4 weeks. This is the Kubernetes learning phase; treat it as such.

- Node pools: control plane separate from tenant workloads (§9).
- k3s with `--flannel-backend=none --disable-network-policy`, Cilium installed, **NetworkPolicy enforcement verified by a test that attempts a real cross-namespace connection** (§5). Do this before anything depends on it.
- cert-manager with a wildcard certificate for `*.ryokai.app`.
- Internal OCI registry.
- PostgreSQL via CloudNativePG, Valkey, Redis Streams — for the platform's own use.
- `conductor` v1: reads a hand-written Revision row from PostgreSQL and materialises namespace, ResourceQuota, LimitRange, NetworkPolicy, Secret, Deployment, Service, Ingress. Writes observed Replicas back. No builds, no GitHub, no UI — a Revision row inserted by hand becomes a reachable HTTPS URL.

**Done when:** `INSERT` a Revision pointing at a public `nginx` image, and a TLS-terminated URL serves it within a minute. Delete the row, and everything is cleaned up.

This milestone is worth the discipline it takes to stop there. It proves the hardest infrastructure assumption in the architecture with none of the application complexity on top of it.

---

## Phase 3 — Builds

**Duration:** 4–6 weeks. Expect the high end.

- GitHub App: registration, installation flow, webhook receipt with signature verification, installation-token minting, repository and branch listing.
- `forge`: shallow clone, framework detection per the table in §4, build as a Kubernetes Job in an isolated namespace with no cluster API access, a CPU/memory ceiling and a hard timeout.
- Cloud Native Buildpacks for detected frameworks; BuildKit for Dockerfiles. Layer cache keyed on lockfile hash.
- Push to the registry, pin by digest, record the Artifact.
- Build log streaming with secret redaction before persistence.
- Detection results shown and editable in the UI before the first deploy.

**Done when:** Next.js, Laravel, Django and a static site each build from a real repository and produce a digest-pinned Artifact. Laravel is the one to get working first — it is the inspiration for the product, it is common locally, and php-fpm plus nginx plus a queue worker plus a scheduler is the fiddliest of the four. If Laravel works, the others are easier.

**Progress.** The GitHub App half is in the Rust web app ([plan](./superpowers/plans/2026-11-21-projects-github.md)). A workspace connects an installation that GitHub confirms the person can see, lists its repositories, creates a project with a production environment and a queued first deployment, and receives pushes and pull requests through a signed webhook into `git_events`, which `forge` matches to environments. `forge` clones private repositories with an installation token scoped to the one repository and passed to git as a header, never in the clone URL.

---

## Phase 4 — The walking skeleton

**Duration:** 2–3 weeks.

Join phases 2 and 3 into the actual product experience.

- Deployment state machine, surfaced in the UI as something worth watching.
- Revision creation from Artifact + SecretBundle + RuntimeProfile.
- SecretBundle management: encrypted env vars, versioned, decrypted only by `conductor`.
- Readiness-gated cut-over, automatic rollback on probe failure with the probe output shown.
- Rollback to an earlier Revision without a rebuild.
- Default `<environment>-<project>-<workspace>.ryokai.app` URLs on the wildcard certificate.

**Progress.** The console side is in the Rust web app ([deployments plan](./superpowers/plans/2026-11-22-deployments-project-page.md), [settings plan](./superpowers/plans/2026-11-22-project-settings-env-vars.md)):
- **Deploying:** deploy, with the head commit recorded; a deployment list and per-deployment pages showing stages, failure reasons and live build logs through `relay`; revisions with rollback that rebuilds nothing; and a project header with a picture of the live site taken by `lens`.
- **Environment variables:** encrypted, versioned and append-only. The web tier decrypts a set only to apply one change or to reveal one value, with an audit entry; `conductor` decrypts it for the running site.
- **Still to do:** the end-to-end run in the cluster. `deploy/local/workers.sh` runs the workers against a local cluster, but a real repository going live through it hasn't been watched yet.

**Done when:** **GitHub → select repository → deploy → live URL, with no manual steps.** This is the product. Everything after this phase makes it sustainable, affordable or safe — but from here the thing can be demonstrated to a real developer and the feedback is worth more than the next three phases of planning.

---

## Phase 5 — Observability

**Duration:** 2–3 weeks.

- Vector DaemonSet; logs to object storage, with redaction in the pipeline.
- `relay`: SSE endpoints for live build output and live runtime logs, authenticated by short-lived scoped tokens, on its own subdomain (§3).
- VictoriaMetrics; customer-facing request rate, latency, error rate, CPU and memory against ceiling.
- Internal dashboards and alerts: queue depth, reconcile lag, failed deploy rate.

**Done when:** a developer can watch a build live, tail a running application's logs, and see why their app is slow — and the operator is alerted to a stuck reconcile loop before a customer notices.

**A free pilot can start here.** No billing exists yet, which makes a small invited cohort both possible and cheap. Real users will find framework-detection gaps and deploy-path bugs that no amount of internal testing surfaces.

---

## Phase 6 — Metering, without charging

**Duration:** 2 weeks.

- `meter`: per-minute UsageTick accrual from Replica lifetime and volume size, unique on `(subject_id, resource, minute_start)`, rate captured at accrual (§7).
- Usage dashboard: live resource consumption, cost projection in cedis, per-environment breakdown.
- No wallet, no charging. Numbers only.

**Done when:** the dashboard shows what a pilot user's month would have cost, and the numbers survive a worker restart mid-hour without double-counting. Running the meter against real pilot traffic before any money moves is how pricing assumptions get corrected for free.

---

## Phase 7 — Wallet and mobile money

**Duration:** 4–5 weeks.

- Wallet, LedgerEntry, TopUp, BudgetRule schema. Pesewas as integers throughout.
- Aggregator integration behind the `PaymentProvider` interface: MTN MoMo, Telecel Cash, AT Money, card.
- **Webhook signature verification and provider-reference idempotency** — the two controls that cannot be deferred (§7).
- `treasury`: tick-to-debit rollup, balance-versus-ledger reconciliation with drift alerting, low-balance and burn-rate notifications by email and SMS.
- Spending limits with the declared action on breach.
- Zero-balance suspension: compute to zero, everything retained, warning schedule.
- Pre-deploy cost disclosure screen (§7), including what keeps charging while asleep.
- The pending-top-up experience, decided in phase 0 and built deliberately.

**Done when:** a real ₵10 MoMo top-up credits a wallet within seconds, usage debits it accurately, a forged webhook is rejected and logged, a spending limit stops an environment, and a zero balance suspends without losing a single byte of customer data.

**Revenue can start here.**

---

## Phase 8 — Scale-to-zero

**Duration:** 3–4 weeks. The second phase that reliably overruns.

- KEDA HTTP add-on; its interceptor in front of eligible environments.
- `warden`: eligibility rules, idle thresholds, SleepWindow records, wake-latency measurement, and the signal to `meter` that compute billing has stopped or resumed.
- Layer caching on nodes and pre-pull on deploy, to make wakes fast rather than merely correct.
- Always-warm as a priced option with a replica floor of one.
- Sleep state and measured wake latency visible in the dashboard.
- Published per-framework p50 and p95 cold-start numbers.

**Done when:** an idle environment sleeps, the next request is served rather than refused, compute accrual provably stops during the sleep window and resumes on wake, and the measured wake latency is published rather than estimated.

**What the measurement said.** The pre-pull bullet assumed the image pull dominates a cold start. On the development cluster it does not: a woken pod is scheduled immediately and has its container running inside a second, and the six seconds after that were the readiness probe's cadence — the first attempt arriving a fraction too early and the next one five seconds behind it. A startup probe at a one-second cadence took the measured wake from 7000ms to 3000ms, which is a larger improvement than pre-pulling an image that was already on the node could ever have produced.

Pre-pull stays on the list for the multi-node cluster of phase 10, where the image genuinely may not be local — but it is deferred rather than built, because building machinery against an unmeasured assumption is how the probe cadence went unnoticed in the first place.

Deliberately after billing: scale-to-zero is a billing feature as much as an infrastructure one, and it is easier to prove compute charges stop when there is a ledger to prove it against.

---

## Phase 9 — Managed datastores

**Duration:** 3–4 weeks.

- PostgreSQL provisioning via CloudNativePG: database and role on a shared hardened cluster, connection string injected as a secret, network policy restricting access to the owning environment.
- Valkey, same shape.
- Continuous WAL archiving and nightly base backups to object storage; point-in-time recovery.
- One-click restore into a new environment — the only restore path customers will use, and the one that keeps backups tested.
- Dedicated clusters as a paid upgrade on the same operator.

**Done when:** an environment gets a working `DATABASE_URL` it did not configure, a deliberate `DROP TABLE` is recovered by point-in-time restore, and the restore is driven entirely from the dashboard.

**What provisioning turned out to be.** Almost entirely subtraction. A fresh PostgreSQL database grants CONNECT to PUBLIC, so the work is not creating a database — it is revoking the access every other customer would otherwise have to it. The same was true of the cluster's own `tenancy`, `postgres` and `template1`, from inside any of which a tenant could read `pg_database` and enumerate every other customer's database and role names. That was found by trying it rather than by reasoning about it, which is the argument for trying it.

**Dedicated clusters are deferred**, not built. The same operator handles them and the upgrade is a migration rather than a rebuild, which is what the architecture promised and still holds — but there is nobody to sell one to yet, and the shared path is the one every customer uses on day one. Building the paid upgrade first would mean testing the rare case and shipping the common one untested.

---

## Phase 10 — Domains and preview environments

**Duration:** 2–3 weeks.

- Custom hostnames: TXT verification, ACME DNS-01 certificate issuance, status surfaced honestly at each step, DNS instructions written for the registrars Ghanaian customers actually use.
- Preview environments per pull request, with their own URL, secrets and lifecycle, torn down on merge or close.
- Apex and `www` handling, including registrars without ALIAS or ANAME support — a real constraint locally, not an edge case.

**Done when:** a customer points their own domain at an environment, unaided, from the dashboard instructions alone.

---

## Phase 11 — Launch readiness

**Duration:** 3–4 weeks, overlapping phase 10.

- Security pass against every item in §10, with the tenant-isolation and NetworkPolicy tests in CI.
- Restore drill on the platform's own database, executed and recorded.
- Documentation site: quickstart, supported frameworks, environment variables, pricing and billing FAQ, sleep behaviour and its cost implications. Dogfooded on Ryokai.
- Status page and an incident communication channel. Silence during an outage destroys more trust than the outage does.
- Operational runbooks: drain a node without dropping customer workloads, roll back a bad platform deploy, respond to a stuck reconcile, handle a payment-provider outage.
- Terms of service, privacy policy, and a documented, executable account-deletion process — Ghana's Data Protection Act applies (§10).
- An honest SLA. State the real single-site failure domain rather than implying redundancy that does not exist.
- A documented fallback payment path, known before launch day rather than discovered during it.
- Soft launch to an invited cohort — a university network, a local developer community — before any public announcement.

**Done when:** an outage can be communicated, a restore can be performed, a customer can delete their account completely, and the published SLA is one that can be met.

---

## Sequencing summary

| Phase | Focus | Duration |
| --- | --- | --- |
| 0 | Lock region, aggregator, pricing, capacity | 1 wk |
| 1 | Monorepo, schema, auth, workspaces | 3–4 wk |
| 2 | Cluster + `conductor` reconciling one hand-written Revision | 3–4 wk |
| 3 | GitHub App, detection, builds, Artifacts | 4–6 wk |
| 4 | **Walking skeleton: repo → live URL** | 2–3 wk |
| 5 | Logs, metrics, live tail — *free pilot opens* | 2–3 wk |
| 6 | Metering with no charging | 2 wk |
| 7 | Wallet, MoMo, limits — *revenue opens* | 4–5 wk |
| 8 | Scale-to-zero | 3–4 wk |
| 9 | Managed databases and backups | 3–4 wk |
| 10 | Custom domains, preview environments | 2–3 wk |
| 11 | Launch readiness, soft launch | 3–4 wk |

**Roughly 8–10 months to a soft launch**, with a demonstrable product at phase 4 (month 3–4), real users at phase 5 and first revenue at phase 7.

Three properties of this ordering are deliberate:

**One unknown per phase.** Kubernetes is learned in phase 2 with no application logic attached. Builds are fought in phase 3 against a cluster that already works. Scale-to-zero waits until both the runtime and the ledger are trustworthy.

**The product exists at phase 4.** Everything before it is foundation; everything after makes it affordable, safe or sustainable. Real feedback starts five phases before launch, which is the only reliable way to find out that framework detection is wrong about somebody's monorepo.

**Money moves last, and only after metering has been watched.** Phase 6 runs the meter against real traffic with nothing at stake, which is the cheapest possible time to discover that the pricing table is wrong.
