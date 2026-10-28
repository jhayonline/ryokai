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

metrics() {
  echo "==> traefik metrics"
  $K apply -f "$ROOT/deploy/cluster/manifests/60-traefik-metrics.yaml"

  echo "==> victoriametrics and vmalert"

  # The workers run on the developer's machine, which from inside the cluster is the
  # Docker network's gateway. Resolved here rather than committed, because it is this
  # machine's network rather than a property of the platform.
  local worker_host
  worker_host="$(docker network inspect k3d-ryokai \
    --format '{{range .IPAM.Config}}{{.Gateway}}{{end}}' 2>/dev/null)"
  worker_host="${worker_host:-host.k3d.internal}"
  echo "    workers scraped at ${worker_host}"

  sed "s/WORKER_HOST/${worker_host}/g" \
    "$ROOT/deploy/cluster/manifests/61-metrics.yaml" | $K apply -f -

  # Both read their config from a ConfigMap and neither re-reads it on change, so
  # without this a changed scrape target or a new alert rule is applied, reported as
  # applied, and quietly not in effect. vmalert is the worse of the two to miss: a
  # rule that was never loaded looks exactly like a rule that is not firing.
  $K -n ryokai-system rollout restart deployment/victoria-metrics
  $K -n ryokai-system rollout restart deployment/vmalert

  $K -n ryokai-system rollout status deployment/victoria-metrics --timeout=5m
  $K -n ryokai-system rollout status deployment/vmalert --timeout=5m
}

logs() {
  echo "==> object storage"

  # A Job's pod template is immutable, so re-applying a changed one is rejected
  # outright. Deleted first, which is what makes this target re-runnable.
  $K -n ryokai-system delete job object-storage-bucket --ignore-not-found --wait

  $K apply -f "$ROOT/deploy/cluster/manifests/70-object-storage.yaml"
  $K -n ryokai-system rollout status deployment/object-storage --timeout=5m
  $K -n ryokai-system wait --for=condition=complete job/object-storage-bucket --timeout=5m

  echo "==> log collector"

  # The collector's egress names the API server exactly rather than allowing the
  # internet, and the address is this cluster's rather than a property of the
  # platform — so it is resolved here, the same way the worker address is above.
  local apiserver
  apiserver="$($K get svc kubernetes -n default -o jsonpath='{.spec.clusterIP}')"
  echo "    api server at ${apiserver}"

  sed "s|APISERVER_IP|${apiserver}|g" \
    "$ROOT/deploy/cluster/manifests/71-logs.yaml" | $K apply -f -

  # The config is a ConfigMap, and a running collector does not re-read it. Restarted
  # unconditionally so re-running this target actually applies what was just changed.
  $K -n ryokai-logs rollout restart daemonset/log-collector
  $K -n ryokai-logs rollout status daemonset/log-collector --timeout=5m
}

case "${1:-all}" in
  cilium) cilium ;;
  certs) certs ;;
  datastores) datastores ;;
  metrics) metrics ;;
  logs) logs ;;
  all)
    cilium
    certs
    datastores
    metrics
    logs
    ;;
  *)
    echo "usage: bootstrap.sh [all|cilium|certs|datastores|metrics|logs]" >&2
    exit 1
    ;;
esac

echo
echo "Cluster ready."
