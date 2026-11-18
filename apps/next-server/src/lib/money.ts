/**
 * Cedis, and the published price list.
 *
 * Separate from `server/usage.ts` because that module opens a database connection
 * and these are pure functions over the generated rate table. The marketing page
 * quotes real prices; it has no business holding a connection pool to do it.
 */

import { RATES, type BillableResource } from "@ryokai/contracts";

/** A millionth of a pesewa, and a hundred pesewas to the cedi. */
const MICROPESEWAS_PER_CEDI = 100_000_000n;

/** Minutes in the 30-day month every per-minute rate is anchored on. */
const MINUTES_PER_MONTH = 30n * 24n * 60n;

/**
 * Micropesewas as cedis.
 *
 * Four decimal places under a cedi, two above it. A platform that showed a running
 * environment as "₵0.00" for its first quarter of an hour would look broken, and one
 * that showed "₵412.3871" would look like it could not count.
 */
export function cedis(micropesewas: bigint): string {
  const whole = micropesewas / MICROPESEWAS_PER_CEDI;
  const places = whole === 0n ? 4 : 2;

  // Integer arithmetic throughout: the money path has no floating point in it, and a
  // display helper is no exception — a figure a customer reads is a figure they will
  // quote back.
  const scale = 10n ** BigInt(places);
  const scaled = (micropesewas * scale) / MICROPESEWAS_PER_CEDI;
  const sign = scaled < 0n ? "-" : "";
  const absolute = scaled < 0n ? -scaled : scaled;

  const major = absolute / scale;
  const minor = (absolute % scale).toString().padStart(places, "0");

  return `${sign}₵${major.toLocaleString("en-GH")}.${minor}`;
}

/** How a quoted unit reads on the page. */
const QUOTED_LABELS: Record<string, string> = {
  month: "month",
  minute: "minute",
  gb_month: "GB-month",
  gb: "GB",
};

export interface QuotedRate {
  readonly resource: BillableResource;
  readonly shape: string | null;
  /** The price, in cedis, for one of {@link quotedPer}. */
  readonly price: string;
  readonly quotedPer: string;
  readonly metered: boolean;
  readonly note: string | null;
}

/**
 * The published price list, quoted the way a person would ask for it.
 *
 * Each rate is quoted in its own unit rather than all of them per month. Quoting
 * everything monthly turned a build minute into "₵1,296.00 / month", which nobody
 * buys, and storage into "₵0.0000 / GB-minute", which is four leading zeros and no
 * information. The contract says how each rate is quoted; this only converts.
 */
export function priceList(): readonly QuotedRate[] {
  return RATES.map((rate) => {
    const perMonth = rate.quotedPer.includes("month");
    const micropesewas = BigInt(rate.micropesewas) * (perMonth ? MINUTES_PER_MONTH : 1n);

    return {
      resource: rate.resource,
      shape: rate.shape,
      price: cedis(micropesewas),
      quotedPer: QUOTED_LABELS[rate.quotedPer] ?? rate.quotedPer,
      metered: rate.metered,
      note: rate.note,
    };
  });
}

/** What one minute of a named size costs, for the live meter on the landing page. */
export function computeRatePerMinute(shape: string): bigint {
  const rate = RATES.find(
    (entry) => entry.resource === "process_compute" && entry.shape === shape,
  );
  return BigInt(rate?.micropesewas ?? 0);
}
