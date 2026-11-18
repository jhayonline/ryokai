import { installations, installUrl } from "@/server/github/connect.ts";
import { requireMember, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

/** Whether this workspace has GitHub connected, and where to connect it. */
export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug } = await params;
    const member = await requireMember(slug, "project.view");

    const connected = await installations(member.workspaceId, member.userId);

    return ok({
      installations: connected.map((installation) => ({
        id: installation.id,
        account: installation.accountLogin,
        accountType: installation.accountType,
        suspended: installation.suspendedAt !== null,
      })),
      // Offered even when something is already connected: a workspace can need a
      // second installation for a second organisation.
      installUrl: installUrl(member.workspaceId),
    });
  });
}
