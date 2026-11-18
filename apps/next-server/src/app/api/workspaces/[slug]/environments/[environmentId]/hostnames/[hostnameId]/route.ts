import { requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { noContent } from "@/server/http/responses.ts";
import { readJson } from "@/server/http/guard.ts";
import { makePrimary, recheckHostname, releaseHostname } from "@/server/hostnames.ts";

interface Params {
  readonly params: Promise<{ slug: string; hostnameId: string }>;
}

/**
 * Two things one can do to a claim: make it canonical, or ask for another look.
 *
 * One route because they are the same resource in the same state machine, and an
 * `action` rather than two verbs because there is no second noun here — a recheck is
 * not a thing that exists, it is a claim going back to waiting.
 */
export async function PUT(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, hostnameId } = await params;
    const member = await requireMember(slug, "environment.deploy");

    const body = await readJson(request).catch(() => ({}));
    const action = (body as { action?: unknown }).action;

    if (action === "recheck") {
      await recheckHostname(member.workspaceId, member.userId, hostnameId);
      return noContent();
    }

    await makePrimary(member.workspaceId, member.userId, hostnameId);

    return noContent();
  });
}

/**
 * Gives up a claim.
 *
 * The name is released for anybody to claim again, including this customer — who is
 * most likely re-adding it because they mistyped the first one.
 */
export async function DELETE(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, hostnameId } = await params;
    const member = await requireMember(slug, "environment.deploy");

    await releaseHostname(member.workspaceId, member.userId, hostnameId);

    return noContent();
  });
}
