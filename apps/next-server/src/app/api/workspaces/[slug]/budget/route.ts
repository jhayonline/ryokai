import { BUDGET_ACTION } from "@ryokai/contracts";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { failure, noContent } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { setBudget, setLowBalanceThreshold } from "@/server/wallet.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

/**
 * Sets the spending limit and the balance at which to warn.
 *
 * The action is required rather than defaulted, because one of the two choices stops
 * the customer's application and that is not a decision to make on their behalf.
 */
export async function PUT(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug } = await params;
    const member = await requireMember(slug, "billing.manage");

    const body = await readJson(request);
    const fields = new Fields(body);

    const limit = fields.string("limitPesewas", {
      pattern: /^[1-9][0-9]{0,8}$/,
      patternMessage: "Expected a whole number of pesewas.",
    });

    const action = fields.string("action", {
      pattern: new RegExp(`^(${BUDGET_ACTION.join("|")})$`),
      patternMessage: "Expected notify or notify_and_stop.",
    });

    const threshold = fields.string("lowBalanceThresholdPesewas", {
      pattern: /^[0-9]{1,9}$/,
      patternMessage: "Expected a whole number of pesewas.",
    });

    fields.finish();

    if (BigInt(threshold) >= BigInt(limit)) {
      return failure("validation_failed", {
        message: "Warn before the limit, not after it.",
        details: { lowBalanceThresholdPesewas: "Must be below the spending limit." },
      });
    }

    await setBudget(
      member.workspaceId,
      member.userId,
      BigInt(limit),
      action as (typeof BUDGET_ACTION)[number],
    );

    await setLowBalanceThreshold(member.workspaceId, member.userId, BigInt(threshold));

    return noContent();
  });
}
