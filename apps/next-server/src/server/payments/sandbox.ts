/**
 * A provider that behaves like an aggregator without being one.
 *
 * Exists so the whole money path — start a charge, receive a signed webhook, credit a
 * wallet, resume a suspended environment — can be exercised end to end on a laptop
 * and in CI, with no account, no credentials and no real money.
 *
 * It signs the way the real one does: HMAC over the raw body, compared in constant
 * time. A sandbox whose signature check were a stub would be testing the one thing
 * that must never be stubbed.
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

export class SandboxProvider implements PaymentProvider {
  readonly name = "sandbox";

  constructor(private readonly secret: string) {}

  /**
   * Every channel the platform can represent, including the ones a real aggregator
   * may not have switched on. A sandbox that offered less than production would
   * leave the paths it hid untested; one that offers more makes them reachable in
   * development, which is where a bank transfer flow has to be built before anyone
   * can enable it.
   */
  channels(): readonly Channel[] {
    return [
      { value: "mtn_momo", label: "MTN MoMo", detail: "Approve a prompt on your phone", needsPhone: true },
      { value: "telecel_cash", label: "Telecel Cash", detail: "Approve a prompt on your phone", needsPhone: true },
      { value: "at_money", label: "AT Money", detail: "Approve a prompt on your phone", needsPhone: true },
      { value: "card", label: "Card", detail: "Visa or Mastercard, from a Ghanaian bank or abroad", needsPhone: false },
      { value: "bank_transfer", label: "Bank transfer", detail: "Straight from your bank account", needsPhone: false },
    ];
  }

  start(request: ChargeRequest): Promise<ChargeStarted> {
    // No network call. The reference is ours, and the operator confirms the charge by
    // posting a signed delivery to the webhook — which is exactly what a real
    // aggregator does, just without the phone.
    return Promise.resolve({
      reference: request.reference,
      redirectUrl: `${request.callbackUrl}?reference=${encodeURIComponent(request.reference)}&pending=1`,
    });
  }

  /** The signature a delivery must carry. Exported shape used by the tests. */
  sign(rawBody: string): string {
    return createHmac("sha256", this.secret).update(rawBody, "utf8").digest("hex");
  }

  verify(rawBody: string, headers: Headers): VerifiedDelivery | null {
    const presented = headers.get("x-ryokai-signature");
    if (presented === null) return null;

    const presentedBytes = Buffer.from(presented, "hex");
    const expectedBytes = Buffer.from(this.sign(rawBody), "hex");

    // Length first: timingSafeEqual throws on a mismatch rather than returning false,
    // and a thrown error here would answer an invalid signature with a 500.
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
    const deliveryId = payload["id"];

    if (typeof reference !== "string" || typeof deliveryId !== "string") return null;

    return {
      deliveryId,
      eventName: typeof payload["event"] === "string" ? payload["event"] : "",
      reference,
      status: typeof data["status"] === "string" ? data["status"] : "",
      amountPesewas: pesewasFrom(data["amount"]),
      feePesewas: pesewasFrom(data["fees"]),
      channel: typeof data["channel"] === "string" ? data["channel"] : "",
      accountHint: hintFrom(data["account"]),
      payload,
    };
  }
}
