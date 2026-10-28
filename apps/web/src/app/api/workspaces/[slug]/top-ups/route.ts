import { PAYMENT_CHANNEL } from "@ryokai/contracts";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { created, failure } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { payerEmail, startTopUp } from "@/server/wallet.ts";
import { env } from "@/server/env.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

/** The smallest and largest a single top-up may be, in pesewas. */
const MINIMUM_PESEWAS = 100n;
const MAXIMUM_PESEWAS = 1_000_000n;

/**
 * Starts a top-up.
 *
 * Creates a pending attempt and hands the customer to the provider. The wallet is
 * credited by the treasury when a verified webhook confirms the payment, and not
 * before — this endpoint cannot credit anything, by database grant.
 */
export async function POST(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug } = await params;
    const member = await requireMember(slug, "billing.manage");

    const body = await readJson(request);
    const fields = new Fields(body);

    // Taken in pesewas, as an integer string. Accepting a decimal here would put
    // floating point in the money path at the one place a customer types into.
    const amount = fields.string("amountPesewas", {
      pattern: /^[1-9][0-9]{0,8}$/,
      patternMessage: "Expected a whole number of pesewas.",
    });

    const channel = fields.string("channel", {
      pattern: new RegExp(`^(${PAYMENT_CHANNEL.join("|")})$`),
      patternMessage: "Not a channel this platform accepts.",
    });

    fields.finish();

    const amountPesewas = BigInt(amount);

    if (amountPesewas < MINIMUM_PESEWAS) {
      return failure("validation_failed", {
        message: "The smallest top-up is ₵1.00.",
        details: { amountPesewas: "Too small." },
      });
    }

    if (amountPesewas > MAXIMUM_PESEWAS) {
      return failure("validation_failed", {
        message: "The largest top-up is ₵10,000.00. Add it in more than one payment.",
        details: { amountPesewas: "Too large." },
      });
    }

    // Mobile money needs the paying number; a card does not.
    const suppliedPhone = body["phone"];
    const phone = typeof suppliedPhone === "string" ? suppliedPhone.trim() : "";

    if (channel !== "card" && !/^0[2-5][0-9]{8}$/.test(phone)) {
      return failure("validation_failed", {
        message: "That does not look like a Ghanaian mobile number.",
        details: { phone: "Expected ten digits, starting 0." },
      });
    }

    const started = await startTopUp(member.workspaceId, member.userId, {
      amountPesewas,
      channel: channel as (typeof PAYMENT_CHANNEL)[number],
      email: await payerEmail(member.userId),
      phone: phone === "" ? undefined : phone,
      callbackUrl: `${env().APP_ORIGIN}/${slug}/billing`,
    });

    return created(started);
  });
}
