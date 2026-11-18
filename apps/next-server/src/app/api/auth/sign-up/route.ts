import { normaliseEmail, signUp } from "@/server/auth/accounts.ts";
import { passwordComplaint } from "@/server/auth/password.ts";
import { createSession } from "@/server/auth/sessions.ts";
import { requestContext } from "@/server/http/context.ts";
import { setSessionCookies } from "@/server/http/cookies.ts";
import { readJson, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { created, failure, rateLimited } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { deliverQuietly, verificationEmail } from "@/server/mail.ts";
import { consume } from "@/server/rate-limit.ts";

export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const context = requestContext(request);
    const body = await readJson(request);

    const fields = new Fields(body);
    const email = fields.email("email");
    const name = fields.string("name", { min: 1, max: 80 });
    const workspaceName = fields.string("workspaceName", { min: 1, max: 80 });
    const password = fields.secret("password");

    const complaint = passwordComplaint(password);
    if (complaint !== null) fields.reject("password", complaint);
    fields.finish();

    // Limited by IP, not by email: the abuse here is one actor creating many
    // accounts, and keying on the address they are about to invent would never hit.
    const limit = await consume("signUp", context.ipAddress ?? "unknown");
    if (!limit.allowed) return rateLimited(limit.retryAfterSeconds);

    const result = await signUp({
      email,
      name,
      password,
      workspaceName,
      request: context,
    });

    if (result.outcome === "email_taken") return failure("email_taken");

    const emailDelivered = await deliverQuietly(
      verificationEmail(normaliseEmail(email), name, result.verificationToken),
    );

    // Signed in immediately. The address is not verified yet, and the dashboard shows
    // that; blocking the first session until an email round-trip completes loses
    // people who would otherwise have deployed something in the next five minutes.
    const tokens = await createSession(result.userId, context);
    await setSessionCookies(tokens);

    return created({
      user: { id: result.userId, email: normaliseEmail(email), name, emailVerified: false },
      workspace: { id: result.workspaceId, slug: result.workspaceSlug, name: workspaceName },
      // False means the account is fine and the verification email is not: the
      // dashboard offers to resend rather than reporting a failed sign-up.
      verificationEmailSent: emailDelivered,
    });
  });
}
