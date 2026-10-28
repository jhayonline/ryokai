/**
 * Phase 4's milestone: a repository becomes a live URL with no manual steps.
 *
 * All three workers run together — the builder turns a commit into an image, the
 * release step binds it to the environment as a revision, and the controller makes
 * the cluster match. Nothing in this test touches Kubernetes directly; it inserts one
 * queued deployment and then waits for a URL to answer.
 *
 *   deploy/cluster/cluster.sh up
 *   docker compose -f deploy/local/compose.yaml up -d
 *   bun run db:migrate
 *   cargo build --manifest-path workers/Cargo.toml
 *   bun test deploy/cluster/tests/repository-to-url.test.ts
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import { existsSync } from "node:fs";
import { mkdtemp, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import postgres from "postgres";
import { clusterIsReachable, kubectl } from "./kubectl.ts";

const ROOT = resolve(import.meta.dir, "../../..");
const WORKERS = ["forge", "releaser", "conductor"] as const;

const OWNER_URL =
  process.env["DATABASE_URL_OWNER"] ?? "postgresql://ryokai:ryokai@127.0.0.1:55432/ryokai";
const REGION = "accra-1";
const BASE_DOMAIN = "ryokai.test";
const HTTPS_PORT = 9443;

/** A real repository, built with buildpacks, that serves a page. */
const REPOSITORY = "paketo-buildpacks/samples";
const BRANCH = "main";
const ROOT_DIRECTORY = "web-servers/nginx-sample";

const sql = postgres(OWNER_URL, { onnotice: () => {}, transform: postgres.camel });

const suffix = Math.random().toString(36).slice(2, 8);
const ids = {
  workspace: crypto.randomUUID(),
  project: crypto.randomUUID(),
  environment: crypto.randomUUID(),
  deployment: crypto.randomUUID(),
};

let ready = false;
let caPath = "";
const running: ReturnType<typeof Bun.spawn>[] = [];

async function seed(): Promise<void> {
  await sql`
    INSERT INTO workspaces (id, name, slug)
    VALUES (${ids.workspace}, ${`Pipeline ${suffix}`}, ${`pipeline-${suffix}`})
  `;
  await sql`
    INSERT INTO projects (id, workspace_id, name, slug)
    VALUES (${ids.project}, ${ids.workspace}, 'Site', ${`site-${suffix}`})
  `;
  await sql`
    INSERT INTO git_sources
      (project_id, workspace_id, provider, installation_id, repository_id,
       repository_full_name, default_branch)
    VALUES (${ids.project}, ${ids.workspace}, 'github', '0', ${`${Date.now()}`},
            ${REPOSITORY}, ${BRANCH})
  `;
  await sql`
    INSERT INTO environments
      (id, project_id, workspace_id, name, kind, branch, region, root_directory)
    VALUES (${ids.environment}, ${ids.project}, ${ids.workspace}, 'production',
            'production', ${BRANCH}, ${REGION}, ${ROOT_DIRECTORY})
  `;

  // The only input. Everything after this is the platform's own doing.
  await sql`
    INSERT INTO deployments
      (id, workspace_id, environment_id, trigger, source_branch, root_directory)
    VALUES (${ids.deployment}, ${ids.workspace}, ${ids.environment}, 'manual',
            ${BRANCH}, ${ROOT_DIRECTORY})
  `;
}

function startWorkers(): void {
  const shared = {
    ...process.env,
    PATH: `${resolve(ROOT, ".bin")}:${process.env["PATH"] ?? ""}`,
    RYOKAI_REGION: REGION,
    RYOKAI_BASE_DOMAIN: BASE_DOMAIN,
    RYOKAI_POLL_SECONDS: "3",
    RYOKAI_RECONCILE_SECONDS: "4",
    // Deterministic: nothing here has an encrypted bundle, and a fixed key makes a
    // failure reproducible.
    RYOKAI_SECRET_KEY: Buffer.alloc(32, 1).toString("base64"),
    RYOKAI_REGISTRY_API: process.env["RYOKAI_REGISTRY_API"] ?? "http://localhost:5050",
    RUST_LOG: "info",
  };

  const urls: Record<(typeof WORKERS)[number], string> = {
    forge:
      process.env["RYOKAI_FORGE_DATABASE_URL"] ??
      "postgresql://ryokai_forge:ryokai@127.0.0.1:55432/ryokai",
    releaser:
      process.env["RYOKAI_RELEASER_DATABASE_URL"] ??
      "postgresql://ryokai_releaser:ryokai@127.0.0.1:55432/ryokai",
    conductor:
      process.env["RYOKAI_CONDUCTOR_DATABASE_URL"] ??
      "postgresql://ryokai_conductor:ryokai@127.0.0.1:55432/ryokai",
  };

  for (const worker of WORKERS) {
    running.push(
      Bun.spawn([resolve(ROOT, `workers/target/debug/ryokai-${worker}`)], {
        env: {
          ...shared,
          RYOKAI_FORGE_DATABASE_URL: urls.forge,
          RYOKAI_RELEASER_DATABASE_URL: urls.releaser,
          RYOKAI_CONDUCTOR_DATABASE_URL: urls.conductor,
        },
        stdout: "pipe",
        stderr: "pipe",
      }),
    );
  }
}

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

async function get(url: string, host: string): Promise<{ status: number; verified: boolean; body: string }> {
  const proc = Bun.spawn(
    [
      "curl",
      "--silent",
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
  if (code !== 0) return { status: 0, verified: false, body: out };

  const lines = out.trimEnd().split("\n");
  const [status, verify] = (lines.pop() ?? "0 1").split(" ");

  return { status: Number(status), verified: verify === "0", body: lines.join("\n") };
}

async function waitFor<T>(
  description: string,
  attempt: () => Promise<T | null>,
  timeoutMs: number,
): Promise<T> {
  const deadline = Date.now() + timeoutMs;
  while (Date.now() < deadline) {
    const result = await attempt();
    if (result !== null) return result;
    await new Promise((r) => setTimeout(r, 3000));
  }
  throw new Error(`timed out waiting for ${description}`);
}

beforeAll(async () => {
  if (!(await clusterIsReachable())) return;

  for (const worker of WORKERS) {
    if (!existsSync(resolve(ROOT, `workers/target/debug/ryokai-${worker}`))) {
      console.warn(
        `\n  ryokai-${worker} is not built.\n` +
          `  cargo build --manifest-path workers/Cargo.toml\n`,
      );
      return;
    }
  }

  try {
    await sql`SELECT 1`;
  } catch {
    return;
  }

  await seed();
  caPath = await trustAnchor();
  startWorkers();
  ready = true;
}, 300_000);

afterAll(async () => {
  for (const worker of running) worker.kill();

  if (ready) {
    await kubectl([
      "delete",
      "namespace",
      `ryokai-env-${ids.environment}`,
      "--ignore-not-found",
      "--wait=false",
    ]);
    await sql`DELETE FROM workspaces WHERE id = ${ids.workspace}`;
  }
  await sql.end();
}, 180_000);

describe("a queued deployment, with nothing else done to it", () => {
  // The whole phase in one assertion: one row in, one running URL out.
  test("becomes a live revision", async () => {
    if (!ready) return;

    const outcome = await waitFor(
      "the deployment to finish",
      async () => {
        const [row] = await sql<{ status: string; failureReason: string | null }[]>`
          SELECT status, failure_reason FROM deployments WHERE id = ${ids.deployment}
        `;
        return row === undefined || !["live", "failed", "cancelled"].includes(row.status)
          ? null
          : row;
      },
      900_000,
    );

    expect(outcome.failureReason).toBeNull();
    expect(outcome.status).toBe("live");
  }, 960_000);

  test("produced a digest-pinned artifact and revision 1", async () => {
    if (!ready) return;

    const [revision] = await sql<
      { version: number; imageDigest: string; framework: string }[]
    >`
      SELECT r.version, a.image_digest, d.framework::text AS framework
      FROM deployments d
      JOIN revisions r ON r.id = d.revision_id
      JOIN artifacts a ON a.id = d.artifact_id
      WHERE d.id = ${ids.deployment}
    `;

    expect(revision?.version).toBe(1);
    expect(revision?.imageDigest).toMatch(/^sha256:[0-9a-f]{64}$/);
    // Detection ran against the real repository rather than being configured.
    expect(revision?.framework).toBe("static");
  }, 60_000);

  test("left the environment running and recorded its address", async () => {
    if (!ready) return;

    const [environment] = await sql<{ status: string; hostname: string }[]>`
      SELECT status, hostname FROM environments WHERE id = ${ids.environment}
    `;

    expect(environment?.status).toBe("running");
    // Recorded by the controller, so the dashboard cannot advertise an address
    // nothing answers on.
    expect(environment?.hostname).toMatch(
      new RegExp(`^production-site-${suffix}-pipeline-${suffix}-[0-9a-f]{6}\\.${BASE_DOMAIN}$`),
    );
  }, 60_000);

  test("serves over HTTPS on a verified certificate", async () => {
    if (!ready) return;

    const [environment] = await sql<{ hostname: string }[]>`
      SELECT hostname FROM environments WHERE id = ${ids.environment}
    `;
    const host = environment?.hostname ?? "";
    expect(host).not.toBe("");

    const response = await waitFor(
      "the url to answer",
      async () => {
        const attempt = await get(`https://${host}:${HTTPS_PORT}/`, host);
        return attempt.status === 200 ? attempt : null;
      },
      240_000,
    );

    expect(response.status).toBe(200);
    // Verified, not waved through: a 200 over an unchecked connection proves nothing
    // about the certificate.
    expect(response.verified).toBe(true);
    // The sample's own page, not a default or an error page: proof that what is
    // serving is the repository that was built rather than the ingress apologising.
    expect(response.body).toContain("Powered By Paketo Buildpacks");
  }, 300_000);

  test("told the story in the deployment log", async () => {
    if (!ready) return;

    const lines = await sql<{ message: string }[]>`
      SELECT message FROM deployment_log_lines
      WHERE deployment_id = ${ids.deployment} AND stream = 'platform'
      ORDER BY sequence
    `;

    const story = lines.map((line) => line.message).join("\n");

    // Each stage says something, because a developer watching a deploy should be
    // able to tell what it is doing without reading a buildpack's output.
    expect(story).toContain(REPOSITORY);
    expect(story).toContain("Static site detected");
    expect(story).toContain("Published sha256:");
    expect(story).toContain("Released as revision 1");
    expect(story).toContain("Revision 1 is serving");
  }, 60_000);
});
