import { runtimeLogStream } from "@/server/logs.ts";
import { requireMember, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string }>;
}

/**
 * Hands back a URL for a running application's logs.
 *
 * Gated on `secret.read` rather than `environment.view`: application logs routinely
 * contain things a read-only observer should not see — a request URL with a token in
 * it, a stack trace quoting a configuration value. The capability that means "may see
 * secret values" is the honest one to ask for.
 */
export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "secret.read");

    return ok({ stream: runtimeLogStream(environmentId, member.workspaceId) });
  });
}
