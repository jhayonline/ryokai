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
| `20-workers-rbac.yaml` | What each worker may do to the cluster. Four of the eight speak to Kubernetes; the other four are given no token |
| `30-workers.yaml` | The eight workers, plus the Service and Ingress for `relay`, the only one anything connects to |

## Secrets

Nothing here carries a credential. Each component reads its own Secret, and the
Secrets are created out of band — by hand on a development cluster, from the secret
store anywhere else:

```sh
kubectl -n ryokai-system create secret generic ryokai-conductor \
  --from-literal=RYOKAI_CONDUCTOR_DATABASE_URL="postgresql://ryokai_conductor:...@ryokai-platform-rw:5432/ryokai" \
  --from-literal=RYOKAI_SECRET_KEY="$(head -c 32 /dev/urandom | base64 -w0)"
```

Each worker reads its own Secret, `ryokai-<worker>`, carrying at least
`RYOKAI_<WORKER>_DATABASE_URL`. Several carry more:

- `ryokai-conductor` also holds `RYOKAI_SECRET_KEY`
- `ryokai-relay` also holds `TOKEN_SIGNING_KEY`
- `ryokai-forge` also holds `GITHUB_APP_ID` and `GITHUB_APP_PRIVATE_KEY` (the PEM
  text), the same values the web app uses, to read private repositories. Without
  them `forge` builds public repositories only. It asks for a token per build that
  can read that one repository for at most an hour.
- `ryokai-lens` also holds `LENS_STORAGE_ACCESS_KEY` and `LENS_STORAGE_SECRET_KEY`,
  to sign upload URLs for `capture`, which holds no credentials at all
  (`40-pictures.yaml`)
- `ryokai-steward` also holds `RYOKAI_TENANT_ADMIN_URL` and `RYOKAI_CACHE_ADMIN_URL`,
  both required, both superuser credentials on the clusters holding customer data

`RYOKAI_SECRET_KEY` is the one to be careful with: the future Rust API will encrypt
customer environment variables with it and `conductor` decrypts with the same value,
so the two Secrets must agree and neither can be rotated alone.

The database role passwords are supplied through the deployment's secret store. The
value in the connection string above must match the provisioned role password.

## Images

Built from the repository root:

```sh
docker build -f workers/Dockerfile -t ryokai/workers:$(git rev-parse --short HEAD) .
docker build -f workers/capture/Dockerfile -t ryokai/capture:$(git rev-parse --short HEAD) .
```

Tagged by commit rather than `latest`, so a rollback names a thing that exists and a
pod restart cannot quietly pick up a different build.

## Keeping the manifests honest

The worker manifests remain under `deploy/platform`; their environment and permission
contracts should stay aligned with the corresponding Rust processes.
