/**
 * Phase 2's milestone, as a test: a revision inserted into Postgres becomes a
 * TLS-terminated URL, and removing it takes everything away again.
 *
 * Nothing here goes through the API or the dashboard — neither exists for this path
 * yet. The point is that the database is authoritative and the controller is the only
 * thing that touches the cluster, so a row is the whole input.
 *
 *   deploy/cluster/cluster.sh up
 *   docker compose -f deploy/local/compose.yaml up -d
 *   bun run db:migrate
 *   cargo build --manifest-path workers/Cargo.toml -p ryokai-conductor
 *   bun test deploy/cluster/tests/revision-to-url.test.ts
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync } from "node:fs";
import { mkdtemp, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import postgres from "postgres";
import { clusterIsReachable, kubectl } from "./kubectl.ts";

const ROOT = resolve(import.meta.dir, "../../..");
const CONDUCTOR = resolve(ROOT, "workers/target/debug/ryokai-conductor");

const OWNER_URL =
  process.env["DATABASE_URL_OWNER"] ?? "postgresql://ryokai:ryokai@127.0.0.1:55432/ryokai";
const CONDUCTOR_URL =
  process.env["RYOKAI_CONDUCTOR_DATABASE_URL"] ??
  "postgresql://ryokai_conductor:ryokai@127.0.0.1:55432/ryokai";

const REGION = "accra-1";
const BASE_DOMAIN = "ryokai.test";
/** Where the cluster's ingress is published on the host; see deploy/cluster/k3d.yaml. */
const HTTPS_PORT = 9443;

/**
 * Digest-pinned, non-root, and listening on 8080.
 *
 * All three matter. The schema refuses an image reference that is not digest-pinned;
 * the namespace enforces restricted Pod Security, which rejects an image that runs as
 * root; and the platform injects PORT=8080 and points the Service there.
 */
const IMAGE_DIGEST = "sha256:0c79d56aee561a1d81c63f00eee5fb5fe29279560cdc55e91425133104c7fbe6";
const IMAGE = `nginxinc/nginx-unprivileged@${IMAGE_DIGEST}`;

// camelCase results, matching how the application's own client is configured, so a
// column read here is spelled the way the rest of the codebase spells it.
const sql = postgres(OWNER_URL, { onnotice: () => {}, transform: postgres.camel });

const ids = {
  workspace: crypto.randomUUID(),
  project: crypto.randomUUID(),
  environment: crypto.randomUUID(),
  artifact: crypto.randomUUID(),
  profile: crypto.randomUUID(),
  revision: crypto.randomUUID(),
};

const suffix = Math.random().toString(36).slice(2, 8);
const namespace = `ryokai-env-${ids.environment}`;

let ready = false;
let conductor: ReturnType<typeof Bun.spawn> | null = null;
let caPath = "";
let hostname = "";

async function seed(): Promise<void> {
  await sql`
    INSERT INTO workspaces (id, name, slug)
    VALUES (${ids.workspace}, ${`Accept ${suffix}`}, ${`accept-${suffix}`})
  `;
  await sql`
    INSERT INTO projects (id, workspace_id, name, slug)
    VALUES (${ids.project}, ${ids.workspace}, 'Landing', ${`landing-${suffix}`})
  `;
  await sql`
    INSERT INTO environments (id, project_id, workspace_id, name, kind, branch, region)
    VALUES (${ids.environment}, ${ids.project}, ${ids.workspace},
            'production', 'production', 'main', ${REGION})
  `;
  await sql`
    INSERT INTO artifacts (id, workspace_id, project_id, image_ref, image_digest)
    VALUES (${ids.artifact}, ${ids.workspace}, ${ids.project}, ${IMAGE}, ${IMAGE_DIGEST})
  `;
  await sql`
    INSERT INTO runtime_profiles (id, workspace_id, health_check_path)
    VALUES (${ids.profile}, ${ids.workspace}, '/')
  `;
  await sql`
    INSERT INTO process_specs
      (workspace_id, runtime_profile_id, process_type, size, replica_floor, replica_ceiling)
    VALUES (${ids.workspace}, ${ids.profile}, 'web', 'nano', 1, 2)
  `;
  await sql`
    INSERT INTO revisions
      (id, workspace_id, environment_id, artifact_id, runtime_profile_id, version)
    VALUES (${ids.revision}, ${ids.workspace}, ${ids.environment},
            ${ids.artifact}, ${ids.profile}, 1)
  `;

  // The one write that makes any of it live. Everything above is inert until an
  // environment points at a revision.
  await sql`
    UPDATE environments SET active_revision_id = ${ids.revision} WHERE id = ${ids.environment}
  `;
}

/** The local CA, so HTTPS is verified rather than waved through with -k. */
async function trustAnchor(): Promise<string> {
  const result = await kubectl([
    "-n",
    "cert-manager",
    "get",
    "secret",
    "ryokai-local-ca",
    "-o",
    "jsonpath={.data.ca\\.crt}",
  ]);

  const directory = await mkdtemp(join(tmpdir(), "ryokai-ca-"));
  const path = join(directory, "ca.crt");
  await writeFile(path, Buffer.from(result.stdout, "base64"));
  return path;
}

interface Fetched {
  status: number;
  body: string;
  verified: boolean;
}

async function get(url: string, host: string): Promise<Fetched> {
  const proc = Bun.spawn(
    [
      "curl",
      "--silent",
      "--show-error",
      "--max-time",
      "10",
      "--resolve",
      `${host}:${HTTPS_PORT}:127.0.0.1`,
      "--cacert",
      caPath,
      "--write-out",
      "\n%{http_code} %{ssl_verify_result}",
      url,
    ],
    { stdout: "pipe", stderr: "pipe" },
  );

  const [out, code] = await Promise.all([new Response(proc.stdout).text(), proc.exited]);
  if (code !== 0) return { status: 0, body: out, verified: false };

  const lines = out.trimEnd().split("\n");
  const [status, verify] = (lines.pop() ?? "0 1").split(" ");

  return {
    status: Number(status),
    body: lines.join("\n"),
    // 0 means curl validated the chain against the CA above. Anything else means it
    // did not, and a 200 over an unverified connection proves nothing about TLS.
    verified: verify === "0",
  };
}

async function waitUntil(
  description: string,
  condition: () => Promise<boolean>,
  timeoutMs = 120_000,
): Promise<void> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    if (await condition()) return;
    await new Promise((r) => setTimeout(r, 2000));
  }
  throw new Error(`timed out waiting for ${description}`);
}

beforeAll(async () => {
  if (!(await clusterIsReachable())) return;
  if (!existsSync(CONDUCTOR)) {
    console.warn(
      `\n  conductor binary not found at ${CONDUCTOR}\n` +
        `  build it first: cargo build --manifest-path workers/Cargo.toml -p ryokai-conductor\n`,
    );
    return;
  }

  try {
    await sql`SELECT 1`;
  } catch {
    return;
  }

  await seed();
  caPath = await trustAnchor();

  conductor = Bun.spawn([CONDUCTOR], {
    env: {
      ...process.env,
      RYOKAI_CONDUCTOR_DATABASE_URL: CONDUCTOR_URL,
      // Deterministic rather than random: nothing in this test has an encrypted
      // bundle, and a fixed key makes a failure reproducible.
      RYOKAI_SECRET_KEY: Buffer.alloc(32, 1).toString("base64"),
      RYOKAI_REGION: REGION,
      RYOKAI_BASE_DOMAIN: BASE_DOMAIN,
      RYOKAI_RECONCILE_SECONDS: "3",
      RUST_LOG: "ryokai_conductor=info",
    },
    stdout: "pipe",
    stderr: "pipe",
  });

  ready = true;
}, 180_000);

afterAll(async () => {
  conductor?.kill();
  if (ready) {
    await kubectl(["delete", "namespace", namespace, "--ignore-not-found", "--wait=false"]);
    await sql`DELETE FROM workspaces WHERE id = ${ids.workspace}`;
  }
  await sql.end();
}, 120_000);

describe("a revision inserted into Postgres", () => {
  test("becomes a namespace the controller owns", async () => {
    if (!ready) return;

    await waitUntil("the namespace to exist", async () => {
      const result = await kubectl(["get", "namespace", namespace]);
      return result.code === 0;
    });

    const labels = await kubectl([
      "get",
      "namespace",
      namespace,
      "-o",
      "jsonpath={.metadata.labels}",
    ]);

    expect(labels.stdout).toContain('"app.kubernetes.io/managed-by":"ryokai-conductor"');
    // Pod Security at its strictest, which is also why the test image has to be a
    // non-root one.
    expect(labels.stdout).toContain('"pod-security.kubernetes.io/enforce":"restricted"');
  }, 180_000);

  test("gets a quota, container limits and five network policies", async () => {
    if (!ready) return;

    const quota = await kubectl(["-n", namespace, "get", "resourcequota", "environment"]);
    expect(quota.code).toBe(0);

    const limits = await kubectl(["-n", namespace, "get", "limitrange", "container-defaults"]);
    expect(limits.code).toBe(0);

    const policies = await kubectl([
      "-n",
      namespace,
      "get",
      "networkpolicy",
      "-o",
      "jsonpath={.items[*].metadata.name}",
    ]);

    for (const name of [
      "default-deny",
      "allow-ingress-controller",
      "allow-dns",
      // Written for every environment, with or without a database. It opens a
      // socket, not a door: the data namespace denies all ingress until the steward
      // admits one environment for one datastore.
      "allow-datastores",
      "allow-internet",
    ]) {
      expect(policies.stdout).toContain(name);
    }
  }, 60_000);

  test("runs its pod on the tenant node, never the control plane", async () => {
    if (!ready) return;

    await waitUntil("a pod to be scheduled", async () => {
      const result = await kubectl([
        "-n",
        namespace,
        "get",
        "pods",
        "-o",
        "jsonpath={.items[0].spec.nodeName}",
      ]);
      return result.code === 0 && result.stdout.trim() !== "";
    });

    const node = await kubectl([
      "-n",
      namespace,
      "get",
      "pods",
      "-o",
      "jsonpath={.items[0].spec.nodeName}",
    ]);

    // ARCHITECTURE §9: a customer's runaway process must not be able to starve the
    // API server.
    expect(node.stdout.trim()).toBe("k3d-ryokai-agent-0");
  }, 180_000);

  test("serves over HTTPS on a verified certificate", async () => {
    if (!ready) return;

    const ingress = await kubectl([
      "-n",
      namespace,
      "get",
      "ingress",
      "web",
      "-o",
      "jsonpath={.spec.rules[0].host}",
    ]);
    hostname = ingress.stdout.trim();

    // Asserted structurally rather than against a fixed string: the parts are
    // truncated and a digest is appended, and the properties that matter are that it
    // is readable, that it fits one DNS label, and that the digest is there to keep
    // two environments apart.
    const [label, ...domain] = hostname.split(".");
    expect(domain.join(".")).toBe(BASE_DOMAIN);
    expect(label).toBeDefined();
    expect(label?.length).toBeLessThanOrEqual(63);
    expect(label).toMatch(/^[a-z0-9][a-z0-9-]*[a-z0-9]$/);
    expect(label?.startsWith("production-landing-")).toBe(true);
    expect(label?.split("-").pop()).toMatch(/^[0-9a-f]{6}$/);

    let response: Fetched = { status: 0, body: "", verified: false };
    await waitUntil("the URL to serve", async () => {
      response = await get(`https://${hostname}:${HTTPS_PORT}/`, hostname);
      return response.status === 200;
    });

    expect(response.status).toBe(200);
    expect(response.verified).toBe(true);
    expect(response.body).toContain("nginx");
  }, 240_000);

  test("is reported back as running, with its pod recorded", async () => {
    if (!ready) return;

    await waitUntil("the environment to report running", async () => {
      const [row] = await sql<{ status: string }[]>`
        SELECT status FROM environments WHERE id = ${ids.environment}
      `;
      return row?.status === "running";
    });

    const [replica] = await sql<
      { phase: string; processType: string; podUid: string; nodeName: string }[]
    >`
      SELECT phase, process_type, pod_uid, node_name FROM replicas
      WHERE environment_id = ${ids.environment} AND stopped_at IS NULL
    `;

    expect(replica?.phase).toBe("ready");
    expect(replica?.processType).toBe("web");
    // Keyed on the Kubernetes UID, not the pod name.
    expect(replica?.podUid).toMatch(/^[0-9a-f-]{36}$/);
  }, 240_000);
});

describe("removing the environment", () => {
  test("takes the namespace away and closes out its replicas", async () => {
    if (!ready) return;

    await sql`UPDATE environments SET deleted_at = now() WHERE id = ${ids.environment}`;

    await waitUntil(
      "the namespace to be removed",
      async () => {
        const result = await kubectl(["get", "namespace", namespace]);
        return result.code !== 0;
      },
      180_000,
    );

    const [replica] = await sql<{ phase: string; stopped: boolean }[]>`
      SELECT phase, stopped_at IS NOT NULL AS stopped FROM replicas
      WHERE environment_id = ${ids.environment}
    `;

    // Left open, this row would keep accruing usage for something that stopped
    // running — the direction of billing error a customer notices.
    expect(replica?.phase).toBe("stopped");
    expect(replica?.stopped).toBe(true);
  }, 240_000);
});
