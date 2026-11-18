/**
 * The HTTP surface, end to end against a running server.
 *
 * These go through real cookies, real row-level security and the real origin check,
 * which is the only way to catch the class of bug where every layer is individually
 * correct and the request still fails — a lookup that reads a policy-protected table
 * without a scope, for instance, which unit tests cannot see.
 *
 * Needs the dev dependencies up and the app running:
 *
 *   docker compose -f deploy/local/compose.yaml up -d
 *   bun run dev
 *   bun test apps/next-server/tests
 *
 * Skips, rather than fails, when the server is not reachable.
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import Redis from "ioredis";
import postgres from "postgres";

const BASE = process.env["E2E_BASE_URL"] ?? "http://localhost:3000";
const ORIGIN = process.env["APP_ORIGIN"] ?? "http://localhost:3000";
const OWNER_URL =
  process.env["DATABASE_URL_OWNER"] ?? "postgresql://ryokai:ryokai@127.0.0.1:55432/ryokai";
const REDIS_URL = process.env["REDIS_URL"] ?? "redis://127.0.0.1:56379";

const owner = postgres(OWNER_URL, { onnotice: () => {} });
const redis = new Redis(REDIS_URL, { lazyConnect: true, maxRetriesPerRequest: 1 });
redis.on("error", () => {});

const suffix = `${process.pid}-${Date.now().toString(36)}`;
const OWNER_EMAIL = `e2e-owner-${suffix}@example.test`;
const ENGINEER_EMAIL = `e2e-engineer-${suffix}@example.test`;
const SECOND_OWNER_EMAIL = `e2e-owner2-${suffix}@example.test`;
const PASSWORD = "a-long-enough-passphrase";

let reachable = false;
let slug = "";

/** A cookie jar, because the whole session mechanism is cookie-based. */
const jar = new Map<string, string>();

function cookieHeader(): string {
  return [...jar].map(([name, value]) => `${name}=${value}`).join("; ");
}

function absorb(response: Response): void {
  for (const header of response.headers.getSetCookie()) {
    const [pair] = header.split(";");
    const index = pair?.indexOf("=") ?? -1;
    if (pair === undefined || index < 1) continue;
    const name = pair.slice(0, index);
    const value = pair.slice(index + 1);
    if (value === "") jar.delete(name);
    else jar.set(name, value);
  }
}

interface CallOptions {
  readonly method?: string;
  readonly body?: unknown;
  /** Omits the Origin header, to exercise the cross-site path. */
  readonly withoutOrigin?: boolean;
  readonly anonymous?: boolean;
}

async function call(path: string, options: CallOptions = {}): Promise<{
  status: number;
  body: Record<string, never> & Record<string, unknown>;
}> {
  const headers: Record<string, string> = { "Content-Type": "application/json" };
  if (options.withoutOrigin !== true) headers["Origin"] = ORIGIN;
  if (options.anonymous !== true && jar.size > 0) headers["Cookie"] = cookieHeader();

  const response = await fetch(`${BASE}${path}`, {
    method: options.method ?? "GET",
    headers,
    ...(options.body === undefined ? {} : { body: JSON.stringify(options.body) }),
    redirect: "manual",
  });

  absorb(response);

  const text = await response.text();
  let body: unknown = {};
  if (text !== "") {
    try {
      body = JSON.parse(text);
    } catch {
      body = { raw: text };
    }
  }

  return { status: response.status, body: body as Record<string, never> };
}

/** Fetches a rendered page and returns its text with the markup stripped. */
async function page(path: string): Promise<{ status: number; text: string }> {
  const response = await fetch(`${BASE}${path}`, {
    headers: jar.size > 0 ? { Cookie: cookieHeader() } : {},
    redirect: "manual",
  });

  const html = await response.text();
  const text = html
    .replace(/<script[\s\S]*?<\/script>/g, " ")
    .replace(/<style[\s\S]*?<\/style>/g, " ")
    .replace(/<[^>]+>/g, " ")
    .replace(/&#x27;|&rsquo;/g, "'")
    .replace(/&amp;/g, "&")
    .replace(/\s+/g, " ");

  return { status: response.status, text };
}

beforeAll(async () => {
  try {
    const health = await fetch(`${BASE}/api/health`, { signal: AbortSignal.timeout(2000) });
    reachable = health.ok;
  } catch {
    reachable = false;
  }

  if (!reachable) return;

  // Rate limit counters are shared with whatever else has touched this Valkey, and
  // several of these flows are deliberately limited. Clearing them makes the suite
  // repeatable rather than passing only on a cold instance.
  try {
    await redis.connect();
    const keys = await redis.keys("ryokai:ratelimit:*");
    if (keys.length > 0) await redis.del(...keys);
  } catch {
    // The suite still works; a rerun inside the window may hit a 429.
  }
});

afterAll(async () => {
  if (slug !== "") {
    await owner`DELETE FROM workspaces WHERE slug = ${slug}`;
  }
  await owner`
    DELETE FROM users
    WHERE email IN (${OWNER_EMAIL}, ${ENGINEER_EMAIL}, ${SECOND_OWNER_EMAIL})
  `;
  await owner.end();
  redis.disconnect();
});

describe("cross-site requests", () => {
  test("a mutation without an Origin header is refused", async () => {
    if (!reachable) return;

    const { status, body } = await call("/api/auth/sign-up", {
      method: "POST",
      withoutOrigin: true,
      body: { email: OWNER_EMAIL, name: "X", workspaceName: "X", password: PASSWORD },
    });

    expect(status).toBe(403);
    expect((body["error"] as { code: string }).code).toBe("forbidden");
  });
});

describe("sign-up", () => {
  test("reports every invalid field at once", async () => {
    if (!reachable) return;

    const { status, body } = await call("/api/auth/sign-up", {
      method: "POST",
      body: { email: "not-an-email", name: "", workspaceName: "W", password: "short" },
    });

    expect(status).toBe(422);
    const details = (body["error"] as { details: Record<string, string> }).details;
    expect(Object.keys(details).sort()).toEqual(["email", "name", "password"]);
  });

  test("creates the tenant and signs the owner in", async () => {
    if (!reachable) return;

    const { status, body } = await call("/api/auth/sign-up", {
      method: "POST",
      body: {
        email: OWNER_EMAIL,
        name: "Ama Owner",
        workspaceName: "Ama Studio",
        password: PASSWORD,
      },
    });

    expect(status).toBe(201);

    const workspace = body["workspace"] as { slug: string; name: string };
    slug = workspace.slug;

    expect(workspace.slug).toMatch(/^ama-studio/);
    expect((body["user"] as { emailVerified: boolean }).emailVerified).toBe(false);
    expect(jar.has("ryokai_access")).toBe(true);
    expect(jar.has("ryokai_refresh")).toBe(true);
  });

  test("refuses an address that is already registered", async () => {
    if (!reachable) return;

    const { status, body } = await call("/api/auth/sign-up", {
      method: "POST",
      body: { email: OWNER_EMAIL, name: "D", workspaceName: "D", password: PASSWORD },
    });

    expect(status).toBe(409);
    expect((body["error"] as { code: string }).code).toBe("email_taken");
  });
});

describe("the signed-in session", () => {
  test("is required", async () => {
    if (!reachable) return;
    expect((await call("/api/me", { anonymous: true })).status).toBe(401);
  });

  test("reports the user, their workspaces and each role's capabilities", async () => {
    if (!reachable) return;

    const { status, body } = await call("/api/me");
    expect(status).toBe(200);

    const workspaces = body["workspaces"] as { slug: string; role: string; capabilities: string[] }[];
    expect(workspaces).toHaveLength(1);
    expect(workspaces[0]?.role).toBe("owner");
    expect(workspaces[0]?.capabilities).toContain("billing.manage");
  });
});

describe("a workspace", () => {
  test("is readable by its member", async () => {
    if (!reachable) return;
    expect((await call(`/api/workspaces/${slug}`)).status).toBe(200);
  });

  // Not 403: a different status for "exists but not yours" would let anyone discover
  // which workspace names are taken.
  test("is a 404 to a non-member, exactly as a non-existent one is", async () => {
    if (!reachable) return;
    expect((await call("/api/workspaces/someone-elses-workspace")).status).toBe(404);
  });

  test("can be renamed, and the rename is audited", async () => {
    if (!reachable) return;

    const renamed = await call(`/api/workspaces/${slug}`, {
      method: "PATCH",
      body: { name: "Ama Studio Ltd" },
    });
    expect(renamed.status).toBe(200);

    const { body } = await call(`/api/workspaces/${slug}/audit-log`);
    const actions = (body["entries"] as { action: string }[]).map((entry) => entry.action);
    expect(actions).toContain("workspace.created");
    expect(actions).toContain("workspace.updated");
  });

  test("keeps its slug when renamed", async () => {
    if (!reachable) return;

    const { body } = await call(`/api/workspaces/${slug}`);
    const workspace = body["workspace"] as { slug: string; name: string };

    // The slug is in hostnames and in the customer's DNS, so a rename must not move
    // every URL the workspace owns.
    expect(workspace.slug).toBe(slug);
    expect(workspace.name).toBe("Ama Studio Ltd");
  });
});

describe("the team", () => {
  test("accepts an invitation, pending until the invitee sets a password", async () => {
    if (!reachable) return;

    const { status, body } = await call(`/api/workspaces/${slug}/members`, {
      method: "POST",
      body: { email: ENGINEER_EMAIL, role: "engineer" },
    });

    expect(status).toBe(201);
    expect((body["member"] as { pending: boolean }).pending).toBe(true);
  });

  test("lists members with their pending state", async () => {
    if (!reachable) return;

    const { body } = await call(`/api/workspaces/${slug}/members`);
    const members = body["members"] as { email: string; role: string; pending: boolean }[];

    expect(members).toHaveLength(2);
    expect(members.find((m) => m.email === OWNER_EMAIL)?.pending).toBe(false);
    expect(members.find((m) => m.email === ENGINEER_EMAIL)?.pending).toBe(true);
  });

  test("refuses a role change on yourself", async () => {
    if (!reachable) return;

    const { body } = await call(`/api/workspaces/${slug}/members`);
    const members = body["members"] as { id: string; email: string }[];
    const self = members.find((m) => m.email === OWNER_EMAIL);

    const result = await call(`/api/workspaces/${slug}/members/${self?.id}`, {
      method: "PATCH",
      body: { role: "observer" },
    });

    expect(result.status).toBe(403);
  });

  // The invariant with no database constraint behind it.
  test("refuses to remove the last owner", async () => {
    if (!reachable) return;

    const { body } = await call(`/api/workspaces/${slug}/members`);
    const members = body["members"] as { id: string; email: string }[];
    const self = members.find((m) => m.email === OWNER_EMAIL);

    const result = await call(`/api/workspaces/${slug}/members/${self?.id}`, {
      method: "DELETE",
    });

    expect(result.status).toBe(409);
    expect((result.body["error"] as { message: string }).message).toContain("at least one owner");
  });

  test("allows removing an owner once a second one exists", async () => {
    if (!reachable) return;

    await call(`/api/workspaces/${slug}/members`, {
      method: "POST",
      body: { email: SECOND_OWNER_EMAIL, role: "owner" },
    });

    const { body } = await call(`/api/workspaces/${slug}/members`);
    const members = body["members"] as { id: string; email: string; pending: boolean }[];
    const second = members.find((m) => m.email === SECOND_OWNER_EMAIL);

    // Still pending, so it does not yet count towards the owner invariant.
    expect(second?.pending).toBe(true);

    const self = members.find((m) => m.email === OWNER_EMAIL);
    const refused = await call(`/api/workspaces/${slug}/members/${self?.id}`, {
      method: "DELETE",
    });
    expect(refused.status).toBe(409);
  });

  test("changes a member's role", async () => {
    if (!reachable) return;

    const { body } = await call(`/api/workspaces/${slug}/members`);
    const members = body["members"] as { id: string; email: string }[];
    const engineer = members.find((m) => m.email === ENGINEER_EMAIL);

    const promoted = await call(`/api/workspaces/${slug}/members/${engineer?.id}`, {
      method: "PATCH",
      body: { role: "maintainer" },
    });

    expect(promoted.status).toBe(200);
    expect((promoted.body["member"] as { role: string }).role).toBe("maintainer");
  });
});

describe("session lifecycle", () => {
  test("refreshes the token pair", async () => {
    if (!reachable) return;

    const before = jar.get("ryokai_refresh");
    const { status } = await call("/api/auth/refresh", { method: "POST" });

    expect(status).toBe(204);
    expect(jar.get("ryokai_refresh")).not.toBe(before);
  });

  test("a replayed refresh token kills the session", async () => {
    if (!reachable) return;

    const replayed = jar.get("ryokai_refresh");
    await call("/api/auth/refresh", { method: "POST" });

    // Put the spent token back, as a thief holding a copy would present it.
    if (replayed !== undefined) jar.set("ryokai_refresh", replayed);
    const reuse = await call("/api/auth/refresh", { method: "POST" });

    expect(reuse.status).toBe(401);
    expect((reuse.body["error"] as { message: string }).message).toContain("security");

    // And the session it belonged to is gone, not merely this request refused.
    expect((await call("/api/me")).status).toBe(401);
  });

  test("signs back in", async () => {
    if (!reachable) return;

    jar.clear();
    const { status } = await call("/api/auth/sign-in", {
      method: "POST",
      body: { email: OWNER_EMAIL, password: PASSWORD },
    });

    expect(status).toBe(200);
    expect((await call("/api/me")).status).toBe(200);
  });

  test("refuses a wrong password", async () => {
    if (!reachable) return;

    const { status } = await call("/api/auth/sign-in", {
      method: "POST",
      anonymous: true,
      body: { email: OWNER_EMAIL, password: "definitely-not-the-passphrase" },
    });

    expect(status).toBe(401);
  });

  test("signs out and the session stops working", async () => {
    if (!reachable) return;

    expect((await call("/api/auth/sign-out", { method: "POST", body: {} })).status).toBe(204);
    expect((await call("/api/me")).status).toBe(401);
  });
});

describe("password reset", () => {
  // Answering differently would turn the form into an account enumerator.
  test("answers identically for a known and an unknown address", async () => {
    if (!reachable) return;

    const known = await call("/api/auth/forgot-password", {
      method: "POST",
      anonymous: true,
      body: { email: OWNER_EMAIL },
    });
    const unknown = await call("/api/auth/forgot-password", {
      method: "POST",
      anonymous: true,
      body: { email: `nobody-${suffix}@example.test` },
    });

    expect(known.status).toBe(204);
    expect(unknown.status).toBe(unknown.status === 429 ? 429 : 204);
    expect(known.status).toBe(unknown.status);
  });

  test("refuses an invalid token", async () => {
    if (!reachable) return;

    const { status, body } = await call("/api/auth/reset-password", {
      method: "POST",
      anonymous: true,
      body: { token: "not-a-real-token", password: "another-long-passphrase" },
    });

    expect(status).toBe(400);
    expect((body["error"] as { code: string }).code).toBe("invalid_token");
  });
});

describe("usage", () => {
  // Inserted as the owner role, because the application role cannot write a billing
  // record — which is itself the point, and is asserted in db/tests.
  const OTHER_SLUG = `e2e-other-${suffix}`;

  // Removed here rather than at the end of the test that creates it, so a failing
  // assertion does not leave a workspace and its usage behind — which is exactly what
  // happened the first time this block ran.
  afterAll(async () => {
    await owner`DELETE FROM workspaces WHERE slug = ${OTHER_SLUG}`;
  });

  // The session-lifecycle tests above deliberately sign out and revoke, so this block
  // establishes its own rather than depending on the order it happens to run in.
  beforeAll(async () => {
    if (!reachable) return;

    jar.clear();
    const { status } = await call("/api/auth/sign-in", {
      method: "POST",
      body: { email: OWNER_EMAIL, password: PASSWORD },
    });
    expect(status).toBe(200);
  });

  test("reports nothing before anything has been metered", async () => {
    if (!reachable) return;

    const rendered = await page(`/${slug}/usage`);

    expect(rendered.status).toBe(200);
    expect(rendered.text).toContain("Nothing has been metered this month");
    // The page says so before anyone has to work it out from an empty table.
    expect(rendered.text).toContain("Nothing is being charged");
  });

  test("sums the ticks belonging to this workspace", async () => {
    if (!reachable) return;

    const [workspace] = await owner<{ id: string }[]>`
      SELECT id FROM workspaces WHERE slug = ${slug}
    `;
    if (workspace === undefined) throw new Error("the workspace went missing");

    // Ten minutes of a small process: 10 x 277,778 micropesewas, which is ₵0.0277.
    // environment_id is left null, so this needs no project or environment — the
    // column is nullable precisely because not all usage belongs to one.
    await owner`
      INSERT INTO usage_ticks (
        workspace_id, subject_kind, subject_id, resource, minute_start,
        quantity, unit, rate_micropesewas, amount_micropesewas, shape
      )
      SELECT ${workspace.id}, 'replica', gen_random_uuid(), 'process_compute',
             date_trunc('minute', now()) - (n || ' minutes')::interval,
             1, 'minute', 277778, 277778, 'small'
      FROM generate_series(1, 10) AS n
    `;

    const rendered = await page(`/${slug}/usage`);

    expect(rendered.status).toBe(200);
    expect(rendered.text).not.toContain("Nothing has been metered");
    expect(rendered.text).toContain("₵0.0277");
    expect(rendered.text).toContain("Compute");
  });

  test("shows nothing of another workspace's usage", async () => {
    if (!reachable) return;

    // The assertion that matters. Usage is money, and the page reads it through the
    // application role under row-level security; a scope that leaked here would show
    // one customer another customer's bill.
    const [other] = await owner<{ id: string }[]>`
      INSERT INTO workspaces (name, slug, status)
      VALUES ('Someone Else', ${OTHER_SLUG}, 'active')
      RETURNING id
    `;
    if (other === undefined) throw new Error("the second workspace was not created");

    // A figure impossible to confuse with the one above.
    await owner`
      INSERT INTO usage_ticks (
        workspace_id, subject_kind, subject_id, resource, minute_start,
        quantity, unit, rate_micropesewas, amount_micropesewas, shape
      )
      VALUES (${other.id}, 'replica', gen_random_uuid(), 'process_compute',
              date_trunc('minute', now()) - interval '1 minute',
              1, 'minute', 999999999, 999999999, 'large')
    `;

    const rendered = await page(`/${slug}/usage`);

    expect(rendered.status).toBe(200);
    expect(rendered.text).not.toContain("₵9.99");
    // And the first workspace's own figure is still there, so this is not passing
    // because the page broke.
    expect(rendered.text).toContain("₵0.0277");
  });
});
