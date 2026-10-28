/**
 * What a running application prints, and what the archive keeps of it.
 *
 * The milestone this asserts: a tenant pod writes a line containing a credential, and
 * the object that lands in storage contains the line without the credential. Not that
 * the pattern matches in isolation — redaction-parity.test.ts already compares the
 * patterns as text — but that the whole path holds: the collector finds the file, the
 * transform runs, the object is written under the right prefix, and the secret is not
 * in it.
 *
 * This needs a cluster with the log stack bootstrapped (`bootstrap.sh logs`) and takes
 * a couple of minutes, because the archive is batched on a one-minute timer and
 * shortening that for a test would be testing something the product does not do.
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { clusterIsReachable, kubectl } from "./kubectl.ts";

/**
 * A tenant namespace invented for this test, torn down at the end.
 *
 * The environment is new on every run, and that is the point: the archive is keyed by
 * environment and nothing deletes an object once written, so a fixed id would let a
 * run pass on the objects its predecessor wrote. A fresh prefix means every assertion
 * below is about logs this run caused.
 */
const WORKSPACE = "d1111111-7777-4000-8000-000000000001";
const ENVIRONMENT = crypto.randomUUID();
const REVISION = "d4444444-7777-4000-8000-000000000001";
const NAMESPACE = `ryokai-env-${ENVIRONMENT}`;

const BUCKET = "ryokai-logs";
const PORT = 18334;

/**
 * Lines the probe prints, and what the archive is expected to hold.
 *
 * `secret` is the substring that must not survive anywhere in the archive; `expect`
 * is what the line should read as afterwards. A line with no secret is there to catch
 * over-redaction, which is the failure that makes people turn redaction off.
 */
const LINES = [
  {
    print: "listening on port 8080",
    expect: "listening on port 8080",
    secret: undefined,
  },
  {
    print:
      "fatal: could not read from https://x-access-token:ghs_16C7e42F292cSECRET@github.com/ama/checkout.git",
    // The host survives, because which host was unreachable is the point of the line.
    expect: "fatal: could not read from https://[redacted]@github.com/ama/checkout.git",
    secret: "ghs_16C7e42F292cSECRET",
  },
  {
    print: "deploying with ghp_abcdefghijklmnopqrstuvwxyz0123456789 now",
    expect: "deploying with [redacted] now",
    secret: "ghp_abcdefghijklmnopqrstuvwxyz0123456789",
  },
  {
    print: "DATABASE_PASSWORD=hunter2 and OK=yes",
    // The name is kept and the unrelated variable is untouched.
    expect: "DATABASE_PASSWORD=[redacted] and OK=yes",
    secret: "hunter2",
  },
  {
    print: "Authorization: Bearer eyJhbGciOiJIUzI1NiJ9.abcdefghij.klmnopqrst",
    // `Bearer` is kept along with the header name: the scheme is not the secret, and
    // keeping it is what makes the line still legible as an authorization attempt.
    expect: "Authorization: Bearer [redacted]",
    secret: "eyJhbGciOiJIUzI1NiJ9.abcdefghij.klmnopqrst",
  },
  {
    print: "-----BEGIN RSA PRIVATE KEY-----",
    expect: "[redacted] private key omitted",
    secret: undefined,
  },
  {
    // The body of the key. Dropped outright rather than masked, so there is no
    // `expect` — it must simply not be in the archive at all.
    print: "MIIEpAIBAAKCAQEA3Zx8s0k1TnQ5yY2o1Q8m9Zq7kaGVsbG8gdGhpcyBpcyBzZWNyZXQ",
    expect: undefined,
    secret: "MIIEpAIBAAKCAQEA3Zx8s0k1TnQ5yY2o1Q8m9Zq7kaGVsbG8gdGhpcyBpcyBzZWNyZXQ",
  },
  {
    print: "served 200 in 12ms",
    expect: "served 200 in 12ms",
    secret: undefined,
  },
] as const;

function probeManifest(): string {
  // A block scalar, indented to match. The lines contain quotes, which a YAML flow
  // sequence cannot hold without escaping them into something sh then mangles.
  const script = LINES.map((line) => `          echo ${JSON.stringify(line.print)}`).join(
    "\n",
  );

  return `
apiVersion: v1
kind: Namespace
metadata:
  name: ${NAMESPACE}
  labels:
    # The label the collector selects namespaces by. Without it this namespace is not
    # a tenant as far as the pipeline is concerned, which is itself worth asserting.
    app.kubernetes.io/managed-by: ryokai-conductor
    ryokai.dev/workspace: ${WORKSPACE}
    ryokai.dev/environment: ${ENVIRONMENT}
    pod-security.kubernetes.io/enforce: restricted
---
apiVersion: v1
kind: Pod
metadata:
  name: log-probe
  namespace: ${NAMESPACE}
  labels:
    app.kubernetes.io/managed-by: ryokai-conductor
    ryokai.dev/workspace: ${WORKSPACE}
    ryokai.dev/environment: ${ENVIRONMENT}
    ryokai.dev/revision: ${REVISION}
    ryokai.dev/process: web
spec:
  restartPolicy: Never
  nodeSelector:
    ryokai.dev/pool: tenant
  securityContext:
    runAsNonRoot: true
    runAsUser: 1000
    runAsGroup: 1000
    seccompProfile:
      type: RuntimeDefault
  containers:
    - name: printer
      image: busybox:1.37
      command: ["sh", "-c"]
      args:
        - |
${script}
          # Sleeps afterwards so the pod stays alive: a terminated pod's log file can
          # be reaped before the collector has flushed, which would make this test
          # flaky for a reason that has nothing to do with redaction.
          sleep 900
      securityContext:
        allowPrivilegeEscalation: false
        capabilities:
          drop: ["ALL"]
`;
}

interface Stored {
  readonly message: string;
  readonly pod: string;
  readonly environmentId: string | null;
  readonly workspaceId: string | null;
  readonly revisionId: string | null;
  readonly process: string | null;
}

let forward: ReturnType<typeof Bun.spawn> | undefined;
let reachable = false;

/** Everything in the archive under this environment's prefix. */
async function archived(): Promise<{ keys: string[]; rows: Stored[] }> {
  const store = new Bun.S3Client({
    // The operator identity, which can read. The collector's own credential cannot,
    // deliberately — so a test that read with it would be asserting the wrong thing.
    accessKeyId: "ryokai-operator",
    secretAccessKey: "ryokai-operator-secret",
    bucket: BUCKET,
    region: "accra",
    endpoint: `http://127.0.0.1:${PORT}`,
  });

  const listed = await store.list({ prefix: `environment=${ENVIRONMENT}/` });
  const keys = (listed.contents ?? []).map((entry) => entry.key);

  const rows: Stored[] = [];
  for (const key of keys) {
    const body = await store.file(key).text();
    for (const line of body.split("\n")) {
      if (line.trim() !== "") rows.push(JSON.parse(line) as Stored);
    }
  }

  return { keys, rows };
}

beforeAll(async () => {
  reachable = await clusterIsReachable();
  if (!reachable) return;

  await kubectl(["delete", "namespace", NAMESPACE, "--ignore-not-found", "--wait"]);
  const created = await kubectl(["apply", "-f", "-"], probeManifest());
  expect(created.code, created.stderr).toBe(0);

  const ready = await kubectl([
    "-n",
    NAMESPACE,
    "wait",
    "--for=condition=Ready",
    "pod/log-probe",
    "--timeout=120s",
  ]);
  expect(ready.code, ready.stderr).toBe(0);

  forward = Bun.spawn(
    [
      `${import.meta.dir}/../../../.bin/kubectl`,
      "--context",
      process.env["RYOKAI_KUBE_CONTEXT"] ?? "k3d-ryokai",
      "-n",
      "ryokai-system",
      "port-forward",
      "svc/object-storage",
      `${PORT}:8333`,
    ],
    { stdout: "ignore", stderr: "ignore" },
  );

  // The store answers 403 to an unsigned request, which is proof it is listening.
  for (let attempt = 0; attempt < 30; attempt += 1) {
    try {
      await fetch(`http://127.0.0.1:${PORT}/`);
      break;
    } catch {
      await Bun.sleep(1000);
    }
  }
}, 300_000);

afterAll(async () => {
  forward?.kill();
  if (reachable) {
    await kubectl(["delete", "namespace", NAMESPACE, "--ignore-not-found", "--wait=false"]);
  }
});

describe("a running application's logs reach object storage", () => {
  let keys: string[] = [];
  let rows: Stored[] = [];

  test("the archive receives the environment's lines", async () => {
    if (!reachable) return;

    // Batched on a one-minute timer, so this waits rather than assuming.
    for (let attempt = 0; attempt < 14; attempt += 1) {
      await Bun.sleep(15_000);
      const found = await archived();
      if (found.rows.some((row) => row.pod === "log-probe")) {
        keys = found.keys;
        rows = found.rows;
        break;
      }
    }

    expect(rows.filter((row) => row.pod === "log-probe").length).toBeGreaterThan(0);
  }, 300_000);

  test("the object is partitioned by environment and date", () => {
    if (!reachable) return;

    expect(keys.length).toBeGreaterThan(0);
    for (const key of keys) {
      // Environment first: retrieving one environment's logs has to be a prefix
      // listing, because that is the boundary an access grant is drawn on.
      expect(key).toMatch(
        new RegExp(`^environment=${ENVIRONMENT}/date=\\d{4}-\\d{2}-\\d{2}/`),
      );
    }
  });

  test("every line is labelled with where it came from", () => {
    if (!reachable) return;

    for (const row of rows.filter((entry) => entry.pod === "log-probe")) {
      expect(row.environmentId).toBe(ENVIRONMENT);
      expect(row.workspaceId).toBe(WORKSPACE);
      expect(row.revisionId).toBe(REVISION);
      expect(row.process).toBe("web");
    }
  });

  test("no secret the application printed is in the archive", () => {
    if (!reachable) return;

    // Against the whole archive, not line by line. A secret that moved to a different
    // line, or survived in a field other than the message, is still a leaked secret.
    const everything = JSON.stringify(rows);

    for (const line of LINES) {
      if (line.secret === undefined) continue;
      expect(everything.includes(line.secret), `${line.secret} survived redaction`).toBe(
        false,
      );
    }
  });

  test("the lines themselves survive, redacted", () => {
    if (!reachable) return;

    const messages = rows
      .filter((row) => row.pod === "log-probe")
      .map((row) => row.message);

    for (const line of LINES) {
      if (line.expect === undefined) {
        // The key body: dropped outright, so it must not appear at all.
        expect(messages).not.toContain(line.print);
        continue;
      }
      expect(messages, `missing: ${line.expect}`).toContain(line.expect);
    }
  });
});
