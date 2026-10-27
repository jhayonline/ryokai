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

## Where it is

**Phases 1 to 3 of 11 are complete.** A repository becomes a digest-pinned image, and
a database row becomes a running container with a TLS URL. The two halves are not yet
joined: nothing creates the revision that would put a freshly built image into
production. That is phase 4, and it is the point at which
`GitHub → pick a repository → live URL` works end to end.

What works today:

| | |
| --- | --- |
| Accounts | Sign up, sign in, email verification, password reset, rotating refresh tokens with reuse detection |
| Workspaces | One per account at sign-up, renameable, with a prepaid wallet record |
| Teams | Four roles, invitations by email, role changes and removal, with the invariants enforced |
| Isolation | Row-level security on every tenant table, asserted through the application's own database role |
| Audit | Every privileged action recorded, append-only at the database level |
| Cluster | k3s with Cilium, cert-manager, a wildcard certificate, and separate control-plane and tenant node pools |
| Runtime | A revision in Postgres becomes a namespace, quota, limits, four network policies, a Deployment, a Service and an Ingress — reachable over verified HTTPS |
| Builds | Framework detection, Cloud Native Buildpacks in a sandboxed Job, a layer cache, a digest-pinned artifact, and the build log with secrets redacted before storage |
| GitHub | App authentication, repository and branch listing, signed webhook receipt, push-to-deploy |

Not there yet: releasing a built image into an environment, metering, the wallet,
scale-to-zero, and managed databases.

## Running it

Needs [Bun](https://bun.sh) 1.4+, Docker, and a Rust toolchain for the worker crates.

```sh
bun install
cp .env.example .env                                  # defaults match the compose file
docker compose -f deploy/local/compose.yaml up -d     # postgres on 55432, valkey on 56379
bun run db:migrate
bun run dev                                           # http://localhost:3000
```

`MAIL_TRANSPORT=log` writes verification and invitation emails to the terminal, links
included — no provider is wired up yet.

Postgres and Valkey run on non-default ports deliberately, so this never collides with
another project's containers on the same machine.

## Checks

```sh
bun run typecheck         # every workspace
bun test db/tests         # tenant isolation, through the ryokai_app role
bun test apps/web/src     # unit tests: tokens, authorisation, slugs
bun test apps/web/tests   # end to end over HTTP; needs the app running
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
apps/web/          Next.js — marketing, dashboard, API, webhooks
workers/           Rust cargo workspace: shared types, and the conductor
packages/contracts The domain contract, and the generators that keep TypeScript,
                   Rust and the schema reference in step
db/                Forward-only migrations, the migration runner, isolation tests
deploy/            Local compose file, and the cluster: k3d config, bootstrap, manifests
docs/              Architecture and roadmap
```

`workers/` holds the two workers: `conductor` reconciles the cluster towards the
database, `forge` turns a repository into an image. Neither is reachable from the web
tier, and between them they hold every credential that can change the cluster or
create an artifact.

`packages/contracts` is the thing to read first. The domain is described once in
`src/domain.ts`, and the TypeScript types, the Rust types and `db/SCHEMA.md` are all
generated from it — so the API and the workers cannot drift apart without CI noticing.
