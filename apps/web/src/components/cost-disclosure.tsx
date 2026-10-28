import { cedis, computeRatePerMinute } from "@/lib/money.ts";

/** Minutes in the 30-day month every per-minute rate is anchored on. */
const MINUTES_PER_MONTH = 30n * 24n * 60n;
const MINUTES_PER_DAY = 24n * 60n;
const MICRO_PER_PESEWA = 1_000_000n;

/** A gigabyte of disk, per minute. Charged whether or not anything is running. */
const STORAGE_MICRO_PER_GB_MINUTE = 3_472n;

/** What a build costs per minute, and how long one typically takes. */
const BUILD_MICRO_PER_MINUTE = 3_000_000n;
const TYPICAL_BUILD_MINUTES = 3n;

/**
 * What this will cost, before it is deployed.
 *
 * A real screen rather than a link to a pricing page, and it leads with the part
 * nobody else puts in front of a customer: an application that is asleep still pays
 * for its disk. A sleeping environment can drain a wallet to zero with no traffic at
 * all, and if that is discovered from a balance rather than from here, it will be
 * received as a hidden charge — correctly.
 */
export function CostDisclosure({
  size,
  storageGb = 1n,
  balancePesewas,
}: {
  size: string;
  storageGb?: bigint;
  balancePesewas: bigint | null;
}) {
  const computeMinute = computeRatePerMinute(size);
  const storageMinute = STORAGE_MICRO_PER_GB_MINUTE * storageGb;

  const awakeMonth = computeMinute * MINUTES_PER_MONTH;
  const storageMonth = storageMinute * MINUTES_PER_MONTH;
  const asleepDay = storageMinute * MINUTES_PER_DAY;

  // Running around the clock: the honest upper bound, not a hopeful one.
  const worstMonth = awakeMonth + storageMonth;

  const daysFunded =
    balancePesewas === null || asleepDay === 0n
      ? null
      : (balancePesewas * MICRO_PER_PESEWA) / asleepDay;

  return (
    <div className="plate bg-paper p-5">
      <h3 className="text-[1.0625rem] font-semibold">What this will cost</h3>

      <dl className="mt-4 divide-y divide-rule-soft border-y border-rule-soft">
        <Line
          term={`Compute, ${size}, running`}
          value={`${cedis(awakeMonth)} / month`}
          note="counted by the minute; a minute nobody used is not charged"
        />
        <Line
          term={`Storage, ${storageGb} GB`}
          value={`${cedis(storageMonth)} / month`}
          note="charged while the application is asleep"
          charging
        />
        <Line
          term="This build"
          value={`about ${cedis(BUILD_MICRO_PER_MINUTE * TYPICAL_BUILD_MINUTES)}`}
          note="around three minutes at ₵0.03 a minute"
        />
      </dl>

      <div className="mt-4 rounded-lg border border-charge/30 bg-charge-wash p-3.5">
        <p className="text-[0.9375rem] font-semibold text-charge">
          Asleep, this still costs {cedis(asleepDay)} a day
        </p>
        <p className="mt-1 max-w-[52ch] text-[0.9375rem] leading-relaxed text-ink-soft">
          Compute stops when nobody is using it. The disk does not — it is still there,
          holding your data, and it is still charged.
          {daysFunded !== null && (
            <>
              {" "}
              Your balance covers about {daysFunded.toString()} days of that even if the
              application never wakes up.
            </>
          )}
        </p>
      </div>

      <p className="mt-3 text-[0.8125rem] text-ink-faint">
        Busy around the clock, the most this could reach is {cedis(worstMonth)} a month.
        Set a spending limit if you want a ceiling that stops it.
      </p>
    </div>
  );
}

function Line({
  term,
  value,
  note,
  charging,
}: {
  term: string;
  value: string;
  note: string;
  charging?: boolean;
}) {
  return (
    <div className="flex flex-wrap items-baseline gap-x-4 gap-y-1 py-2.5">
      <dt className="min-w-0 flex-1">
        <span className="block text-[0.9375rem]">{term}</span>
        <span className="mt-0.5 block text-[0.8125rem] text-ink-faint">{note}</span>
      </dt>
      <dd
        className={`shrink-0 font-mono text-[0.9375rem] tabular-nums ${
          charging === true ? "text-charge" : "text-ink"
        }`}
      >
        {value}
      </dd>
    </div>
  );
}
