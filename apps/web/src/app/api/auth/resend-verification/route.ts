import { unscoped } from "@/server/db.ts";
import { issueEmailVerification } from "@/server/auth/verification.ts";
import { requirePrincipal, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { noContent, rateLimited } from "@/server/http/responses.ts";
import { deliverQuietly, verificationEmail } from "@/server/mail.ts";
import { consume } from "@/server/rate-limit.ts";

/**
 * Sends a fresh verification email to the signed-in user's own address.
 *
 * Authenticated deliberately: an endpoint that emails any address given to it is a
 * way to send Ryokai-branded mail to strangers.
 */
export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const principal = await requirePrincipal();
    const limit = await consume("emailVerification", principal.userId);
    if (!limit.allowed) return rateLimited(limit.retryAfterSeconds);

    const token = await issueEmailVerification(principal.userId);

    // Null when the address is already verified. Answered the same way either way:
    // there is nothing useful to tell the client, and nothing harmful either.
    if (token !== null) {
      const [user] = await unscoped()<{ email: string; name: string }[]>`
        SELECT email, name FROM users WHERE id = ${principal.userId}
      `;
      if (user !== undefined) {
        await deliverQuietly(verificationEmail(user.email, user.name, token));
      }
    }
    return noContent();
  });
}
