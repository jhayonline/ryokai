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
  type ChargeRequest,
  type ChargeStarted,
  type PaymentProvider,
  type VerifiedDelivery,
} from "./provider.ts";

/** What Paystack calls the three networks. */
const CHANNEL_CODE: Record<string, string> = {
  mtn_momo: "mtn",
  telecel_cash: "vod",
  at_money: "atl",
  card: "card",
};

export class PaystackProvider implements PaymentProvider {
  readonly name = "paystack";

  constructor(private readonly secretKey: string) {}

  async start(request: ChargeRequest): Promise<ChargeStarted> {
    const mobileMoney =
      request.channel !== "card" && request.phone !== undefined && request.phone !== "";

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
                  provider: CHANNEL_CODE[request.channel] ?? "mtn",
                },
              }
            : { channels: ["card"] }),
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
