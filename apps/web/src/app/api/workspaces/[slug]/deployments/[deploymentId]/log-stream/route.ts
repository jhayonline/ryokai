import { buildLogStream } from "@/server/logs.ts";
import { requireMember, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";

interface Params {
  readonly params: Promise<{ slug: string; deploymentId: string }>;
}

/**
 * Hands back a URL the browser can open for live build output.
 *
 * A POST would be more conventional for something that mints a credential, but this
 * creates nothing and is safe to repeat — and the dashboard calls it again whenever a
 * stream needs reopening, which is often.
 */
export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug, deploymentId } = await params;
    const member = await requireMember(slug, "environment.view");

    return ok({ stream: buildLogStream(deploymentId, member.workspaceId) });
  });
}
