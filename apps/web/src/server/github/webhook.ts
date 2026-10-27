/**
 * Receiving GitHub's webhooks.
 *
 * The signature check is the whole security model of this endpoint: it is a public
 * URL that causes builds to run and installation records to change. An unverified
 * webhook handler is a way for anyone to spend a customer's build minutes, and in a
 * billing system, their money.
 */

import { createHmac, timingSafeEqual } from "node:crypto";
import { githubConfig } from "../env.ts";

/**
 * Verifies the `X-Hub-Signature-256` header against the raw body.
 *
 * The raw bytes, not a re-serialised object: JSON.stringify of a parsed body does not
 * reproduce the exact bytes GitHub signed, so a handler that parses first can never
 * verify anything.
 */
export function signatureIsValid(rawBody: string, header: string | null): boolean {
  if (header === null) return false;

  const [algorithm, presented] = header.split("=");
  if (algorithm !== "sha256" || presented === undefined) return false;

  const expected = createHmac("sha256", githubConfig().webhookSecret)
    .update(rawBody, "utf8")
    .digest("hex");

  const presentedBytes = Buffer.from(presented, "hex");
  const expectedBytes = Buffer.from(expected, "hex");

  // Length first: timingSafeEqual throws on a mismatch rather than returning false,
  // and a thrown error here would be a 500 for what is simply an invalid signature.
  if (presentedBytes.byteLength !== expectedBytes.byteLength) return false;

  return timingSafeEqual(presentedBytes, expectedBytes);
}

export interface PushEvent {
  readonly kind: "push";
  readonly installationId: string;
  readonly repositoryId: string;
  readonly fullName: string;
  /** Branch name, with refs/heads/ removed. Empty for a tag or anything else. */
  readonly branch: string;
  readonly commit: string;
  readonly message: string;
  /** True when the branch was deleted; nothing should be built. */
  readonly deleted: boolean;
}

export interface InstallationEvent {
  readonly kind: "installation";
  readonly action: string;
  readonly installationId: string;
  readonly accountLogin: string;
  readonly accountType: string;
}

export type Event = PushEvent | InstallationEvent | { readonly kind: "ignored" };

/**
 * Turns a verified payload into something the platform acts on.
 *
 * Unknown events are `ignored` rather than an error: GitHub adds event types and
 * sends everything an app is subscribed to, and a 500 on an event we do not care
 * about teaches GitHub to retry it.
 */
export function parse(eventName: string, payload: unknown): Event {
  if (typeof payload !== "object" || payload === null) return { kind: "ignored" };
  const body = payload as Record<string, unknown>;

  const installation = body["installation"] as { id?: number } | undefined;
  const installationId = installation?.id === undefined ? "" : String(installation.id);

  if (eventName === "push") {
    const repository = body["repository"] as
      | { id?: number; full_name?: string }
      | undefined;
    const ref = typeof body["ref"] === "string" ? body["ref"] : "";
    const head = body["head_commit"] as { id?: string; message?: string } | null | undefined;

    return {
      kind: "push",
      installationId,
      repositoryId: repository?.id === undefined ? "" : String(repository.id),
      fullName: repository?.full_name ?? "",
      // Tags and other refs are not branches, and deploying one would be a surprise.
      branch: ref.startsWith("refs/heads/") ? ref.slice("refs/heads/".length) : "",
      commit: typeof body["after"] === "string" ? (body["after"] as string) : (head?.id ?? ""),
      message: (head?.message ?? "").split("\n")[0] ?? "",
      deleted: body["deleted"] === true,
    };
  }

  if (eventName === "installation" || eventName === "installation_repositories") {
    const account = (installation as { account?: { login?: string; type?: string } } | undefined)
      ?.account;

    return {
      kind: "installation",
      action: typeof body["action"] === "string" ? (body["action"] as string) : "",
      installationId,
      accountLogin: account?.login ?? "",
      accountType: account?.type ?? "User",
    };
  }

  return { kind: "ignored" };
}

/** A commit of all zeroes, which is what GitHub sends for a deleted branch. */
export function isEmptyCommit(commit: string): boolean {
  return commit === "" || /^0+$/.test(commit);
}
