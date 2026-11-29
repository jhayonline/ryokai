#!/usr/bin/env bash
#
# The local cluster's lifecycle.
#
#   deploy/cluster/cluster.sh up       create it and install everything, or only the
#                                      components named after it (see bootstrap.sh)
#   deploy/cluster/cluster.sh down     delete it
#   deploy/cluster/cluster.sh status   what is running
#
# Needs the toolchain: deploy/cluster/toolchain.sh

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
export PATH="$ROOT/.bin:$PATH"
# shellcheck source=versions.env
source "$ROOT/deploy/cluster/versions.env"

CLUSTER=ryokai
CONTEXT="k3d-${CLUSTER}"

need() {
  command -v "$1" >/dev/null || {
    echo "$1 is not on PATH. Run deploy/cluster/toolchain.sh first." >&2
    exit 1
  }
}

up() {
  need k3d
  need kubectl

  if k3d cluster list --output json | grep -q "\"name\":\"${CLUSTER}\""; then
    echo "Cluster ${CLUSTER} already exists. Starting it if stopped."
    k3d cluster start "$CLUSTER"
  else
    # The image comes from versions.env rather than the config file, so there is one
    # place to bump it.
    k3d cluster create --config "$ROOT/deploy/cluster/k3d.yaml" --image "$K3S_IMAGE"
  fi

  kubectl config use-context "$CONTEXT" >/dev/null

  echo
  echo "Nodes are NotReady until a CNI is installed — that is expected with flannel"
  echo "disabled. Installing Cilium now."
  if [[ $# -eq 0 ]]; then
    "$ROOT/deploy/cluster/bootstrap.sh"
  else
    local component
    for component in "$@"; do
      "$ROOT/deploy/cluster/bootstrap.sh" "$component"
    done
  fi
}

down() {
  need k3d
  k3d cluster delete "$CLUSTER"
}

status() {
  need kubectl
  kubectl --context "$CONTEXT" get nodes -o wide
  echo
  kubectl --context "$CONTEXT" get pods -A
}

case "${1:-}" in
  up) shift; up "$@" ;;
  down) down ;;
  status) status ;;
  *)
    echo "usage: cluster.sh {up [component...]|down|status}" >&2
    exit 1
    ;;
esac
