# The cluster

Ryokai's runtime. Locally this is k3s in Docker via k3d; on real capacity the same
pieces are installed on real nodes, and the only differences are the certificate
issuer and the number of nodes.

```sh
deploy/cluster/toolchain.sh      # kubectl, k3d, helm into .bin — nothing system-wide
deploy/cluster/cluster.sh up     # create the cluster and install everything
deploy/cluster/cluster.sh status
deploy/cluster/cluster.sh down
```

Ingress is published on the host at **9080** and **9443**. Hostnames end in
`.ryokai.test`, which resolves nowhere, so reach an environment with `--resolve`:

```sh
.bin/kubectl --context k3d-ryokai -n cert-manager get secret ryokai-local-ca \
  -o jsonpath='{.data.ca\.crt}' | base64 -d > /tmp/ryokai-ca.crt

curl --resolve "$HOST:9443:127.0.0.1" --cacert /tmp/ryokai-ca.crt "https://$HOST:9443/"
```

## What is installed, and why that choice

| Component | Why |
| --- | --- |
| **k3s** (via k3d) | One binary, a control plane that fits in a few hundred MB, no managed-service bill |
| **Cilium** | k3s ships flannel, which **accepts NetworkPolicy objects and enforces none of them**. The tenant boundary depends on enforcement, so the CNI is replaced before anything is built on it |
| **Traefik** (k3s's own) | A real ingress controller, already there, and lighter than adding another |
| **cert-manager** | A local CA here, ACME DNS-01 on real infrastructure. Both sit behind a ClusterIssuer, so nothing that consumes certificates changes between them |
| **CloudNativePG** | The same operator that will provision tenant databases, so a shared-to-dedicated move is a migration rather than a rebuild |
| **Valkey** | Rate limit counters and the work streams the API hands the workers |

## The two node pools

The server node is the control plane and carries a `NoSchedule` taint; the agent node
carries `ryokai.dev/pool=tenant` and is where tenant workloads run. ARCHITECTURE §9
requires that separation: one customer's runaway process must not be able to starve
the API server. Tenant pods select the tenant pool, and platform workloads select the
control-plane pool with the toleration that needs — so the separation holds in both
directions, and the acceptance test asserts which node a tenant pod landed on.

## Three things that each cost a cluster rebuild to find

Recorded because none of them announce themselves.

**Do not mount the host's `/sys/fs/cgroup` into the nodes.** k3s-in-Docker manages its
own cgroup namespace, and bind-mounting over it leaves runc unable to create any pod
cgroup: every pod fails with `unable to apply cgroup configuration ... no such file or
directory`, including the CNI the mount was added for.

**Do not mount one host `/sys/fs/bpf` into every node.** Two Cilium agents then share
one BPF filesystem and delete each other's endpoint programs, logging `Detected
unexpected endpoint BPF program removal` on a loop. Cilium mounts its own per node.

**Do not override Cilium's CNI paths.** Advice to point them at
`/var/lib/rancher/k3s/...` is older than this k3s. Pointed there, Cilium writes a
config containerd never reads: the agent runs, programs BPF happily, and every node
stays `NotReady` with `cni plugin not initialized`. The authority is containerd's own
startup config:

```sh
docker exec k3d-ryokai-agent-0 \
  grep -o '"cni":{[^}]*}' /var/lib/rancher/k3s/agent/containerd/containerd.log | head -1
```

## Tests

```sh
bun test deploy/cluster/tests/network-policy.test.ts    # enforcement, both halves
bun test deploy/cluster/tests/revision-to-url.test.ts   # a row becomes a live URL
```

The enforcement test is the one that cannot be skipped, and it asserts both halves:
two namespaces are shown to reach each other **before** a policy exists, then
default-deny is applied and the same probe is shown to fail. A deny-only test passes
just as well on a cluster where nothing can reach anything.

## Running the controller against it

```sh
cargo build --manifest-path workers/Cargo.toml -p ryokai-conductor

RYOKAI_CONDUCTOR_DATABASE_URL="postgresql://ryokai_conductor:ryokai@127.0.0.1:55432/ryokai" \
RYOKAI_SECRET_KEY="$(head -c 32 /dev/urandom | base64 -w0)" \
RYOKAI_REGION=accra-1 RYOKAI_BASE_DOMAIN=ryokai.test \
  workers/target/debug/ryokai-conductor
```

It reconciles every environment in its region whose `active_revision_id` is set. Insert
a revision and point an environment at it, and a namespace, quota, limits, four network
policies, a Deployment, a Service and an Ingress appear; soft-delete the environment
and they go away.
