import { readValue } from "@/server/secrets.ts";
import { requireMember, respond } from "@/server/http/guard.ts";
import { failure, ok } from "@/server/http/responses.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string; key: string }>;
}

/**
 * One value.
 *
 * One at a time rather than the whole set, so reading a secret is a deliberate act
 * that leaves a single audit entry naming which one — and so a compromised dashboard
 * session cannot drain an environment's configuration in one request.
 */
export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug, environmentId, key } = await params;
    const member = await requireMember(slug, "secret.read");

    const value = await readValue(
      member.workspaceId,
      member.userId,
      environmentId,
      decodeURIComponent(key),
    );

    if (value === null) return failure("not_found");

    return ok({ key: decodeURIComponent(key), value });
  });
}
