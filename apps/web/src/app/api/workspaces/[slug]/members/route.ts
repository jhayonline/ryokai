import { MEMBER_ROLE } from "@ryokai/contracts/generated";
import { unscoped } from "@/server/db.ts";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { created, ok, rateLimited } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { addedToWorkspaceEmail, deliverQuietly, invitationEmail } from "@/server/mail.ts";
import { consume } from "@/server/rate-limit.ts";
import { inviteMember, membersOf, workspaceBySlug } from "@/server/workspaces.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug } = await params;
    const member = await requireMember(slug, "member.view");

    const members = await membersOf(member.workspaceId, member.userId);

    return ok({
      members: members.map((row) => ({
        id: row.id,
        userId: row.userId,
        email: row.email,
        name: row.name,
        role: row.role,
        // Surfaced so the member list can distinguish someone who has access from
        // someone who was invited and has not set a password yet.
        pending: row.acceptedAt === null,
        joinedAt: row.acceptedAt,
      })),
    });
  });
}

export async function POST(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug } = await params;
    const member = await requireMember(slug, "member.invite");

    const fields = new Fields(await readJson(request));
    const email = fields.email("email");
    const role = fields.oneOf("role", MEMBER_ROLE);
    fields.finish();

    const limit = await consume("mutation", member.workspaceId);
    if (!limit.allowed) return rateLimited(limit.retryAfterSeconds);

    const workspace = await workspaceBySlug(slug, member.userId);
    const [actor] = await unscoped()<{ name: string }[]>`
      SELECT name FROM users WHERE id = ${member.userId}
    `;

    const result = await inviteMember(
      { id: member.workspaceId, slug },
      { userId: member.userId, role: member.role },
      { email, role },
    );

    const workspaceName = workspace?.name ?? slug;
    const invitedBy = actor?.name ?? "A teammate";

    // Two different emails, because the two cases are genuinely different: one person
    // has to set a password before they have access, the other already does.
    const emailDelivered = await deliverQuietly(
      result.setupToken === null
        ? addedToWorkspaceEmail(result.email, workspaceName, invitedBy)
        : invitationEmail(result.email, workspaceName, invitedBy, result.setupToken),
    );

    return created({
      member: {
        id: result.memberId,
        email: result.email,
        role,
        pending: result.isNewAccount,
      },
      invitationEmailSent: emailDelivered,
    });
  });
}
