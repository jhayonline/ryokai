#!/usr/bin/env bash
#
# Runs the deploy pipeline's workers on this machine, against the local cluster and the
# compose database the web app uses, so Deploy in the browser builds and releases for
# real.
#
#   deploy/local/workers.sh roles    give the workers' database roles a local password
#   deploy/local/workers.sh builder  put the Paketo base builder into the k3d registry
#   deploy/local/workers.sh run      build and run forge, releaser, conductor and relay,
#                                    plus lens and capture for pictures of live sites,
#                                    and steward for managed databases
#
# Development only. The passwords and the secret key here are fixed, public values; a
# real deployment takes them from its secret store (deploy/platform/README.md).
#
# Before `run`: the compose stack is up, migrations have run, the cluster is up
# (deploy/cluster/cluster.sh up), and `roles` and `builder` have been run once.

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
export PATH="$ROOT/.bin:$PATH"

DB_HOST=127.0.0.1:55432
DB_NAME=ryokai
# The development password given to each worker role by `roles`.
PASSWORD=ryokai
WORKERS=(forge releaser conductor relay meter treasury)

# Sites are published on the cluster's ingress port, not 443 (deploy/cluster/k3d.yaml).
SITES_PORT=9443

# The cluster's object storage, forwarded to this machine so lens can sign upload URLs
# that capture (also on this machine) can reach, and the web app can read pictures
# back. The identity can reach the `ryokai` bucket and nothing else
# (deploy/cluster/manifests/70-object-storage.yaml).
STORAGE_PORT=8333
STORAGE_ACCESS_KEY=ryokai-app
STORAGE_SECRET_KEY=ryokai-app-secret
CAPTURE_PORT=8090

# The tenant datastores, forwarded so steward can create databases, roles and cache
# users in them. Steward is the one process holding these credentials.
TENANT_POSTGRES_PORT=55433
TENANT_CACHE_PORT=56380
# The cache administrator's development password, as committed in
# deploy/cluster/manifests/81-tenant-valkey.yaml.
TENANT_CACHE_ADMIN="ryokai-admin:ryokai-cache-admin"

# Paketo's Ubuntu Noble builder: Node.js, nginx and httpd, Python, Go, Java, Ruby, PHP,
# .NET and Procfile, published for both amd64 and arm64. The Jammy builders are
# amd64 only, and on an Apple-silicon machine they run emulated, where the
# buildpacks' Go binaries crash ("found bad pointer in Go heap") partway through a
# build. About 1.45GB.
BUILDER_SOURCE=paketobuildpacks/ubuntu-noble-builder:latest
BUILDER_LOCAL=localhost:5050/paketo/builder:noble
BUILDER_IN_CLUSTER=ryokai-registry:5000/paketo/builder:noble

# Fixed development values. The token key is the web app's own development default
# (apps/web/config/development.yaml), so relay accepts the passes it signs.
DEV_TOKEN_SIGNING_KEY="cnlva2FpLWRldmVsb3BtZW50LW9ubHktc2lnbmluZy1rZXktbmV2ZXItdXNlLWluLXByb2R1Y3Rpb24tMDAwMQ=="
DEV_SECRET_KEY="cnlva2FpLWxvY2FsLWRldmVsb3BtZW50LWtleS0wMDE="

database_url() {
  echo "postgresql://ryokai_$1:${PASSWORD}@${DB_HOST}/${DB_NAME}"
}

postgres_container() {
  local name
  name="$(docker ps --filter label=com.docker.compose.service=postgres --format '{{.Names}}' | head -1)"
  [[ -n "$name" ]] || {
    echo "The compose Postgres is not running: docker compose -f deploy/local/compose.yaml up -d" >&2
    exit 1
  }
  echo "$name"
}

roles() {
  local container
  container="$(postgres_container)"
  for worker in "${WORKERS[@]}" lens steward; do
    docker exec "$container" psql -q -U ryokai -d "$DB_NAME" \
      -c "ALTER ROLE ryokai_${worker} PASSWORD '${PASSWORD}'"
    echo "  ryokai_${worker}"
  done
  echo "Local passwords set."
}

builder() {
  echo "Pulling $BUILDER_SOURCE (about 1.45GB, once)."
  docker pull "$BUILDER_SOURCE"
  docker tag "$BUILDER_SOURCE" "$BUILDER_LOCAL"
  # A local transfer into the k3d registry, so the cluster never pulls it itself.
  docker push "$BUILDER_LOCAL"
}

# Prefixes each line of a worker's output with its name.
label() {
  local name="$1"
  while IFS= read -r line; do printf '%-9s | %s\n' "$name" "$line"; done
}

run() {
  kubectl config use-context k3d-ryokai >/dev/null

  # GITHUB_APP_ID and the private key, for private repositories, plus any
  # TOKEN_SIGNING_KEY the web app was started with.
  if [[ -f "$ROOT/.env" ]]; then
    set -a
    # shellcheck disable=SC1091
    source "$ROOT/.env"
    set +a
  fi
  local token_key="${TOKEN_SIGNING_KEY:-$DEV_TOKEN_SIGNING_KEY}"

  echo "Building the workers."
  cargo build --manifest-path "$ROOT/workers/Cargo.toml" \
    -p ryokai-forge -p ryokai-releaser -p ryokai-conductor -p ryokai-relay -p ryokai-meter -p ryokai-treasury \
    -p ryokai-lens -p ryokai-capture -p ryokai-steward
  local bin="$ROOT/workers/target/debug"

  trap 'kill 0' EXIT INT TERM

  RYOKAI_FORGE_DATABASE_URL="$(database_url forge)" \
  RYOKAI_REGION=accra-1 \
  RYOKAI_BUILDER_IMAGE="$BUILDER_IN_CLUSTER" \
  RYOKAI_REGISTRY_PUSH_HOST=ryokai-registry:5000 \
  RYOKAI_REGISTRY_API=http://localhost:5050 \
  RYOKAI_INSECURE_REGISTRIES=ryokai-registry:5000 \
  RYOKAI_METRICS_LISTEN=127.0.0.1:9102 \
    "$bin/ryokai-forge" 2>&1 | label forge &

  RYOKAI_RELEASER_DATABASE_URL="$(database_url releaser)" \
  RYOKAI_REGION=accra-1 \
  RYOKAI_METRICS_LISTEN=127.0.0.1:9103 \
    "$bin/ryokai-releaser" 2>&1 | label releaser &

  RYOKAI_CONDUCTOR_DATABASE_URL="$(database_url conductor)" \
  RYOKAI_SECRET_KEY="${RYOKAI_SECRET_KEY:-$DEV_SECRET_KEY}" \
  RYOKAI_REGION=accra-1 \
  RYOKAI_BASE_DOMAIN=ryokai.localhost \
  RYOKAI_METRICS_LISTEN=127.0.0.1:9101 \
    "$bin/ryokai-conductor" 2>&1 | label conductor &

  # Counts minutes of compute, builds and databases into usage_ticks. Charges nothing.
  RYOKAI_METER_DATABASE_URL="$(database_url meter)" \
  RYOKAI_METRICS_LISTEN=127.0.0.1:9104 \
    "$bin/ryokai-meter" 2>&1 | label meter &

  # The only process that moves money: credits confirmed top-ups, debits usage, and
  # pauses a workspace whose balance runs out.
  RYOKAI_TREASURY_DATABASE_URL="$(database_url treasury)" \
  RYOKAI_METRICS_LISTEN=127.0.0.1:9106 \
    "$bin/ryokai-treasury" 2>&1 | label treasury &

  RYOKAI_RELAY_DATABASE_URL="$(database_url relay)" \
  TOKEN_SIGNING_KEY="$token_key" \
  APP_ORIGIN=http://localhost:3001 \
  RYOKAI_RELAY_LISTEN=127.0.0.1:8081 \
    "$bin/ryokai-relay" 2>&1 | label relay &

  kubectl -n ryokai-system port-forward svc/object-storage "${STORAGE_PORT}:8333" \
    2>&1 | label storage &

  # Any Chromium will do; capture is a headless browser. Local sites resolve to this
  # machine, which capture refuses unless told it is a development setup.
  local chrome=""
  for candidate in \
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome" \
    "/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" \
    "/Applications/Chromium.app/Contents/MacOS/Chromium"; do
    if [[ -x "$candidate" ]]; then chrome="$candidate"; break; fi
  done
  if [[ -n "$chrome" ]]; then
    CAPTURE_LISTEN="127.0.0.1:${CAPTURE_PORT}" \
    CAPTURE_STORAGE_ORIGIN="http://localhost:${STORAGE_PORT}" \
    CAPTURE_CHROME="$chrome" \
    CAPTURE_ALLOW_PRIVATE=1 \
      "$bin/ryokai-capture" 2>&1 | label capture &

    RYOKAI_LENS_DATABASE_URL="$(database_url lens)" \
    LENS_CAPTURE_URL="http://127.0.0.1:${CAPTURE_PORT}" \
    LENS_STORAGE_ENDPOINT="http://localhost:${STORAGE_PORT}" \
    LENS_STORAGE_ACCESS_KEY="$STORAGE_ACCESS_KEY" \
    LENS_STORAGE_SECRET_KEY="$STORAGE_SECRET_KEY" \
    RYOKAI_SITES_PORT="$SITES_PORT" \
      "$bin/ryokai-lens" 2>&1 | label lens &
  else
    echo "No Chrome, Brave or Chromium found: site pictures are off." >&2
  fi

  kubectl -n ryokai-data port-forward svc/tenant-shared-rw "${TENANT_POSTGRES_PORT}:5432" \
    2>&1 | label tenantdb &
  kubectl -n ryokai-data port-forward svc/tenant-cache "${TENANT_CACHE_PORT}:6379" \
    2>&1 | label cache &

  # The operator generates the superuser's password; read it here, at start, rather
  # than keep a copy anywhere. Percent-encoded because it goes into a URL.
  local tenant_password
  tenant_password="$(kubectl -n ryokai-data get secret tenant-shared-superuser \
    -o jsonpath='{.data.password}' | base64 -d |
    python3 -c 'import sys, urllib.parse; print(urllib.parse.quote(sys.stdin.read(), safe=""))')"

  RYOKAI_STEWARD_DATABASE_URL="$(database_url steward)" \
  RYOKAI_TENANT_ADMIN_URL="postgresql://postgres:${tenant_password}@127.0.0.1:${TENANT_POSTGRES_PORT}/postgres" \
  RYOKAI_CACHE_ADMIN_URL="redis://${TENANT_CACHE_ADMIN}@127.0.0.1:${TENANT_CACHE_PORT}" \
  RYOKAI_REGION=accra-1 \
  RYOKAI_METRICS_LISTEN=127.0.0.1:9107 \
    "$bin/ryokai-steward" 2>&1 | label steward &

  echo "Running. Ctrl-C stops them all."
  wait
}

case "${1:-}" in
  roles) roles ;;
  builder) builder ;;
  run) run ;;
  *)
    echo "usage: deploy/local/workers.sh {roles|builder|run}" >&2
    exit 1
    ;;
esac
