import { verifyEmail } from "@/server/auth/verification.ts";
import { readJson, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { failure, ok } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";

export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const fields = new Fields(await readJson(request));
    const token = fields.secret("token");
    fields.finish();

    const result = await verifyEmail(token);

    if (result.outcome === "invalid") return failure("invalid_token");

    // Already verified is reported as success. The link having been clicked twice —
    // or prefetched by a mail client — is not a problem the person needs to see.
    return ok({ emailVerified: true });
  });
}
