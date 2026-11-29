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
`.ryokai.localhost`, and every name ending in `.localhost` already resolves to this
machine, so a deployed site opens at `https://<host>:9443/` with no hosts-file entry.
The certificate comes from the cluster's own CA; trust it once (below) and browsers
stop warning:

```sh
.bin/kubectl --context k3d-ryokai -n cert-manager get secret ryokai-local-ca \
  -o jsonpath='{.data.ca\.crt}' | base64 -d > /tmp/ryokai-ca.crt

curl --cacert /tmp/ryokai-ca.crt "https://$HOST:9443/"
```

## What is installed, and why that choice

| Component | Why |
| --- | --- |
| **k3s** (via k3d) | One binary, a control plane that fits in a few hundred MB, no managed-service bill |
| **Cilium** | k3s ships flannel, which **accepts NetworkPolicy objects and enforces none of them**. The tenant boundary depends on enforcement, so the CNI is replaced before anything is built on it |
| **Traefik** (k3s's own) | A real ingress controller, already there, and lighter than adding another |
| **VictoriaMetrics** | Materially lighter than Prometheus at this size, same query language, and it scrapes directly rather than through a separate agent |
| **Vector** | One DaemonSet reads every tenant container's log, redacts it, and writes it to object storage. Redaction happens here rather than on the way out, so the stored object never contained the secret |
| **SeaweedFS** | S3, which is the interface every shipper and backup tool already has a sink for. MinIO is no longer anonymously pullable and Garage needs a cluster layout assigned before it serves a byte |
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

## Things that each cost a rebuild, or an afternoon, to find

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

**An `ipBlock` naming the API server's address does not grant egress to it.** Cilium
gives the API server a reserved identity, and a CIDR rule never selects it — the
policy is accepted, enforces nothing of what you meant, and the pod sits in a
connect-timeout loop that reads as a broken API server. `toEntities: kube-apiserver`
in a CiliumNetworkPolicy is the only thing that matches it, which is why
`71-logs.yaml` carries one alongside its NetworkPolicy.

**Vector does not interpolate `${VAR}` unless you ask it to.** It needs
`--dangerously-allow-env-var-interpolation`, and without it the literal `${BUCKET}`
is sent to the object store as a bucket name: every batch is rejected and dropped, and
the only sign is an `InvalidAccessKeyId` three screens into the collector's log. The
manifest writes the non-secrets out and passes credentials through the standard AWS
variables instead.

**Neither VictoriaMetrics nor vmalert re-reads its ConfigMap.** `bootstrap.sh metrics`
restarts both for this reason. Miss the vmalert restart and a new rule is applied,
reported as applied, and not loaded — which looks exactly like a rule that is
correctly not firing.

**`ufw` on the host blocks the worker scrapes.** With Docker integration enabled, a
scrape from a pod to a worker on the host is dropped and the `ryokai-workers` targets
read `0/3 up`. The cluster is fine; the firewall is doing its job. Nothing here
changes it — allow the ports on the Docker bridge if you want those targets green
locally.

## Tests

The `cluster` workflow runs these on GitHub's machines, on every push to `main` that
touches the workers, the migrations or the cluster, and on request for any branch:

```sh
gh workflow run cluster.yml --ref <branch>
```

That is the way to run them on a slow or metered connection: nothing is downloaded
here. `.github/workflows/cluster.yml` has the same steps to run by hand. They are in
Rust, in `deploy/cluster/tests`, and run the real controller and release step.

| Test | What it shows |
| --- | --- |
| `network_policy` | Network policies are enforced, both halves |
| `releases` | A release is checked in a copy that gets no visitors. Bad variables, a wrong password caught by the release check page, a suspension part way, and a release made while asleep all leave the site as it should be |
| `data` | A release being checked uses a copy of its database, made and deleted by the real `steward`, even when the app has a copy of the real connection string. The real data is the same after one that fails, and after one stopped for breaking what is live, and changes when that is released anyway |

Two earlier tests were retired with the JavaScript they were written in, and **nothing
replaces them yet**: a repository being built and going live, which also covers `forge`
following a build after a restart, and a printed credential staying out of the log
archive.

The enforcement test is the one that cannot be skipped, and it asserts both halves:
two namespaces are shown to reach each other **before** a policy exists, then
default-deny is applied and the same probe is shown to fail. A deny-only test passes
just as well on a cluster where nothing can reach anything.

## Looking at the metrics and the archive

Neither is published on the host, so reach them with a forward:

```sh
.bin/kubectl --context k3d-ryokai -n ryokai-system port-forward svc/victoria-metrics 18428:8428 &
.bin/kubectl --context k3d-ryokai -n ryokai-system port-forward svc/vmalert 18880:8880 &
.bin/kubectl --context k3d-ryokai -n ryokai-system port-forward svc/object-storage 18333:8333 &

curl -s 'http://127.0.0.1:18428/api/v1/query?query=up' | head -c 200
curl -s http://127.0.0.1:18880/api/v1/alerts | head -c 400
```

Two things that look like faults and are not:

- **instant queries read empty for the first half-minute.** The scrape interval is 30s
  and VictoriaMetrics answers an instant query slightly behind now, so a query run
  immediately after a deploy has nothing to answer from. Wait a scrape.
- **Traefik's per-service metrics do not exist until that service has served a
  request.** An environment nobody has visited has no request-rate series at all,
  which is why the dashboard distinguishes an unreachable metrics store from an idle
  application rather than printing zero for both.

The archive is written by a credential that can only write. Reading it back needs the
operator identity in `70-object-storage.yaml`:

```sh
bun -e '
const s3 = new Bun.S3Client({
  accessKeyId: "ryokai-operator", secretAccessKey: "ryokai-operator-secret",
  bucket: "ryokai-logs", region: "accra", endpoint: "http://127.0.0.1:18333",
});
for (const o of (await s3.list({ prefix: "environment=" })).contents ?? []) {
  console.log(o.key);
}'
```

## Running the controller against it

```sh
cargo build --manifest-path workers/Cargo.toml -p ryokai-conductor

RYOKAI_CONDUCTOR_DATABASE_URL="postgresql://ryokai_conductor:ryokai@127.0.0.1:55432/ryokai" \
RYOKAI_SECRET_KEY="$(openssl rand -base64 32)" \
RYOKAI_REGION=accra-1 RYOKAI_BASE_DOMAIN=ryokai.localhost \
  workers/target/debug/ryokai-conductor
```

It reconciles every environment in its region whose `active_revision_id` is set. Insert
a revision and point an environment at it, and a namespace, quota, limits, four network
policies, a Deployment, a Service and an Ingress appear; soft-delete the environment
and they go away.
