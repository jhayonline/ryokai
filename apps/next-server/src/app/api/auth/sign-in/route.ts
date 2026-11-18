import { verifyCredentials } from "@/server/auth/accounts.ts";
import { createSession } from "@/server/auth/sessions.ts";
import { requestContext } from "@/server/http/context.ts";
import { setSessionCookies } from "@/server/http/cookies.ts";
import { readJson, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { failure, ok, rateLimited } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { consume, reset } from "@/server/rate-limit.ts";

export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const context = requestContext(request);
    const body = await readJson(request);

    const fields = new Fields(body);
    const email = fields.email("email");
    const password = fields.secret("password");
    fields.finish();

    // Keyed on the address rather than the IP: keying on IP lets one office or one
    // mobile carrier NAT lock out everybody behind it, and keying on the address is
    // what actually bounds guessing at a specific account.
    const limit = await consume("signIn", email);
    if (!limit.allowed) return rateLimited(limit.retryAfterSeconds);

    const account = await verifyCredentials(email, password);
    if (account === null) return failure("invalid_credentials");

    // A successful sign-in clears the counter, so a few mistyped attempts before
    // remembering the right password do not count against the next genuine one.
    await reset("signIn", email);

    const tokens = await createSession(account.userId, context);
    await setSessionCookies(tokens);

    return ok({
      user: {
        id: account.userId,
        email,
        name: account.name,
        emailVerified: account.emailVerified,
      },
    });
  });
}
