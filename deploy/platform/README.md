# Running Ryokai's own services

The cluster manifests in `deploy/cluster/manifests` build the ground the platform
stands on: Cilium, cert-manager, the registry, the platform's Postgres and Valkey,
metrics, logs and object storage. These manifests are the platform itself — the web
tier and the eight workers.

Separate directories because they have different lifecycles. The cluster is built once
and changed rarely; these are redeployed on every release.

## What runs where

Everything here is scheduled onto the control-plane pool and tolerates its taint.
Tenant workloads get the agent pool and nothing else, per ARCHITECTURE.md §9: a
customer's runaway process must not be able to starve the component that bills them.

| | |
| --- | --- |
| `10-web.yaml` | The Next.js tier — marketing page, dashboard, API, webhooks |
| `20-workers-rbac.yaml` | What each worker may do to the cluster. Four of the eight speak to Kubernetes; the other four are given no token |
| `30-workers.yaml` | The eight workers, plus the Service and Ingress for `relay`, the only one anything connects to |

## Secrets

Nothing here carries a credential. Each component reads its own Secret, and the
Secrets are created out of band — by hand on a development cluster, from the secret
store anywhere else:

```sh
kubectl -n ryokai-system create secret generic ryokai-web \
  --from-literal=DATABASE_URL="postgresql://ryokai_app:...@ryokai-platform-rw:5432/ryokai" \
  --from-literal=REDIS_URL="redis://valkey:6379" \
  --from-literal=TOKEN_SIGNING_KEY="$(head -c 32 /dev/urandom | base64 -w0)" \
  --from-literal=RYOKAI_SECRET_KEY="$(head -c 32 /dev/urandom | base64 -w0)"
```

Each worker reads its own Secret, `ryokai-<worker>`, carrying at least
`RYOKAI_<WORKER>_DATABASE_URL`. Three carry more:

- `ryokai-conductor` also holds `RYOKAI_SECRET_KEY`
- `ryokai-relay` also holds `TOKEN_SIGNING_KEY`
- `ryokai-steward` also holds `RYOKAI_TENANT_ADMIN_URL` and `RYOKAI_CACHE_ADMIN_URL`,
  both required, both superuser credentials on the clusters holding customer data

`RYOKAI_SECRET_KEY` is the one to be careful with: the web tier encrypts customer
environment variables with it and `conductor` decrypts with the same value, so the two
Secrets must agree and neither can be rotated alone.

The database roles have no password until `bun run db:roles` sets one — see
`db/role-passwords.ts`. The value in the connection string above is whatever that was
given.

## Images

Built from the repository root:

```sh
docker build -f apps/next-server/Dockerfile -t ryokai/next-server:$(git rev-parse --short HEAD) .
docker build -f workers/Dockerfile -t ryokai/workers:$(git rev-parse --short HEAD) .
```

Tagged by commit rather than `latest`, so a rollback names a thing that exists and a
pod restart cannot quietly pick up a different build.

## Keeping the manifests honest

`deploy/platform/tests/env-parity.test.ts` reads `30-workers.yaml` back and compares it
against the workers' own source. It fails when a manifest sets a variable no worker
reads, when a credential appears as a plain value instead of coming from a Secret, or
when a worker that never calls the Kubernetes API is given a service account token
anyway. It runs in the fast CI job, next to the redaction parity check, because it is
text comparison and needs no cluster.

That last assertion is the one worth keeping. Eight processes with eight sets of
permissions is the architecture; a manifest that quietly mounts a token into `treasury`
undoes it without changing a line of Rust.
