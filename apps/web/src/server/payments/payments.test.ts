/**
 * The control that cannot be deferred.
 *
 * An unverified top-up webhook is a free-money endpoint for anyone who finds the URL,
 * and it is the most exploited gap in homegrown billing systems. These tests exist to
 * make sure that nothing — a refactor, a provider swap, a convenient early return —
 * quietly turns the check off.
 */

import { describe, expect, test } from "bun:test";
import { PaystackProvider } from "./paystack.ts";
import { SandboxProvider } from "./sandbox.ts";
import { hintFrom, pesewasFrom } from "./provider.ts";

const SECRET = "a-secret-that-is-long-enough";
const sandbox = new SandboxProvider(SECRET);

function delivery(overrides: Record<string, unknown> = {}): string {
  return JSON.stringify({
    id: "dlv-1",
    event: "charge.success",
    data: {
      reference: "ryokai-top-up-1",
      status: "success",
      amount: 1000,
      fees: 19,
      channel: "mobile_money",
      account: "0244123456",
      ...overrides,
    },
  });
}

function signed(body: string): Headers {
  return new Headers({ "x-ryokai-signature": sandbox.sign(body) });
}

describe("a signed delivery", () => {
  test("is accepted and flattened to one shape", () => {
    const body = delivery();
    const verified = sandbox.verify(body, signed(body));

    expect(verified).not.toBeNull();
    expect(verified?.reference).toBe("ryokai-top-up-1");
    expect(verified?.status).toBe("success");
    expect(verified?.amountPesewas).toBe(1000n);
    expect(verified?.feePesewas).toBe(19n);
  });

  test("never carries a whole account number", () => {
    // Enough to recognise your own payment, not enough to be worth stealing.
    const body = delivery();
    const verified = sandbox.verify(body, signed(body));

    expect(verified?.accountHint).toBe("••3456");
    expect(JSON.stringify(verified?.accountHint)).not.toContain("0244");
  });
});

describe("an unsigned or forged delivery", () => {
  test("is refused when the header is missing", () => {
    expect(sandbox.verify(delivery(), new Headers())).toBeNull();
  });

  test("is refused when the signature is wrong", () => {
    const body = delivery();
    const forged = new Headers({ "x-ryokai-signature": "00".repeat(32) });
    expect(sandbox.verify(body, forged)).toBeNull();
  });

  test("is refused when the body was changed after signing", () => {
    // The attack this exists to stop: a real delivery for ₵10, replayed with the
    // amount raised. The signature is over the bytes, so it no longer matches.
    const original = delivery({ amount: 1000 });
    const headers = signed(original);
    const tampered = delivery({ amount: 100_000_000 });

    expect(sandbox.verify(tampered, headers)).toBeNull();
  });

  test("is refused when the signature is a different length", () => {
    // timingSafeEqual throws on a length mismatch rather than returning false, so an
    // endpoint that did not check first would answer a forged signature with a 500 —
    // which is both a wrong answer and a signal that the guess was interesting.
    const body = delivery();
    expect(() => sandbox.verify(body, new Headers({ "x-ryokai-signature": "ab" }))).not.toThrow();
    expect(sandbox.verify(body, new Headers({ "x-ryokai-signature": "ab" }))).toBeNull();
  });

  test("is refused when the body is not JSON, even if correctly signed", () => {
    const body = "not json at all";
    expect(sandbox.verify(body, signed(body))).toBeNull();
  });
});

describe("paystack", () => {
  const paystack = new PaystackProvider(SECRET);

  test("verifies its own signature scheme", () => {
    // HMAC-SHA512 over the raw body, which is what they document.
    const body = JSON.stringify({
      event: "charge.success",
      data: { id: 77, reference: "ryokai-2", status: "success", amount: 5000, fees: 75 },
    });

    const signature = new Bun.CryptoHasher("sha512", SECRET).update(body).digest("hex");
    const verified = paystack.verify(body, new Headers({ "x-paystack-signature": signature }));

    expect(verified?.reference).toBe("ryokai-2");
    expect(verified?.amountPesewas).toBe(5000n);
  });

  test("gives a retried delivery the same id", () => {
    // Paystack sends no delivery id, so one is derived. It has to be stable across
    // their retries or the unique index would stop deduplicating them, and a retry
    // would credit a second time.
    const body = JSON.stringify({
      event: "charge.success",
      data: { id: 77, reference: "ryokai-2", status: "success", amount: 5000 },
    });
    const signature = new Bun.CryptoHasher("sha512", SECRET).update(body).digest("hex");
    const headers = new Headers({ "x-paystack-signature": signature });

    const first = paystack.verify(body, headers);
    const second = paystack.verify(body, headers);

    expect(first?.deliveryId).toBe(second?.deliveryId ?? "");
    expect(first?.deliveryId).toBe("charge.success:77");
  });

  test("rejects a delivery signed with the wrong key", () => {
    const body = JSON.stringify({ event: "charge.success", data: { reference: "x" } });
    const wrong = new Bun.CryptoHasher("sha512", "not-the-key").update(body).digest("hex");

    expect(paystack.verify(body, new Headers({ "x-paystack-signature": wrong }))).toBeNull();
  });
});

describe("amounts", () => {
  test("come across as integers or not at all", () => {
    // No floating point in the money path, including the edge where it arrives.
    expect(pesewasFrom(1000)).toBe(1000n);
    expect(pesewasFrom("1000")).toBe(1000n);
    expect(pesewasFrom(10.5)).toBe(0n);
    expect(pesewasFrom("ten")).toBe(0n);
    expect(pesewasFrom(null)).toBe(0n);
  });

  test("an unreadable account is no hint rather than a bad one", () => {
    expect(hintFrom("123")).toBeNull();
    expect(hintFrom(null)).toBeNull();
    expect(hintFrom("0244123456")).toBe("••3456");
  });
});

describe("what a deployment can offer", () => {
  test("paystack offers mobile money and cards, and not bank transfer", () => {
    // A Ghanaian Paystack account settles mobile money and cards. Bank transfer is a
    // channel Paystack runs in other markets, so offering it here would fail at the
    // last step — after the customer has already decided to pay.
    const offered = new PaystackProvider(SECRET).channels().map((channel) => channel.value);

    expect(offered).toContain("card");
    expect(offered).toContain("mtn_momo");
    expect(offered).not.toContain("bank_transfer");
  });

  test("a card does not ask for a phone number", () => {
    // Mobile money needs the number the money sits on. A card does not, and asking
    // for one we would never use is a question with no purpose.
    const card = new PaystackProvider(SECRET)
      .channels()
      .find((channel) => channel.value === "card");

    expect(card?.needsPhone).toBe(false);
    expect(card?.detail).toContain("Ghanaian bank");
  });

  test("the sandbox offers everything the platform can represent", () => {
    // Including channels a real aggregator may not have switched on. A sandbox that
    // offered less than production would leave those paths unreachable in
    // development, which is where they have to be built before anyone enables them.
    const offered = sandbox.channels().map((channel) => channel.value);

    expect(offered).toContain("bank_transfer");
    expect(offered.length).toBeGreaterThanOrEqual(
      new PaystackProvider(SECRET).channels().length,
    );
  });
});
