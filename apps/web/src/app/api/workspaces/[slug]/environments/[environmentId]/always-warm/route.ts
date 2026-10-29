import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { noContent } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { setAlwaysWarm } from "@/server/sleep.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string }>;
}

/**
 * Buys or cancels always-warm for an environment.
 *
 * Gated on the billing permission rather than the deploy one: this is a purchase. It
 * changes what the environment costs every minute of every day, including the ones
 * nobody visits, and somebody who may ship code is not necessarily somebody who may
 * commit the workspace to spending.
 */
export async function PUT(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "billing.manage");

    const fields = new Fields(await readJson(request));

    const reserved = fields.string("reserved", {
      pattern: /^(true|false)$/,
      patternMessage: "Expected true or false.",
    });

    fields.finish();

    await setAlwaysWarm(member.workspaceId, member.userId, environmentId, reserved === "true");

    return noContent();
  });
}
