import { requireMember, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";
import { auditLogFor } from "@/server/workspaces.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

export async function GET(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug } = await params;
    const member = await requireMember(slug, "audit.read");

    const limit = Number(new URL(request.url).searchParams.get("limit") ?? 100);
    const entries = await auditLogFor(
      member.workspaceId,
      member.userId,
      Number.isFinite(limit) ? limit : 100,
    );

    return ok({ entries });
  });
}
