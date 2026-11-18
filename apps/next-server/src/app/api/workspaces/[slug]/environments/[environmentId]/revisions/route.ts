import { listRevisions } from "@/server/deployments.ts";
import { requireMember, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string }>;
}

export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "environment.view");

    const revisions = await listRevisions(member.workspaceId, member.userId, environmentId);

    return ok({ revisions });
  });
}
