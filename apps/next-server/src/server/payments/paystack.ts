/**
 * Paystack, which is how money actually arrives.
 *
 * Presents MTN MoMo, Telecel Cash and AT Money as channels of one integration. The
 * signature scheme is theirs: HMAC-SHA512 of the raw body under the secret key, in
 * `x-paystack-signature`.
 *
 * Needs `PAYSTACK_SECRET_KEY` to do anything. Without it the platform falls back to
 * the sandbox provider, so development and CI work with no account — and so a missing
 * credential in production is a loud failure at the first charge rather than a quiet
 * one that silently accepts unsigned webhooks.
 */

import { createHmac, timingSafeEqual } from "node:crypto";
import {
  hintFrom,
  pesewasFrom,
  type Channel,
  type ChargeRequest,
  type ChargeStarted,
  type PaymentProvider,
  type VerifiedDelivery,
} from "./provider.ts";

/** What Paystack calls the three networks. */
const NETWORK_CODE: Record<string, string> = {
  mtn_momo: "mtn",
  telecel_cash: "vod",
  at_money: "atl",
};

/**
 * What a Ghanaian Paystack account can settle today.
 *
 * Mobile money and cards. Bank transfer is a channel Paystack runs in some markets
 * and not this one, so it is absent here rather than offered and failed — and when it
 * is switched on, it is one entry in this list rather than a migration.
 *
 * A card is not a diaspora-only option. A Visa or Mastercard debit card from any
 * Ghanaian bank settles through exactly this path, which is how someone who keeps
 * their money in a bank rather than on a phone pays.
 */
const SUPPORTED: readonly Channel[] = [
  {
    value: "mtn_momo",
    label: "MTN MoMo",
    detail: "Approve a prompt on your phone",
    needsPhone: true,
  },
  {
    value: "telecel_cash",
    label: "Telecel Cash",
    detail: "Approve a prompt on your phone",
    needsPhone: true,
  },
  {
    value: "at_money",
    label: "AT Money",
    detail: "Approve a prompt on your phone",
    needsPhone: true,
  },
  {
    value: "card",
    label: "Card",
    detail: "Visa or Mastercard, from a Ghanaian bank or abroad",
    needsPhone: false,
  },
];

export class PaystackProvider implements PaymentProvider {
  readonly name = "paystack";

  constructor(private readonly secretKey: string) {}

  channels(): readonly Channel[] {
    return SUPPORTED;
  }

  async start(request: ChargeRequest): Promise<ChargeStarted> {
    // Mobile money is charged directly, which produces the phone prompt. Everything
    // else goes through a hosted page, because a card form this platform rendered
    // itself would put it inside the card-data compliance boundary for no benefit.
    const mobileMoney =
      request.channel in NETWORK_CODE && request.phone !== undefined && request.phone !== "";

    const response = await fetch(
      mobileMoney
        ? "https://api.paystack.co/charge"
        : "https://api.paystack.co/transaction/initialize",
      {
        method: "POST",
        headers: {
          Authorization: `Bearer ${this.secretKey}`,
          "Content-Type": "application/json",
        },
        body: JSON.stringify({
          // Paystack quotes in the currency's minor unit, which for GHS is pesewas —
          // the same integer this platform keeps money in, so nothing is converted.
          amount: Number(request.amountPesewas),
          currency: "GHS",
          email: request.email,
          reference: request.reference,
          callback_url: request.callbackUrl,
          ...(mobileMoney
            ? {
                mobile_money: {
                  phone: request.phone,
                  provider: NETWORK_CODE[request.channel] ?? "mtn",
                },
              }
            : {
                // Named explicitly rather than left to the account default, so the
                // customer gets the method they chose instead of whichever one
                // Paystack happens to put first.
                channels: [request.channel === "bank_transfer" ? "bank_transfer" : "card"],
              }),
        }),
        signal: AbortSignal.timeout(15_000),
      },
    );

    const body = (await response.json()) as {
      status?: boolean;
      message?: string;
      data?: { reference?: string; authorization_url?: string };
    };

    if (response.ok !== true || body.status !== true) {
      // Their words, so support can quote them back to the customer and to Paystack.
      throw new Error(body.message ?? `Paystack refused the charge (${response.status}).`);
    }

    return {
      reference: body.data?.reference ?? request.reference,
      redirectUrl: body.data?.authorization_url ?? null,
    };
  }

  verify(rawBody: string, headers: Headers): VerifiedDelivery | null {
    const presented = headers.get("x-paystack-signature");
    if (presented === null) return null;

    const expected = createHmac("sha512", this.secretKey)
      .update(rawBody, "utf8")
      .digest("hex");

    const presentedBytes = Buffer.from(presented, "hex");
    const expectedBytes = Buffer.from(expected, "hex");

    if (presentedBytes.byteLength !== expectedBytes.byteLength) return null;
    if (!timingSafeEqual(presentedBytes, expectedBytes)) return null;

    let payload: Record<string, unknown>;
    try {
      payload = JSON.parse(rawBody) as Record<string, unknown>;
    } catch {
      return null;
    }

    const data = (payload["data"] ?? {}) as Record<string, unknown>;
    const reference = data["reference"];
    if (typeof reference !== "string") return null;

    const authorization = (data["authorization"] ?? {}) as Record<string, unknown>;

    return {
      // Paystack does not send a delivery id, so the event and the transaction id
      // together stand in for one. It has to be stable across their retries, or the
      // unique index would stop deduplicating them.
      deliveryId: `${String(payload["event"] ?? "event")}:${String(data["id"] ?? reference)}`,
      eventName: typeof payload["event"] === "string" ? payload["event"] : "",
      reference,
      status: typeof data["status"] === "string" ? data["status"] : "",
      amountPesewas: pesewasFrom(data["amount"]),
      feePesewas: pesewasFrom(data["fees"]),
      channel: typeof data["channel"] === "string" ? data["channel"] : "",
      accountHint:
        hintFrom(authorization["last4"]) ?? hintFrom(authorization["mobile_money_number"]),
      payload,
    };
  }
}
