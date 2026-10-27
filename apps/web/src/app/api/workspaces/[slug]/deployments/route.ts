import { listDeployments } from "@/server/deployments.ts";
import { requireMember, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

export async function GET(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug } = await params;
    const member = await requireMember(slug, "environment.view");

    const query = new URL(request.url).searchParams;
    const environmentId = query.get("environment");
    const limit = Number(query.get("limit") ?? 30);

    const deployments = await listDeployments(member.workspaceId, member.userId, {
      ...(environmentId === null ? {} : { environmentId }),
      limit: Number.isFinite(limit) ? limit : 30,
    });

    return ok({ deployments });
  });
}
