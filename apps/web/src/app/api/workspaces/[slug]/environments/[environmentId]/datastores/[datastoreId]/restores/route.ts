import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { created, failure } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { requestRestore } from "@/server/datastores.ts";

interface Params {
  readonly params: Promise<{ slug: string; datastoreId: string }>;
}

/**
 * Restores a database to a moment in the past.
 *
 * Always into a new datastore, never over the source. The customer ends up with both
 * and decides which to keep, because a restore to a misjudged moment is only
 * recoverable while the original is still there.
 */
export async function POST(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, datastoreId } = await params;
    const member = await requireMember(slug, "billing.manage");

    const fields = new Fields(await readJson(request));

    const at = fields.string("recoveryTarget", {
      // ISO 8601, which is what a browser's datetime input and `toISOString` both
      // produce. Parsed below rather than trusted: a pattern can say it looks like a
      // date without saying it is one.
      pattern: /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2}(\.\d{1,3})?)?(Z|[+-]\d{2}:\d{2})?$/,
      patternMessage: "Expected a moment in ISO 8601, such as 2026-10-29T11:50:00Z.",
    });

    fields.finish();

    const recoveryTarget = new Date(at);

    if (Number.isNaN(recoveryTarget.getTime())) {
      return failure("validation_failed", {
        message: "That is not a moment in time.",
        details: { recoveryTarget: "Expected a moment in ISO 8601." },
      });
    }

    const restore = await requestRestore(
      member.workspaceId,
      member.userId,
      datastoreId,
      recoveryTarget,
    );

    return created({ restore });
  });
}
