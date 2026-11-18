/**
 * Authentication and authorisation for route handlers.
 *
 * `respond` wraps a handler so a failed check is a thrown error rather than an early
 * return that a later edit can forget to make. A handler that runs to completion has,
 * by construction, passed every check it asked for.
 */

import type { MemberRole } from "@ryokai/contracts/generated";
import { can, Forbidden, type Capability } from "../auth/rbac.ts";
import { sessionIsLive } from "../auth/sessions.ts";
import { verifyAccessToken } from "../auth/tokens.ts";
import { withScope } from "../db.ts";
import { readAccessToken } from "./cookies.ts";
import { originIsTrusted } from "./context.ts";
import { ApiError } from "./errors.ts";
import { failure } from "./responses.ts";

export { ApiError };

export interface Principal {
  readonly userId: string;
  readonly sessionId: string;
}

export interface MemberPrincipal extends Principal {
  readonly workspaceId: string;
  readonly workspaceSlug: string;
  readonly role: MemberRole;
}

/**
 * Runs a handler and turns a thrown check into the right status code.
 *
 * Unexpected errors are logged with their detail and answered with a generic
 * message: a stack trace or a Postgres constraint name in a response body tells an
 * attacker about the schema, and tells the customer nothing they can act on.
 */
export async function respond(handler: () => Promise<Response>): Promise<Response> {
  try {
    return await handler();
  } catch (error) {
    if (error instanceof ApiError) return failure(error.code, error.options);

    if (error instanceof Forbidden) {
      return failure("forbidden", {
        message: error.message,
        details: { capability: error.capability },
      });
    }

    console.error("[api] unhandled error:", error);
    return failure("internal_error");
  }
}

/** Rejects a state-changing request that did not originate from the dashboard. */
export function requireTrustedOrigin(request: Request): void {
  if (!originIsTrusted(request)) {
    throw new ApiError("forbidden", { message: "This request did not come from Ryokai." });
  }
}

/**
 * The authenticated user, or a 401.
 *
 * The session is checked against the database on every request, not just when the
 * access token expires. That is one query per request in exchange for revocation
 * taking effect immediately rather than up to fifteen minutes later — and "signed
 * out everywhere" that takes fifteen minutes to work is not a security control.
 */
export async function requirePrincipal(): Promise<Principal> {
  const token = await readAccessToken();
  if (token === null) throw new ApiError("unauthenticated");

  const claims = verifyAccessToken(token);
  if (claims === null) throw new ApiError("unauthenticated");

  if (!(await sessionIsLive(claims.sid))) throw new ApiError("unauthenticated");

  return { userId: claims.sub, sessionId: claims.sid };
}

/**
 * The authenticated user's membership of one workspace, and optionally a capability
 * check against it.
 *
 * Membership is looked up by slug in a single query scoped to the user, so a
 * non-member and a non-existent workspace are indistinguishable from the outside: a
 * 404 either way, revealing nothing about which workspace names are taken.
 */
export async function requireMember(
  workspaceSlug: string,
  capability?: Capability,
): Promise<MemberPrincipal> {
  const principal = await requirePrincipal();

  // Scoped to the user, not unscoped: `workspaces` and `members` are both under
  // policies, and the ones that expose a user's own rows compare against the user
  // session variable. Read without it, this finds nothing and every workspace 404s.
  const [row] = await withScope({ userId: principal.userId }, (tx) =>
    tx<{ workspaceId: string; role: MemberRole }[]>`
      SELECT w.id AS workspace_id, m.role
      FROM workspaces w
      JOIN members m ON m.workspace_id = w.id
      WHERE w.slug = ${workspaceSlug}
        AND w.deleted_at IS NULL
        AND m.user_id = ${principal.userId}
        AND m.accepted_at IS NOT NULL
    `,
  );

  if (row === undefined) throw new ApiError("not_found");

  if (capability !== undefined && !can(row.role, capability)) {
    throw new Forbidden(capability);
  }

  return {
    ...principal,
    workspaceId: row.workspaceId,
    workspaceSlug,
    role: row.role,
  };
}

/** Parses a JSON body, or fails with a 422 rather than a 500. */
export async function readJson(request: Request): Promise<Record<string, unknown>> {
  try {
    const body: unknown = await request.json();
    if (typeof body !== "object" || body === null || Array.isArray(body)) {
      throw new ApiError("validation_failed", { message: "Expected a JSON object." });
    }
    return body as Record<string, unknown>;
  } catch (error) {
    if (error instanceof ApiError) throw error;
    throw new ApiError("validation_failed", { message: "Expected a JSON body." });
  }
}
