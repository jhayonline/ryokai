import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { created, ok } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { claimHostname, listHostnames } from "@/server/hostnames.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string }>;
}

export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "environment.view");

    const hostnames = await listHostnames(member.workspaceId, member.userId, environmentId);

    return ok({ hostnames });
  });
}

/**
 * Claims a domain.
 *
 * Gated on deploy rather than billing: a custom domain costs nothing, and the person
 * who ships the application is the person who knows which name it should answer on.
 */
export async function POST(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "environment.deploy");

    const fields = new Fields(await readJson(request));

    // Deliberately loose here and tidied in the server module. People paste what is
    // in their address bar, scheme and all, and refusing that is a worse product than
    // accepting it — the strict shape is enforced by the database either way.
    const hostname = fields.string("hostname", {
      max: 300,
    });

    fields.finish();

    const claim = await claimHostname(
      member.workspaceId,
      member.userId,
      environmentId,
      hostname,
    );

    return created({ hostname: claim });
  });
}
