import { MEMBER_ROLE } from "@ryokai/contracts/generated";
import { revokeAllSessions } from "@/server/auth/sessions.ts";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { noContent, ok } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { changeMemberRole, removeMember } from "@/server/workspaces.ts";

interface Params {
  readonly params: Promise<{ slug: string; memberId: string }>;
}

export async function PATCH(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, memberId } = await params;
    const member = await requireMember(slug, "member.change_role");

    const fields = new Fields(await readJson(request));
    const role = fields.oneOf("role", MEMBER_ROLE);
    fields.finish();

    await changeMemberRole(
      { id: member.workspaceId },
      { userId: member.userId, role: member.role },
      memberId,
      role,
    );

    return ok({ member: { id: memberId, role } });
  });
}

export async function DELETE(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, memberId } = await params;
    const member = await requireMember(slug, "member.remove");

    const { removedUserId } = await removeMember(
      { id: member.workspaceId },
      { userId: member.userId, role: member.role },
      memberId,
    );

    // Removal has to end their access now, not when their access token expires.
    // Sessions are per user rather than per workspace, so this signs them out of
    // their other workspaces too — the blunt version, and the safe one: the
    // alternative is a live token for someone who was just removed.
    await revokeAllSessions(removedUserId, "membership_removed");

    return noContent();
  });
}
