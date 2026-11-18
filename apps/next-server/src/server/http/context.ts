/**
 * What can be learned about a request, and what must be checked about it.
 */

import { env } from "../env.ts";

export interface RequestContext {
  readonly ipAddress: string | null;
  readonly userAgent: string | null;
}

/**
 * The client address.
 *
 * `x-forwarded-for` is only trustworthy because every request reaches this app
 * through the platform's own ingress, which sets it. Exposing this app directly would
 * make the header client-controlled and the rate limiter trivially evaded, so that
 * must not happen.
 */
export function requestContext(request: Request): RequestContext {
  const forwarded = request.headers.get("x-forwarded-for");
  const ipAddress =
    forwarded?.split(",")[0]?.trim() ?? request.headers.get("x-real-ip")?.trim() ?? null;

  return {
    ipAddress: ipAddress === "" ? null : ipAddress,
    userAgent: request.headers.get("user-agent"),
  };
}

/**
 * Rejects a state-changing request that did not come from the dashboard.
 *
 * SameSite cookies already block most cross-site submissions; this closes the rest,
 * including requests from a browser that does not enforce SameSite and form posts
 * that predate it. Checked on every mutation rather than relying on a token the
 * client has to remember to send.
 */
export function originIsTrusted(request: Request): boolean {
  const method = request.method.toUpperCase();
  if (method === "GET" || method === "HEAD" || method === "OPTIONS") return true;

  const origin = request.headers.get("origin");

  // A same-origin fetch from a modern browser always sends Origin on a mutation. Its
  // absence is treated as untrusted rather than waved through, because "no origin"
  // is exactly what a hand-crafted cross-site form looks like.
  if (origin === null) return false;

  return origin === env().APP_ORIGIN;
}
