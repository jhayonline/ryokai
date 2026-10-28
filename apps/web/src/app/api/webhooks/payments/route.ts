import { unscoped } from "@/server/db.ts";
import { insertIgnoringDuplicate } from "@/server/http/duplicate.ts";
import { paymentProvider } from "@/server/payments/index.ts";
import { respond } from "@/server/http/guard.ts";
import { failure, noContent } from "@/server/http/responses.ts";

/**
 * Receives the payment provider's webhooks.
 *
 * Verifies the signature and writes the delivery down. It credits nothing: this
 * tier's database role cannot move money, and that is exactly what makes a public
 * endpoint safe to expose. The treasury picks the delivery up and settles it.
 *
 * Deliberately not wrapped in the trusted-origin guard. An aggregator is a cross-site
 * caller by definition, and the signature is what authenticates it.
 */
export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    // The raw bytes, before any parsing. Re-serialising a parsed body does not
    // reproduce what was signed, so a handler that parses first can never verify.
    const raw = await request.text();

    const delivery = paymentProvider().verify(raw, request.headers);

    if (delivery === null) {
      // Logged, because a stream of these is either a misconfigured secret or
      // somebody probing for a free-money endpoint, and both are worth knowing.
      console.warn("[payments] rejected a webhook with an invalid signature");
      return failure("forbidden", { message: "Invalid signature." });
    }

    // Answered 204 even when it changes nothing. A provider that gets an error
    // retries, and retries on our own faults are how duplicate deliveries pile up;
    // the unique index is what makes recording one twice harmless.
    await insertIgnoringDuplicate(
      () => unscoped()`
        INSERT INTO payment_events (
          provider, delivery_id, event_name, provider_reference, provider_status,
          amount_pesewas, fee_pesewas, channel, account_hint, payload
        )
        VALUES (
          ${paymentProvider().name}, ${delivery.deliveryId}, ${delivery.eventName},
          ${delivery.reference}, ${delivery.status},
          ${delivery.amountPesewas.toString()}, ${delivery.feePesewas.toString()},
          ${delivery.channel}, ${delivery.accountHint},
          ${JSON.stringify(delivery.payload)}::jsonb
        )
      `,
    );

    return noContent();
  });
}
