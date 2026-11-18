import { deploymentLog } from "@/server/deployments.ts";
import { requireMember, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";

interface Params {
  readonly params: Promise<{ slug: string; deploymentId: string }>;
}

/**
 * A page of the build log.
 *
 * Polled with `?after=<sequence>` rather than a timestamp: during a build most lines
 * share a millisecond, and a timestamp cursor would skip them. Live streaming to the
 * browser arrives with the log service in a later phase; this is the same data, by
 * request.
 */
export async function GET(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug, deploymentId } = await params;
    const member = await requireMember(slug, "environment.view");

    const after = Number(new URL(request.url).searchParams.get("after") ?? -1);

    const lines = await deploymentLog(
      member.workspaceId,
      member.userId,
      deploymentId,
      Number.isFinite(after) ? after : -1,
    );

    return ok({
      lines,
      // So a poller knows where to resume without re-reading what it has.
      cursor: lines.at(-1)?.sequence ?? after,
    });
  });
}
