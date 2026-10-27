import { capabilitiesOf } from "@/server/auth/rbac.ts";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { renameWorkspace, workspaceBySlug } from "@/server/workspaces.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug } = await params;
    const member = await requireMember(slug, "workspace.view");

    // Loaded after the membership check, so a workspace nobody is a member of is a
    // 404 before its name is ever read.
    const workspace = await workspaceBySlug(slug, member.userId);

    return ok({
      workspace: {
        id: member.workspaceId,
        slug,
        name: workspace?.name ?? slug,
        role: member.role,
        capabilities: capabilitiesOf(member.role),
      },
    });
  });
}

export async function PATCH(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug } = await params;
    const member = await requireMember(slug, "workspace.update");

    const fields = new Fields(await readJson(request));
    const name = fields.string("name", { min: 1, max: 80 });
    fields.finish();

    const workspace = await renameWorkspace(member.workspaceId, member.userId, name);

    return ok({ workspace: { ...workspace, role: member.role } });
  });
}
