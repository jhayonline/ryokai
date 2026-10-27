import { rotateRefreshToken } from "@/server/auth/sessions.ts";
import { requestContext } from "@/server/http/context.ts";
import {
  clearSessionCookies,
  readRefreshToken,
  setSessionCookies,
} from "@/server/http/cookies.ts";
import { requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { failure, noContent, rateLimited } from "@/server/http/responses.ts";
import { consume } from "@/server/rate-limit.ts";

/**
 * Exchanges the refresh cookie for a new pair.
 *
 * Every outcome other than a rotation clears both cookies. Leaving a dead refresh
 * token in the browser produces a dashboard that retries forever against a session
 * that will never come back.
 */
export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const presented = await readRefreshToken();
    if (presented === null) {
      await clearSessionCookies();
      return failure("unauthenticated");
    }

    const context = requestContext(request);
    const limit = await consume("tokenRefresh", context.ipAddress ?? "unknown");
    if (!limit.allowed) return rateLimited(limit.retryAfterSeconds);

    const result = await rotateRefreshToken(presented);

    if (result.outcome === "reuse_detected") {
      // The session is already revoked by the rotation itself. Logged here because a
      // replayed refresh token is the clearest signal of token theft this system
      // produces, and it should be visible in the platform's own logs.
      console.warn(
        `[auth] refresh token reuse on session ${result.sessionId} (user ${result.userId}); session revoked`,
      );
      await clearSessionCookies();
      return failure("unauthenticated", {
        message: "That session was ended for security reasons. Sign in again.",
      });
    }

    if (result.outcome === "rejected") {
      await clearSessionCookies();
      return failure("unauthenticated");
    }

    await setSessionCookies(result.tokens);
    return noContent();
  });
}
