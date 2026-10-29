/**
 * The signature check is the entire security model of the webhook endpoint: a public
 * URL that starts builds and changes installation records. An unverified handler is a
 * way for anyone to spend a customer's build minutes, and in a prepaid billing
 * system, their money.
 */

import { describe, expect, test } from "bun:test";
import { createHmac } from "node:crypto";

const SECRET = "a-webhook-secret";
process.env["GITHUB_WEBHOOK_SECRET"] = SECRET;
process.env["GITHUB_APP_ID"] = "123456";
process.env["GITHUB_APP_SLUG"] = "ryokai";
// A real PEM is not needed here; githubConfig only checks it looks like one.
process.env["GITHUB_APP_PRIVATE_KEY"] = Buffer.from(
  "-----BEGIN PRIVATE KEY-----\nnot-a-real-key\n-----END PRIVATE KEY-----\n",
).toString("base64");

const { signatureIsValid, parse, isEmptyCommit } = await import("./webhook.ts");

const sign = (body: string, secret = SECRET): string =>
  `sha256=${createHmac("sha256", secret).update(body, "utf8").digest("hex")}`;

describe("signature verification", () => {
  const body = JSON.stringify({ ref: "refs/heads/main" });

  test("accepts a correctly signed body", () => {
    expect(signatureIsValid(body, sign(body))).toBe(true);
  });

  test("rejects a body signed with another secret", () => {
    expect(signatureIsValid(body, sign(body, "someone-elses-secret"))).toBe(false);
  });

  test("rejects a body that was changed after signing", () => {
    const signature = sign(body);
    expect(signatureIsValid(`${body} `, signature)).toBe(false);
  });

  test("rejects a missing signature", () => {
    expect(signatureIsValid(body, null)).toBe(false);
    expect(signatureIsValid(body, "")).toBe(false);
  });

  test("rejects a signature in another algorithm", () => {
    // sha1 signatures are still sent by GitHub for compatibility and are not accepted.
    const sha1 = createHmac("sha1", SECRET).update(body, "utf8").digest("hex");
    expect(signatureIsValid(body, `sha1=${sha1}`)).toBe(false);
  });

  // A length mismatch makes timingSafeEqual throw, which would be a 500 for what is
  // simply an invalid signature — and a 500 teaches GitHub to retry it.
  test("rejects a truncated signature without throwing", () => {
    const signature = sign(body);
    expect(() => signatureIsValid(body, signature.slice(0, 20))).not.toThrow();
    expect(signatureIsValid(body, signature.slice(0, 20))).toBe(false);
  });

  test("rejects a malformed header without throwing", () => {
    for (const header of ["sha256=", "sha256", "=abc", "sha256=zzzz", "garbage"]) {
      expect(() => signatureIsValid(body, header)).not.toThrow();
      expect(signatureIsValid(body, header)).toBe(false);
    }
  });
});

describe("push events", () => {
  const push = (overrides: Record<string, unknown> = {}) =>
    parse("push", {
      ref: "refs/heads/main",
      after: "a".repeat(40),
      deleted: false,
      installation: { id: 42 },
      repository: { id: 7, full_name: "ama/checkout" },
      head_commit: { id: "a".repeat(40), message: "Fix the total\n\nlong body here" },
      ...overrides,
    });

  test("carry the branch, commit and installation", () => {
    const event = push();
    if (event.kind !== "push") throw new Error("expected a push");

    expect(event.branch).toBe("main");
    expect(event.installationId).toBe("42");
    expect(event.repositoryId).toBe("7");
    expect(event.fullName).toBe("ama/checkout");
    // The subject only: a commit body can be paragraphs and this goes in a list.
    expect(event.message).toBe("Fix the total");
  });

  test("a tag is not a branch", () => {
    const event = push({ ref: "refs/tags/v1.2.0" });
    if (event.kind !== "push") throw new Error("expected a push");

    // Deploying on a tag push would be a surprise to anyone who tags a release.
    expect(event.branch).toBe("");
  });

  test("a deleted branch is marked as such", () => {
    const event = push({ deleted: true, after: "0".repeat(40), head_commit: null });
    if (event.kind !== "push") throw new Error("expected a push");

    expect(event.deleted).toBe(true);
    expect(isEmptyCommit(event.commit)).toBe(true);
  });
});

describe("installation events", () => {
  test("carry the account and the action", () => {
    const event = parse("installation", {
      action: "deleted",
      installation: { id: 42, account: { login: "ama-studio", type: "Organization" } },
    });

    if (event.kind !== "installation") throw new Error("expected an installation event");
    expect(event.action).toBe("deleted");
    expect(event.accountLogin).toBe("ama-studio");
    expect(event.accountType).toBe("Organization");
  });
});

describe("unrecognised events", () => {
  // GitHub sends everything an app subscribes to and adds event types over time. A
  // 500 on one we do not handle teaches GitHub to retry it, forever.
  test("are ignored rather than failed", () => {
    expect(parse("star", { action: "created" }).kind).toBe("ignored");
    expect(parse("push", null).kind).toBe("ignored");
    expect(parse("push", "not an object").kind).toBe("ignored");
  });
});

describe("pull request events", () => {
  function payload(overrides: Record<string, unknown> = {}) {
    return {
      action: "opened",
      installation: { id: 42 },
      repository: { id: 100, full_name: "ama-studio/checkout" },
      pull_request: {
        number: 7,
        title: "Add checkout receipts",
        head: { ref: "receipts", sha: "abc123", repo: { id: 100 } },
      },
      ...overrides,
    };
  }

  test("carries what a preview environment needs", () => {
    const event = parse("pull_request", payload());

    expect(event).toMatchObject({
      kind: "pull_request",
      action: "opened",
      number: 7,
      branch: "receipts",
      commit: "abc123",
      fromFork: false,
      closed: false,
    });
  });

  test("notices a fork by repository id, not by name", () => {
    // A fork can be renamed to match the original. Its id cannot, which is the whole
    // reason this compares ids: a preview built from a fork would run somebody
    // else's build script with this workspace's secrets.
    const event = parse(
      "pull_request",
      payload({
        repository: { id: 100, full_name: "ama-studio/checkout" },
        pull_request: {
          number: 7,
          head: { ref: "receipts", sha: "abc", repo: { id: 999 } },
        },
      }),
    );

    expect(event).toMatchObject({ fromFork: true });
  });

  test("treats a missing head repository as a fork", () => {
    // GitHub omits it when the fork has been deleted. Unknown provenance is treated
    // as untrusted, which is the safe direction to be wrong in.
    const event = parse(
      "pull_request",
      payload({
        pull_request: { number: 7, head: { ref: "receipts", sha: "abc" } },
      }),
    );

    expect(event).toMatchObject({ fromFork: true });
  });

  test("a close is a close whether or not it merged", () => {
    // The preview goes either way. A merged pull request's code is on the main
    // branch now; an abandoned one's was never wanted.
    for (const merged of [true, false]) {
      const event = parse(
        "pull_request",
        payload({ action: "closed", pull_request: { number: 7, merged, head: { ref: "r", sha: "a", repo: { id: 100 } } } }),
      );

      expect(event).toMatchObject({ kind: "pull_request", closed: true });
    }
  });
});
