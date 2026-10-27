import { revokeAllSessions, revokeSession } from "@/server/auth/sessions.ts";
import { clearSessionCookies } from "@/server/http/cookies.ts";
import { readJson, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { requirePrincipal } from "@/server/http/guard.ts";
import { noContent, ok } from "@/server/http/responses.ts";

/**
 * Ends this session, or every session for the user when `everywhere` is set.
 *
 * Cookies are cleared whatever happens: a sign-out that reports failure and leaves
 * the browser holding a live session is worse than one that over-succeeds.
 */
export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const body = await readJson(request).catch(() => ({}) as Record<string, unknown>);
    const everywhere = body["everywhere"] === true;

    try {
      const principal = await requirePrincipal();

      if (everywhere) {
        const revoked = await revokeAllSessions(principal.userId, "signed_out");
        await clearSessionCookies();
        return ok({ sessionsRevoked: revoked });
      }

      await revokeSession(principal.sessionId, "signed_out");
    } finally {
      await clearSessionCookies();
    }

    return noContent();
  });
}
