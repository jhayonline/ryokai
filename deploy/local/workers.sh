#!/usr/bin/env bash
#
# Runs the deploy pipeline's workers on this machine, against the local cluster and the
# compose database the web app uses, so Deploy in the browser builds and releases for
# real.
#
#   deploy/local/workers.sh roles    give the workers' database roles a local password
#   deploy/local/workers.sh builder  put the Paketo base builder into the k3d registry
#   deploy/local/workers.sh run      build and run forge, releaser, conductor and relay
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
WORKERS=(forge releaser conductor relay)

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
  for worker in "${WORKERS[@]}" lens; do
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
    -p ryokai-forge -p ryokai-releaser -p ryokai-conductor -p ryokai-relay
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

  RYOKAI_RELAY_DATABASE_URL="$(database_url relay)" \
  TOKEN_SIGNING_KEY="$token_key" \
  APP_ORIGIN=http://localhost:3001 \
  RYOKAI_RELAY_LISTEN=127.0.0.1:8081 \
    "$bin/ryokai-relay" 2>&1 | label relay &

  echo "Running. Ctrl-C stops all four."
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
