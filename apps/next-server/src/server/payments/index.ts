/**
 * Which provider this deployment uses.
 *
 * Paystack when a secret key is configured, the sandbox otherwise. Chosen once at
 * startup rather than per request, so a deployment cannot be half on one and half on
 * the other — and so the webhook endpoint verifies against the same secret the charge
 * was started with.
 */

import { PaystackProvider } from "./paystack.ts";
import { SandboxProvider } from "./sandbox.ts";
import type { PaymentProvider } from "./provider.ts";

let cached: PaymentProvider | null = null;

export function paymentProvider(): PaymentProvider {
  if (cached !== null) return cached;

  const paystack = process.env["PAYSTACK_SECRET_KEY"] ?? "";
  if (paystack !== "") {
    cached = new PaystackProvider(paystack);
    return cached;
  }

  // Development and CI. The secret still has to exist: a sandbox that accepted
  // unsigned deliveries would be exercising a different system from the real one, and
  // the signature check is precisely the part worth exercising.
  const secret = process.env["PAYMENTS_SANDBOX_SECRET"] ?? "";
  if (secret === "") {
    throw new Error(
      "Neither PAYSTACK_SECRET_KEY nor PAYMENTS_SANDBOX_SECRET is set, so payments cannot be verified.",
    );
  }

  cached = new SandboxProvider(secret);
  return cached;
}

/** Only for tests, which need a fresh choice per case. */
export function resetPaymentProvider(): void {
  cached = null;
}

export type { PaymentProvider, VerifiedDelivery, ChargeRequest } from "./provider.ts";
