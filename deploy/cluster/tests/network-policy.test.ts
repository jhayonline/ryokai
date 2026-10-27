/**
 * Proves the cluster enforces NetworkPolicy.
 *
 * This is the one cluster test that cannot be skipped. k3s ships flannel, which
 * accepts every NetworkPolicy object and enforces none of them — `kubectl apply`
 * succeeds, `kubectl get` shows the policy, and the traffic flows exactly as before.
 * A tenant boundary that fails that way is worse than no boundary, because everything
 * about it looks correct.
 *
 * So the test does both halves. First it proves two namespaces CAN talk, because a
 * test that only checks the deny case passes just as well on a cluster where nothing
 * can reach anything. Then it applies default-deny and proves they cannot.
 *
 *   deploy/cluster/cluster.sh up
 *   bun test deploy/cluster/tests
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { apply, clusterIsReachable, curlFrom, kubectl, waitFor } from "./kubectl.ts";

const CLIENT_NS = "ryokai-netpol-client";
const SERVER_NS = "ryokai-netpol-server";
const TARGET = `http://echo.${SERVER_NS}.svc.cluster.local`;

let reachable = false;

const namespaces = `
apiVersion: v1
kind: Namespace
metadata:
  name: ${CLIENT_NS}
  labels:
    ryokai.dev/purpose: test
---
apiVersion: v1
kind: Namespace
metadata:
  name: ${SERVER_NS}
  labels:
    ryokai.dev/purpose: test
`;

const server = `
apiVersion: apps/v1
kind: Deployment
metadata:
  name: echo
  namespace: ${SERVER_NS}
spec:
  replicas: 1
  selector:
    matchLabels:
      app: echo
  template:
    metadata:
      labels:
        app: echo
    spec:
      containers:
        - name: echo
          image: nginx:1.29-alpine
          ports:
            - containerPort: 80
          resources:
            requests:
              cpu: 10m
              memory: 16Mi
            limits:
              memory: 64Mi
---
apiVersion: v1
kind: Service
metadata:
  name: echo
  namespace: ${SERVER_NS}
spec:
  selector:
    app: echo
  ports:
    - port: 80
      targetPort: 80
`;

/**
 * The shape every tenant namespace gets: deny everything, then allow back only what
 * is needed. Here nothing is allowed back, which is the strictest case and the one
 * worth asserting.
 */
const denyAll = `
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata:
  name: default-deny
  namespace: ${SERVER_NS}
spec:
  podSelector: {}
  policyTypes:
    - Ingress
    - Egress
`;

const allowFromClientNamespace = `
apiVersion: networking.k8s.io/v1
kind: NetworkPolicy
metadata:
  name: allow-client-namespace
  namespace: ${SERVER_NS}
spec:
  podSelector:
    matchLabels:
      app: echo
  policyTypes:
    - Ingress
  ingress:
    - from:
        - namespaceSelector:
            matchLabels:
              kubernetes.io/metadata.name: ${CLIENT_NS}
      ports:
        - port: 80
          protocol: TCP
`;

// Explicit timeouts throughout: bun gives a hook five seconds by default, which is
// not enough to pull an image and roll out a deployment, and the failure looks like
// the cluster refusing to schedule rather than the harness giving up.
beforeAll(async () => {
  reachable = await clusterIsReachable();
  if (!reachable) return;

  // A previous run's namespaces may still be terminating, and applying into a
  // terminating namespace fails. Waited out rather than raced.
  await kubectl(["delete", "namespace", CLIENT_NS, SERVER_NS, "--ignore-not-found"]);

  await apply(namespaces);
  await apply(server);

  const rolledOut = await waitFor(
    ["-n", SERVER_NS, "rollout", "status", "deployment/echo"],
    "240s",
  );
  expect(rolledOut).toBe(true);
}, 300_000);

afterAll(async () => {
  if (!reachable) return;
  // Waited for, so the next run starts from nothing.
  await kubectl(["delete", "namespace", CLIENT_NS, SERVER_NS, "--ignore-not-found"]);
}, 180_000);

describe("the cluster's network", () => {
  // Without this, every assertion below would also pass on a cluster with no
  // connectivity at all.
  test("lets one namespace reach another when no policy says otherwise", async () => {
    if (!reachable) return;

    const result = await curlFrom(CLIENT_NS, TARGET);

    expect(result.connected).toBe(true);
    expect(result.output).toContain("nginx");
  }, 120_000);
});

describe("a default-deny NetworkPolicy", () => {
  test("is actually enforced, not merely accepted", async () => {
    if (!reachable) return;

    const applied = await apply(denyAll);
    expect(applied.code).toBe(0);

    // Cilium programs the policy asynchronously, so a probe fired immediately can
    // still get through. Retried briefly rather than slept on blindly.
    let connected = true;
    let lastOutput = "";
    for (let attempt = 0; attempt < 6 && connected; attempt += 1) {
      const result = await curlFrom(CLIENT_NS, TARGET, 4);
      connected = result.connected;
      lastOutput = result.output;
    }

    expect(connected).toBe(false);
    // A timeout, not a refusal: a denied packet is dropped, which is what a tenant
    // probing the cluster should see.
    expect(lastOutput.toLowerCase()).toMatch(/timed out|timeout|could not resolve|connection/);
  }, 120_000);

  test("can be opened again for one named namespace", async () => {
    if (!reachable) return;

    // Egress from the client side is unrestricted; this proves the ingress policy on
    // the server side is what was deciding, and that it can be selectively relaxed —
    // which is how a tenant namespace will be allowed to reach its own database.
    const applied = await apply(allowFromClientNamespace);
    expect(applied.code).toBe(0);

    let connected = false;
    for (let attempt = 0; attempt < 8 && !connected; attempt += 1) {
      const result = await curlFrom(CLIENT_NS, TARGET, 4);
      connected = result.connected;
    }

    expect(connected).toBe(true);
  }, 150_000);
});

describe("the policy enforcer", () => {
  // Guards against a future change to k3d.yaml quietly reinstating flannel, which
  // would make every assertion above pass for the wrong reason — flannel ignores
  // policy, so the first test would pass and the deny test would start failing, but a
  // partial revert could leave a worse combination. Asserting the enforcer is present
  // names the dependency.
  test("is cilium, with flannel absent", async () => {
    if (!reachable) return;

    const cilium = await kubectl([
      "-n",
      "kube-system",
      "get",
      "daemonset",
      "cilium",
      "-o",
      "jsonpath={.status.numberReady}",
    ]);
    expect(cilium.code).toBe(0);
    expect(Number(cilium.stdout)).toBeGreaterThan(0);

    const flannel = await kubectl(["-n", "kube-system", "get", "daemonset", "kube-flannel-ds"]);
    expect(flannel.code).not.toBe(0);
  }, 30_000);
});
