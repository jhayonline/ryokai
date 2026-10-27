#!/usr/bin/env bash
#
# Installs everything the cluster needs beyond k3s itself. Idempotent: safe to rerun.
#
#   deploy/cluster/bootstrap.sh            everything
#   deploy/cluster/bootstrap.sh cilium     one component

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
export PATH="$ROOT/.bin:$PATH"
# shellcheck source=versions.env
source "$ROOT/deploy/cluster/versions.env"

CONTEXT=k3d-ryokai
K="kubectl --context $CONTEXT"
H="helm --kube-context $CONTEXT"

cilium() {
  echo "==> Cilium ${CILIUM_VERSION}"

  $H repo add cilium https://helm.cilium.io/ >/dev/null
  $H repo update cilium >/dev/null

  # CNI paths are left at Cilium's defaults.
  #
  # Pointing them at /var/lib/rancher/k3s/... — which older k3s used and much advice
  # still repeats — makes Cilium write a config this containerd never reads: the agent
  # runs, programs BPF happily, and every node stays NotReady with "cni plugin not
  # initialized". The authority is containerd's own startup config, which on k3s
  # v1.37 reports confDir /etc/cni/net.d and binDirs [/opt/cni/bin]. Check there
  # before changing these:
  #
  #   docker exec k3d-ryokai-agent-0 grep -o '"cni":{[^}]*}' \
  #     /var/lib/rancher/k3s/agent/containerd/containerd.log | head -1
  #
  # kube-proxy is left in place. Replacing it is a real saving on a large cluster and
  # a set of extra failure modes on a small one, and the tenant boundary this phase
  # exists to establish does not depend on it.
  #
  # The separate Envoy daemonset is off: it exists to enforce L7 policy, which nothing
  # here uses yet, and it is a per-node process on capacity that has none to spare.
  $H upgrade --install cilium cilium/cilium \
    --version "$CILIUM_VERSION" \
    --namespace kube-system \
    --set operator.replicas=1 \
    --set ipam.mode=kubernetes \
    --set routingMode=tunnel \
    --set tunnelProtocol=vxlan \
    --set envoy.enabled=false \
    --wait --timeout 5m

  $K -n kube-system rollout status daemonset/cilium --timeout=5m
  $K wait --for=condition=Ready nodes --all --timeout=3m
}

certs() {
  echo "==> cert-manager ${CERT_MANAGER_VERSION}"

  $H repo add jetstack https://charts.jetstack.io >/dev/null
  $H repo update jetstack >/dev/null

  $H upgrade --install cert-manager jetstack/cert-manager \
    --version "$CERT_MANAGER_VERSION" \
    --namespace cert-manager \
    --create-namespace \
    --set crds.enabled=true \
    --set startupapicheck.enabled=false \
    --wait --timeout 5m

  echo "==> issuers and the wildcard certificate"

  # Traefik's CRDs arrive with k3s's own helm job, which can still be running when the
  # cluster first reports ready. The TLSStore below needs them.
  $K wait --for=condition=Established crd/tlsstores.traefik.io --timeout=3m

  $K apply -f "$ROOT/deploy/cluster/manifests/00-issuers.yaml"
  $K -n cert-manager wait --for=condition=Ready certificate/ryokai-local-ca --timeout=3m

  $K apply -f "$ROOT/deploy/cluster/manifests/10-wildcard-certificate.yaml"
  $K -n kube-system wait --for=condition=Ready certificate/ryokai-wildcard --timeout=3m
}

datastores() {
  echo "==> CloudNativePG ${CLOUDNATIVE_PG_VERSION}"

  # Applied server-side: the operator's manifest includes CRDs large enough to exceed
  # the annotation limit a client-side apply uses to record the last applied config.
  $K apply --server-side -f \
    "https://raw.githubusercontent.com/cloudnative-pg/cloudnative-pg/release-${CLOUDNATIVE_PG_VERSION%.*}/releases/cnpg-${CLOUDNATIVE_PG_VERSION}.yaml"

  $K -n cnpg-system rollout status deployment/cnpg-controller-manager --timeout=5m

  echo "==> the platform's own datastores"
  $K apply -f "$ROOT/deploy/cluster/manifests/20-platform.yaml"
  $K apply -f "$ROOT/deploy/cluster/manifests/30-platform-postgres.yaml"
  $K apply -f "$ROOT/deploy/cluster/manifests/40-platform-valkey.yaml"

  $K -n ryokai-system rollout status deployment/valkey --timeout=5m
  $K -n ryokai-system wait --for=condition=Ready cluster/ryokai-platform --timeout=10m
}

case "${1:-all}" in
  cilium) cilium ;;
  certs) certs ;;
  datastores) datastores ;;
  all)
    cilium
    certs
    datastores
    ;;
  *)
    echo "usage: bootstrap.sh [all|cilium|certs|datastores]" >&2
    exit 1
    ;;
esac

echo
echo "Cluster ready."
