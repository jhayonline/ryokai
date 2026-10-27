import { requestPasswordReset } from "@/server/auth/verification.ts";
import { readJson, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { noContent, rateLimited } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { deliverQuietly, passwordResetEmail } from "@/server/mail.ts";
import { consume } from "@/server/rate-limit.ts";

/**
 * Starts a password reset.
 *
 * Always answers 204, whether or not the address is registered. Reporting "no such
 * account" here turns the form into an account enumerator, and the person who did
 * type their own address correctly gets their email either way.
 */
export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const fields = new Fields(await readJson(request));
    const email = fields.email("email");
    fields.finish();

    const limit = await consume("passwordReset", email);
    if (!limit.allowed) return rateLimited(limit.retryAfterSeconds);

    const issued = await requestPasswordReset(email);
    if (issued !== null) {
      await deliverQuietly(passwordResetEmail(email, issued.name, issued.token));
    }

    return noContent();
  });
}
