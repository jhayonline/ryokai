import { capabilitiesOf } from "@/server/auth/rbac.ts";
import { unscoped } from "@/server/db.ts";
import { requirePrincipal, respond } from "@/server/http/guard.ts";
import { failure, ok } from "@/server/http/responses.ts";
import { workspacesFor } from "@/server/workspaces.ts";

/**
 * Everything the dashboard needs to render its shell in one request: who you are,
 * which workspaces you belong to, and what each role lets you do.
 *
 * Capabilities are sent rather than re-derived in the browser so the dashboard hides
 * what a role cannot do without shipping the authorisation table to the client — and
 * so a change to that table takes effect without a deploy of the frontend.
 */
export async function GET(): Promise<Response> {
  return respond(async () => {
    const principal = await requirePrincipal();

    const [user] = await unscoped()<
      { id: string; email: string; name: string; emailVerifiedAt: Date | null }[]
    >`
      SELECT id, email, name, email_verified_at
      FROM users WHERE id = ${principal.userId} AND deleted_at IS NULL
    `;

    // The session was live a moment ago, so a missing user means the account was
    // deleted mid-request. Treating it as unauthenticated is the honest answer.
    if (user === undefined) return failure("unauthenticated");

    const workspaces = await workspacesFor(principal.userId);

    return ok({
      user: {
        id: user.id,
        email: user.email,
        name: user.name,
        emailVerified: user.emailVerifiedAt !== null,
      },
      workspaces: workspaces.map((workspace) => ({
        id: workspace.id,
        slug: workspace.slug,
        name: workspace.name,
        role: workspace.role,
        capabilities: capabilitiesOf(workspace.role),
      })),
    });
  });
}
