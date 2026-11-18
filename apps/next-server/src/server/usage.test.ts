/**
 * The arithmetic a customer reads.
 *
 * Formatting is tested as carefully as accrual because a figure shown on a billing
 * page is a figure someone will quote back. A rounding slip here is indistinguishable
 * from a metering bug to the person looking at it.
 */

import { describe, expect, test } from "bun:test";
import { cedis, priceList } from "./usage.ts";

const CEDI = 100_000_000n;

describe("cedis", () => {
  test("shows four places under a cedi and two above", () => {
    // A nano minute is 0.069 pesewas. An environment in its first quarter of an hour
    // has spent a fraction of a pesewa, and "₵0.00" would make the platform look
    // broken rather than cheap.
    // Truncated, not rounded: 0.00069444 cedis reads as ₵0.0006.
    expect(cedis(69_444n)).toBe("₵0.0006");
    expect(cedis(CEDI)).toBe("₵1.00");
    expect(cedis(CEDI * 412n + CEDI / 2n)).toBe("₵412.50");
  });

  test("truncates rather than rounding up", () => {
    // Rounding a displayed figure up would show a customer more than they have
    // accrued. Under a prepaid model that is the direction that gets noticed.
    expect(cedis(CEDI + CEDI / 100n - 1n)).toBe("₵1.00");
    expect(cedis(CEDI * 2n - 1n)).toBe("₵1.99");
  });

  test("keeps precision past what a double can hold", () => {
    // A busy month exceeds 2^53 micropesewas. Formatting through Number would quietly
    // start lying at about ninety million cedis — far away, but the kind of bug that
    // is impossible to find once it matters.
    const huge = 90_071_992_547_409_910n;
    expect(cedis(huge)).toBe("₵900,719,925.47");
  });

  test("handles zero and a negative adjustment", () => {
    expect(cedis(0n)).toBe("₵0.0000");
    expect(cedis(-CEDI * 5n)).toBe("-₵5.00");
  });
});

describe("the price list", () => {
  test("quotes each rate in its own unit", () => {
    const by = (resource: string, shape: string | null = null) =>
      priceList().find((rate) => rate.resource === resource && rate.shape === shape);

    // Compute monthly. ₵29.99 rather than ₵30.00 because the per-minute rate is an
    // integer number of micropesewas — the published figure is what a month would
    // actually be charged, not the round number it was derived from.
    expect(by("process_compute", "nano")?.price).toBe("₵29.99");
    expect(by("process_compute", "nano")?.quotedPer).toBe("month");
    expect(by("process_compute", "large")?.price).toBe("₵479.99");

    // A build minute is quoted per minute. Quoting it monthly made it "₵1,296.00",
    // which is not a thing anyone buys.
    expect(by("build_minutes")?.price).toBe("₵0.0300");
    expect(by("build_minutes")?.quotedPer).toBe("minute");

    // And storage per GB-month, not per GB-minute — which read as ₵0.0000. ₵1.49 for
    // the same reason nano compute reads ₵29.99: the quoted figure is the integer
    // per-minute rate multiplied out, not the round number behind it.
    expect(by("persistent_volume")?.price).toBe("₵1.49");
    expect(by("persistent_volume")?.quotedPer).toBe("GB-month");

    expect(by("egress_bandwidth")?.price).toBe("₵0.6000");
    expect(by("egress_bandwidth")?.quotedPer).toBe("GB");
  });

  test("marks what is published but not yet counted", () => {
    const list = priceList();

    expect(list.filter((rate) => rate.metered).length).toBeGreaterThan(0);

    // Volumes, managed databases, egress and reserved capacity are priced so the
    // pre-deploy disclosure can be complete, and flagged so the page does not imply
    // they are being counted.
    const unmetered = list.filter((rate) => !rate.metered).map((rate) => rate.resource);
    expect(unmetered).toContain("persistent_volume");
    expect(unmetered).toContain("egress_bandwidth");
  });
});
