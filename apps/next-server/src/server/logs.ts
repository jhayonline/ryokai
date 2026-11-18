/**
 * The short-lived tokens that let the dashboard open a log stream.
 *
 * The log service holds the open sockets; this decides who may open one. Keeping the
 * two apart means the component facing thousands of long-lived connections verifies a
 * signature rather than carrying the membership and capability rules.
 *
 * The token goes in the query string because `EventSource` cannot set headers. That
 * makes it a URL which grants read access, and URLs get pasted into chats and bug
 * reports — so it is scoped to exactly one resource and expires in minutes.
 */

import { createHmac } from "node:crypto";
import { env } from "./env.ts";

/** Long enough to open a stream and reconnect once; short enough to be a non-event. */
const TOKEN_TTL_SECONDS = 5 * 60;

export type LogScope = "build" | "env";

export interface LogStream {
  readonly token: string;
  /** The full URL to open, so the dashboard never assembles one itself. */
  readonly url: string;
  readonly expiresAt: string;
}

const b64u = (input: string | Buffer): string =>
  (typeof input === "string" ? Buffer.from(input, "utf8") : input).toString("base64url");

/**
 * Mints a token for one resource.
 *
 * Signed with the platform's token key over `v1.<payload>`, so the version is covered
 * by the signature and a future format cannot be swapped in by editing the prefix.
 */
export function mintLogToken(
  scope: LogScope,
  subjectId: string,
  workspaceId: string,
  now = new Date(),
): { token: string; expiresAt: Date } {
  const expiresAt = new Date(now.getTime() + TOKEN_TTL_SECONDS * 1000);

  // Short keys: this is a query parameter, and the payload is read by exactly one
  // program.
  const payload = b64u(
    JSON.stringify({
      k: scope,
      i: subjectId,
      w: workspaceId,
      e: Math.floor(expiresAt.getTime() / 1000),
    }),
  );

  const signature = createHmac("sha256", env().TOKEN_SIGNING_KEY)
    .update(`v1.${payload}`)
    .digest();

  return { token: `v1.${payload}.${b64u(signature)}`, expiresAt };
}

/** Where the log service lives. Its own origin, because it is its own process. */
function relayOrigin(): string {
  return (process.env["RELAY_ORIGIN"] ?? "http://localhost:8081").replace(/\/$/, "");
}

export function buildLogStream(deploymentId: string, workspaceId: string): LogStream {
  const { token, expiresAt } = mintLogToken("build", deploymentId, workspaceId);

  return {
    token,
    url: `${relayOrigin()}/v1/builds/${deploymentId}/log?token=${encodeURIComponent(token)}`,
    expiresAt: expiresAt.toISOString(),
  };
}

export function runtimeLogStream(environmentId: string, workspaceId: string): LogStream {
  const { token, expiresAt } = mintLogToken("env", environmentId, workspaceId);

  return {
    token,
    url: `${relayOrigin()}/v1/environments/${environmentId}/log?token=${encodeURIComponent(token)}`,
    expiresAt: expiresAt.toISOString(),
  };
}
