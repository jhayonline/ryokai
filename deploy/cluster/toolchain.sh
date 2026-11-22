#!/usr/bin/env bash
#
# Fetches the cluster toolchain into .bin at the repository root.
#
# Project-local on purpose: nothing is installed system-wide, the versions are the
# ones in versions.env rather than whatever a package manager happens to ship, and
# removing .bin undoes all of it.
#
#   deploy/cluster/toolchain.sh          fetch anything missing
#   deploy/cluster/toolchain.sh --force  refetch everything
#
# Add it to PATH for a shell session:
#   export PATH="$PWD/.bin:$PATH"

set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
BIN="$ROOT/.bin"
# shellcheck source=versions.env
source "$ROOT/deploy/cluster/versions.env"

FORCE=false
[[ "${1:-}" == "--force" ]] && FORCE=true

mkdir -p "$BIN"

case "$(uname -s)" in
  Linux) OS=linux ;;
  Darwin) OS=darwin ;;
  *)
    echo "Unsupported system: $(uname -s)" >&2
    exit 1
    ;;
esac

case "$(uname -m)" in
  x86_64) ARCH=amd64 ;;
  aarch64 | arm64) ARCH=arm64 ;;
  *)
    echo "Unsupported architecture: $(uname -m)" >&2
    exit 1
    ;;
esac

# Compared directly rather than with `--check`: macOS's own sha256sum takes
# different flags from GNU's, and shasum is on both.
verify() {
  local expected="$1" file="$2" actual
  actual="$(shasum -a 256 "$file" | cut -d' ' -f1)"
  if [[ "$actual" != "$expected" ]]; then
    echo "Checksum mismatch for $file" >&2
    rm -f "$file"
    exit 1
  fi
}

have() {
  [[ "$FORCE" == false && -x "$BIN/$1" ]]
}

fetch_kubectl() {
  have kubectl && { echo "  kubectl  already present"; return; }
  echo "  kubectl  $KUBECTL_VERSION"
  curl -fsSL -o "$BIN/kubectl" \
    "https://dl.k8s.io/release/${KUBECTL_VERSION}/bin/${OS}/${ARCH}/kubectl"
  # Published alongside the binary, so a corrupted or substituted download is caught
  # here rather than by a confusing failure three commands later.
  local expected
  expected="$(curl -fsSL "https://dl.k8s.io/release/${KUBECTL_VERSION}/bin/${OS}/${ARCH}/kubectl.sha256")"
  verify "$expected" "$BIN/kubectl"
  chmod +x "$BIN/kubectl"
}

fetch_k3d() {
  have k3d && { echo "  k3d      already present"; return; }
  echo "  k3d      $K3D_VERSION"
  curl -fsSL -o "$BIN/k3d" \
    "https://github.com/k3d-io/k3d/releases/download/${K3D_VERSION}/k3d-${OS}-${ARCH}"
  chmod +x "$BIN/k3d"
}

fetch_helm() {
  have helm && { echo "  helm     already present"; return; }
  echo "  helm     $HELM_VERSION"
  local tmp
  tmp="$(mktemp -d)"
  trap 'rm -rf "$tmp"' RETURN
  curl -fsSL -o "$tmp/helm.tgz" \
    "https://get.helm.sh/helm-${HELM_VERSION}-${OS}-${ARCH}.tar.gz"
  local expected
  expected="$(curl -fsSL "https://get.helm.sh/helm-${HELM_VERSION}-${OS}-${ARCH}.tar.gz.sha256sum" | cut -d' ' -f1)"
  verify "$expected" "$tmp/helm.tgz"
  tar -xzf "$tmp/helm.tgz" -C "$tmp"
  mv "$tmp/${OS}-${ARCH}/helm" "$BIN/helm"
  chmod +x "$BIN/helm"
}

echo "Fetching cluster toolchain into .bin"
fetch_kubectl
fetch_k3d
fetch_helm

echo
echo "Done. Put it on PATH for this shell:"
echo "  export PATH=\"$BIN:\$PATH\""
