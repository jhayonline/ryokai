import { requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { noContent } from "@/server/http/responses.ts";
import { removeDatastore } from "@/server/datastores.ts";

interface Params {
  readonly params: Promise<{ slug: string; datastoreId: string }>;
}

/**
 * Asks for a database to go away.
 *
 * Marks it, rather than removing it. The steward drops the database and the role, and
 * the row stays behind as the record that whatever is still in object storage under
 * this datastore's prefix belonged to somebody.
 */
export async function DELETE(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, datastoreId } = await params;
    const member = await requireMember(slug, "billing.manage");

    await removeDatastore(member.workspaceId, member.userId, datastoreId);

    return noContent();
  });
}
