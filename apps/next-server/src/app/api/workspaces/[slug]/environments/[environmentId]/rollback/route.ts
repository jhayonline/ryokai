import { rollBackTo } from "@/server/deployments.ts";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { created } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string }>;
}

/**
 * Goes back to an earlier revision.
 *
 * No build runs, and deliberately no rate limit: this is what someone reaches for
 * during an incident, and the one request that must never be refused for being too
 * frequent.
 */
export async function POST(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "environment.deploy");

    const fields = new Fields(await readJson(request));
    const revisionId = fields.string("revisionId", {
      pattern: /^[0-9a-f-]{36}$/,
      patternMessage: "Expected a revision id.",
    });
    fields.finish();

    const result = await rollBackTo(
      member.workspaceId,
      member.userId,
      environmentId,
      revisionId,
    );

    return created({ deployment: { id: result.deploymentId }, revision: result.version });
  });
}
