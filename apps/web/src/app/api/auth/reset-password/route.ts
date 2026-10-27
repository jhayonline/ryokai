import { passwordComplaint } from "@/server/auth/password.ts";
import { resetPassword } from "@/server/auth/verification.ts";
import { requestContext } from "@/server/http/context.ts";
import { clearSessionCookies } from "@/server/http/cookies.ts";
import { readJson, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { failure, ok } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";

export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const context = requestContext(request);
    const fields = new Fields(await readJson(request));
    const token = fields.secret("token");
    const password = fields.secret("password");

    const complaint = passwordComplaint(password);
    if (complaint !== null) fields.reject("password", complaint);
    fields.finish();

    const result = await resetPassword(token, password, context);
    if (result.outcome === "invalid") return failure("invalid_token");

    // Including this browser. Whoever reset the password proved control of the email
    // address, not of the session that happened to be open here, and signing in again
    // with the new password is a one-step cost for a clean boundary.
    await clearSessionCookies();

    return ok({ sessionsRevoked: result.sessionsRevoked });
  });
}
