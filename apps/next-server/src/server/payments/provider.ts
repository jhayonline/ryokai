/**
 * One shape for every way money arrives.
 *
 * The three mobile money networks are channels of a single aggregator, not three
 * integrations: one webhook format, one reconciliation flow, one set of credentials,
 * and no commercial relationship with three telcos to negotiate and maintain. It also
 * keeps Ryokai out of regulated territory — collecting through a licensed aggregator
 * avoids becoming a payment service provider in the eyes of the Bank of Ghana.
 *
 * Going direct to a telco is a decision to make later, from revenue data. When it
 * comes, it arrives as another implementation of this interface rather than as a
 * rewrite of everything that touches money.
 */

import type { PaymentChannel } from "@ryokai/contracts";

/** What a customer asked to do. */
export interface ChargeRequest {
  readonly reference: string;
  readonly amountPesewas: bigint;
  readonly channel: PaymentChannel;
  readonly email: string;
  /** The paying number, for mobile money. Providers want it in local format. */
  readonly phone?: string | undefined;
  /** Where to send them back to once they are done. */
  readonly callbackUrl: string;
}

/** Where to send the customer to finish paying. */
export interface ChargeStarted {
  readonly reference: string;
  /** The provider's hosted page. Null when the charge completes without one. */
  readonly redirectUrl: string | null;
}

/**
 * A delivery, once its signature has been verified.
 *
 * Deliberately flat and provider-neutral: everything downstream works on this, so
 * adding an aggregator does not ripple into the treasury.
 */
export interface VerifiedDelivery {
  readonly deliveryId: string;
  readonly eventName: string;
  readonly reference: string;
  /** The provider's own word for the outcome, kept verbatim for support. */
  readonly status: string;
  readonly amountPesewas: bigint;
  readonly feePesewas: bigint;
  readonly channel: string;
  readonly accountHint: string | null;
  readonly payload: unknown;
}

/** One way to pay, as it should be offered to a person. */
export interface Channel {
  readonly value: PaymentChannel;
  readonly label: string;
  /** What this is, in the words of somebody deciding which to press. */
  readonly detail: string;
  /** Mobile money needs the paying number; a card and a bank transfer do not. */
  readonly needsPhone: boolean;
}

export interface PaymentProvider {
  readonly name: string;

  /**
   * What this deployment can actually settle.
   *
   * Declared by the provider rather than listed in the interface, because the answer
   * depends on the aggregator and the market it is operating in — Paystack settles
   * mobile money and cards for a Ghanaian merchant, and bank transfer only in some
   * countries. Offering a method that will fail at the last step is worse than not
   * offering it: the customer has already decided to pay by then.
   */
  channels(): readonly Channel[];

  /** Begins a charge and says where to send the customer. */
  start(request: ChargeRequest): Promise<ChargeStarted>;

  /**
   * Checks a webhook against the raw bytes the provider signed.
   *
   * Takes the raw body, never a parsed object: re-serialising parsed JSON does not
   * reproduce the bytes that were signed, so a handler that parses first can never
   * verify anything. This is the single control that cannot be deferred — an
   * unverified top-up webhook is a free-money endpoint for anyone who finds the URL.
   */
  verify(rawBody: string, headers: Headers): VerifiedDelivery | null;
}

/** Pesewas from a provider's minor-unit integer, which is what they all quote. */
export function pesewasFrom(value: unknown): bigint {
  if (typeof value === "bigint") return value;
  if (typeof value === "number" && Number.isInteger(value)) return BigInt(value);
  if (typeof value === "string" && /^\d+$/.test(value)) return BigInt(value);
  return 0n;
}

/** The last four digits of a number, and never more than that. */
export function hintFrom(account: unknown): string | null {
  if (typeof account !== "string" || account.length < 4) return null;
  return `••${account.slice(-4)}`;
}
