import { recordInstallation, workspaceFromState } from "@/server/github/connect.ts";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { failure, noContent } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

/**
 * Records an installation after GitHub redirects the person back.
 *
 * The `state` is verified rather than trusted. Without that check, a link could
 * attach the sender's own installation to somebody else's workspace, which would give
 * them a repository connection inside it.
 */
export async function POST(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug } = await params;
    const member = await requireMember(slug, "project.create");

    const fields = new Fields(await readJson(request));
    const installationId = fields.string("installationId", { pattern: /^[0-9]+$/ });
    const state = fields.string("state", { max: 400 });
    const accountLogin = fields.string("accountLogin", { max: 120 });
    const accountType = fields.oneOf("accountType", ["User", "Organization"] as const);
    fields.finish();

    if (workspaceFromState(state) !== member.workspaceId) {
      return failure("forbidden", {
        message: "That installation link was not issued for this workspace.",
      });
    }

    await recordInstallation(member.workspaceId, member.userId, installationId, {
      login: accountLogin,
      type: accountType,
    });

    return noContent();
  });
}
