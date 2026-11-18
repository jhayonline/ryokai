# Ryokai

A Ghana-focused application hosting platform. Connect GitHub, pick a repository, deploy.

Usage-based billing in Ghana cedis, paid from a prepaid mobile-money wallet. Eligible
applications sleep when idle and incur no compute charge while asleep. Costs are
disclosed before deployment and visible live in the dashboard, bounded by a spending
limit the customer sets.

Next.js and TypeScript for the dashboard and API, Rust for the infrastructure workers,
Kubernetes for the runtime, on infrastructure operated locally.

- [docs/ARCHITECTURE.md](./docs/ARCHITECTURE.md) — domain model, topology, deploy path,
  isolation, scale-to-zero, billing, where it runs, security.
- [docs/ROADMAP.md](./docs/ROADMAP.md) — the phased build order.
- [db/SCHEMA.md](./db/SCHEMA.md) — generated column reference for every table.
- [docs/PAYMENTS.md](./docs/PAYMENTS.md) — turning Paystack on, and how money moves.

## Where it is

**Phases 1 to 9 of 11 are complete.** `GitHub → pick a repository → live URL` works
end to end: a commit becomes a digest-pinned image, the image becomes a revision, and
the revision becomes a running container on a TLS URL — with a rollback that runs no
build and an automatic one when a revision will not start. A developer can now watch
that build live, tail the running application, and see why it is slow.

Money moves. Usage is metered to the minute, settled into a prepaid wallet, and topped
up from mobile money; a spending limit stops compute, a zero balance suspends without
deleting anything, and the ledger is reconciled against every balance on a schedule.

Idle applications sleep. An environment with no traffic scales to zero, the next
request is held and served rather than refused, and compute stops accruing for the
whole window — a measured 3.0 second wake, published per framework next to the number
of wakes it was computed from. Always-warm is there for anyone who would rather pay
than wait.

Databases are managed. An environment asks for one and gets a connection string it
never configured, on a shared cluster where one customer cannot open another's
database — and a table dropped by accident comes back, to the second, from the
dashboard.

What is missing from here on is the operational work before a public launch.

What works today:

| | |
| --- | --- |
| Accounts | Sign up, sign in, email verification, password reset, rotating refresh tokens with reuse detection |
| Workspaces | One per account at sign-up, renameable, with a prepaid wallet record |
| Teams | Four roles, invitations by email, role changes and removal, with the invariants enforced |
| Isolation | Row-level security on every tenant table, asserted through the application's own database role |
| Audit | Every privileged action recorded, append-only at the database level |
| Cluster | k3s with Cilium, cert-manager, a wildcard certificate, and separate control-plane and tenant node pools |
| Runtime | A revision in Postgres becomes a namespace, quota, limits, five network policies, a Deployment, a Service and an Ingress — reachable over verified HTTPS |
| Builds | Framework detection, Cloud Native Buildpacks in a sandboxed Job, a layer cache, a digest-pinned artifact, and the build log with secrets redacted before storage |
| GitHub | App authentication, repository and branch listing, signed webhook receipt, push-to-deploy |
| Release | Artifact → revision → serving, readiness-gated, with an automatic rollback when a revision will not start and a one-click one that runs no build |
| Configuration | Encrypted environment variables, versioned per environment, read one at a time |
| Logs | The build log and the running application streamed live over SSE, and every line retained for thirty days in object storage with secrets redacted in the pipeline |
| Metrics | Request rate, p95 latency, error rate, CPU and memory against the size ceiling — from the proxy and the container runtime, with nothing asked of the application |
| Alerts | A stalled worker, a backed-up build queue, releases not reaching readiness, and logs not reaching storage — evaluated by vmalert, each one verified by causing the failure it watches for |
| Metering | One append-only row per minute per billable resource, from observed replica and build lifetimes. A restarted meter cannot double-count: the unique minute key is a constraint, and the database checks that amount equals quantity times rate |
| Pricing | A generated price list in cedis, so the amount recorded on a tick and the figure shown to a customer come from one source. Amounts in micropesewas, because a nano minute costs 0.069 pesewas and integer pesewas would round every tick to zero |
| Usage | Month to date, a projection from the current burn, and breakdowns by resource and by environment |
| Wallet | A prepaid balance whose authority is an append-only ledger, reconciled against it every pass and alerted on if the two ever disagree. Integer pesewas throughout, with sub-pesewa usage carried rather than rounded |
| Payments | MTN MoMo, Telecel Cash, AT Money, card and bank transfer as channels of one aggregator, with the provider declaring which it can actually settle. Signature-verified webhooks, idempotent on the provider's reference, with a designed pending state rather than optimistic credit |
| Limits | A spending limit with the action the customer chose, a low-balance warning with a projection, and a zero-balance suspension that retains every byte |
| Disclosure | What a deploy will cost before it runs, including the part that keeps charging while the application is asleep |
| Sleep | An idle environment scales to zero behind KEDA's interceptor; the next request is held, not refused. Every sleep and wake is recorded, with a named reason wherever an environment will not sleep |
| Cold starts | Measured at both ends by Kubernetes' own clock rather than by a poll, published per framework with the sample count beside it, and shown on the project page next to that environment's own wakes |
| Always-warm | A held replica, billed as reserved capacity at the same per-shape rate as the compute it replaces — the same money, named, so the invoice answers what the warmth cost |
| Databases | PostgreSQL and Valkey on shared hardened clusters, a database and role or an ACL user per datastore, connection string injected into the environment and never shown on a page. One customer cannot open another's database, or reach the cluster from a namespace that was not admitted |
| Recovery | Continuous WAL archiving and nightly base backups to object storage. A deliberate `DROP TABLE` is recovered to the second, into a new database alongside the original so a misjudged moment costs nothing |

Not there yet: dedicated database clusters and SMS delivery — the notification
outbox records an SMS as unsent with a plain reason until a provider is configured,
rather than quietly dropping it.

A real top-up needs Paystack credentials. Without them the platform runs the sandbox
provider, which signs and verifies exactly as the real one does, so the whole money
path is exercised locally and in CI with no account. Two of the published rates — storage and egress — are priced but not yet counted, and
the price list says so per line rather than leaving it to be inferred. There is also no internal dashboard — the operator-facing side
of phase 5 is the alerts plus the metrics store's own query API, and a console for it
has not been built.

## Running it

Needs [Bun](https://bun.sh) 1.4+, Docker, and a Rust toolchain for the worker crates.

```sh
bun install
cp .env.example .env                                  # defaults match the compose file
docker compose -f deploy/local/compose.yaml up -d     # postgres on 55432, valkey on 56379
bun run db:migrate
RYOKAI_ROLE_PASSWORD=ryokai bun run db:roles          # the roles have no password until this runs
bun run dev                                           # Leptos UI on http://localhost:3001
bun run dev:next-server                               # temporary Next API on :3000
```

`MAIL_TRANSPORT=log` writes verification and invitation emails to the terminal, links
included — no provider is wired up yet.

Postgres and Valkey run on non-default ports deliberately, so this never collides with
another project's containers on the same machine.

## Checks

```sh
bun run typecheck         # every workspace
bun test db/tests         # tenant isolation, through the ryokai_app role
bun test apps/next-server/src     # unit tests: tokens, authorisation, slugs
bun test apps/next-server/tests   # end to end over HTTP; needs the API running
bun run generate:check    # generated types still match the contract
cargo test --manifest-path workers/Cargo.toml
```

CI runs all of these on every push. The cluster suite is separate, because it builds a
Kubernetes cluster from nothing and takes minutes:

```sh
deploy/cluster/toolchain.sh     # kubectl, k3d, helm into .bin — nothing system-wide
deploy/cluster/cluster.sh up
bun test deploy/cluster/tests
```

See [deploy/cluster/README.md](./deploy/cluster/README.md).

## Layout

```
apps/web/          Rust/Leptos — marketing, auth and dashboard UI
apps/next-server/  Temporary Next.js API and webhooks during the backend migration
workers/           Rust cargo workspace: shared types, and the five workers
packages/contracts The domain contract, and the generators that keep TypeScript,
                   Rust and the schema reference in step
db/                Forward-only migrations, the migration runner, isolation tests
deploy/            Local compose file, and the cluster: k3d config, bootstrap, manifests
docs/              Architecture and roadmap
```

`workers/` holds six processes. `forge` turns a repository into an image, `releaser`
binds an image to an environment as a revision, and `conductor` reconciles the cluster
towards the database; `relay` streams logs, `meter` counts minutes, and `treasury`
moves money. None is reachable from the web tier.

The split is deliberate rather than tidy. No single one of them can both build an
image and put it into production, `relay` can write nothing at all, `meter` cannot
rewrite a usage record it has already written, and `treasury` can append to the ledger
but never edit it — each holds a database role narrow
enough to read in one sitting, and `db/tests` asserts the grants rather than trusting
the migration that wrote them.

`packages/contracts` is the thing to read first. The domain is described once in
`src/domain.ts`, and the TypeScript types, the Rust types and `db/SCHEMA.md` are all
generated from it — so the API and the workers cannot drift apart without CI noticing.
