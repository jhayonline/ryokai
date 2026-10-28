/**
 * What a workspace has used, and what it would cost.
 *
 * Nothing here charges anything — there is no wallet yet. These are the numbers a
 * pilot user looks at to find out what their month would have come to, which is the
 * point of metering before billing: a pricing assumption corrected now costs an
 * apology, and the same assumption corrected after the money moves costs a refund.
 *
 * Every figure is derived from `usage_ticks`, which carries the rate applied at the
 * time of accrual. So a reprice changes what the next minute costs and never what a
 * past minute cost, and this file does no pricing of its own: it sums what the meter
 * already decided.
 */

import { type BillableResource } from "@ryokai/contracts";
import { withScope } from "./db.ts";

// Re-exported rather than defined here: the marketing page quotes the same prices and
// must not pull a database connection in to do it.
export { cedis, priceList, type QuotedRate } from "@/lib/money.ts";

/**
 * How recent "now" is, for the burn rate.
 *
 * Long enough that one replica stopping does not swing the figure, short enough that
 * it still describes the present. The meter accrues on a 30-second pass and does not
 * write the minute in progress, so anything under about five minutes would mostly
 * measure the meter's own cadence.
 */
const BURN_WINDOW_MINUTES = 15;

export interface ResourceUsage {
  readonly resource: BillableResource;
  readonly shape: string | null;
  readonly unit: string;
  /** Units counted — minutes, for everything metered today. */
  readonly quantity: bigint;
  readonly micropesewas: bigint;
}

export interface EnvironmentUsage {
  readonly environmentId: string;
  readonly projectName: string;
  readonly environmentName: string;
  readonly micropesewas: bigint;
  readonly computeMinutes: bigint;
  readonly buildMinutes: bigint;
}

export interface UsageSummary {
  /** First minute of the current calendar month, UTC. */
  readonly monthStart: Date;
  readonly monthEnd: Date;
  readonly minutesElapsed: number;
  readonly minutesRemaining: number;

  readonly monthToDateMicropesewas: bigint;
  readonly byResource: readonly ResourceUsage[];
  readonly byEnvironment: readonly EnvironmentUsage[];

  /**
   * Micropesewas per minute over the last {@link BURN_WINDOW_MINUTES}.
   *
   * Null when the window holds no ticks at all, which is different from zero: an
   * account with nothing running burns zero, and an account whose meter has stopped
   * burns an unknown amount. Showing the second as the first would be a dashboard
   * quietly reporting good news about a broken platform.
   */
  readonly burnPerMinute: bigint | null;

  /**
   * What the month comes to if nothing changes: what has accrued, plus the current
   * burn for every minute left.
   *
   * Deliberately not a straight-line extrapolation of the month so far. An
   * environment created yesterday would otherwise project as though it had been
   * running since the first, which understates it; one deleted yesterday would
   * project as though it were still running, which overstates it. "If nothing
   * changes" is both honest and the question someone actually has.
   */
  readonly projectedMicropesewas: bigint | null;
}

/** Start of the UTC month containing `at`, and the start of the next one. */
function monthBounds(at: Date): { start: Date; end: Date } {
  const start = new Date(Date.UTC(at.getUTCFullYear(), at.getUTCMonth(), 1));
  const end = new Date(Date.UTC(at.getUTCFullYear(), at.getUTCMonth() + 1, 1));
  return { start, end };
}

/** Postgres returns `sum(bigint)` as numeric, which arrives as a string. */
function toBigInt(value: string | number | null): bigint {
  if (value === null) return 0n;
  // `numeric` has no fractional part here — every amount is an integer count of
  // micropesewas — but a cast through Number would lose precision above 2^53, which
  // a month of a busy workspace will exceed.
  return BigInt(String(value).split(".")[0] ?? "0");
}

export async function usageSummary(
  workspaceId: string,
  userId: string,
  now: Date = new Date(),
): Promise<UsageSummary> {
  const { start, end } = monthBounds(now);

  const minutesElapsed = Math.max(0, Math.floor((now.getTime() - start.getTime()) / 60_000));
  const minutesRemaining = Math.max(0, Math.floor((end.getTime() - now.getTime()) / 60_000));

  const burnFrom = new Date(now.getTime() - BURN_WINDOW_MINUTES * 60_000);

  const [byResource, byEnvironment, burn] = await withScope(
    { workspaceId, userId },
    async (tx) => {
      const resources = await tx<
        {
          resource: BillableResource;
          shape: string | null;
          unit: string;
          quantity: string;
          micropesewas: string;
        }[]
      >`
        SELECT t.resource, t.shape, t.unit,
               sum(t.quantity)            AS quantity,
               sum(t.amount_micropesewas) AS micropesewas
        FROM usage_ticks t
        WHERE t.minute_start >= ${start} AND t.minute_start < ${end}
        GROUP BY t.resource, t.shape, t.unit
        ORDER BY sum(t.amount_micropesewas) DESC
      `;

      // Joined to names so the breakdown reads as "production of Site" rather than a
      // UUID. Soft-deleted environments are kept: usage they accrued this month is
      // still part of this month's bill, and dropping them would make the rows stop
      // adding up to the total.
      const environments = await tx<
        {
          environmentId: string;
          projectName: string;
          environmentName: string;
          micropesewas: string;
          computeMinutes: string;
          buildMinutes: string;
        }[]
      >`
        SELECT t.environment_id AS environment_id,
               p.name           AS project_name,
               e.name           AS environment_name,
               sum(t.amount_micropesewas) AS micropesewas,
               sum(CASE WHEN t.resource = 'process_compute' THEN t.quantity ELSE 0 END)
                 AS compute_minutes,
               sum(CASE WHEN t.resource = 'build_minutes' THEN t.quantity ELSE 0 END)
                 AS build_minutes
        FROM usage_ticks t
        JOIN environments e ON e.id = t.environment_id
        JOIN projects p ON p.id = e.project_id
        WHERE t.minute_start >= ${start} AND t.minute_start < ${end}
          AND t.environment_id IS NOT NULL
        GROUP BY t.environment_id, p.name, e.name
        ORDER BY sum(t.amount_micropesewas) DESC
      `;

      const [recent] = await tx<{ micropesewas: string | null; ticks: string }[]>`
        SELECT sum(t.amount_micropesewas) AS micropesewas, count(*)::text AS ticks
        FROM usage_ticks t
        WHERE t.minute_start >= ${burnFrom}
      `;

      return [resources, environments, recent] as const;
    },
  );

  const monthToDateMicropesewas = byResource.reduce(
    (total, row) => total + toBigInt(row.micropesewas),
    0n,
  );

  const burnPerMinute =
    burn === undefined || Number(burn.ticks) === 0
      ? null
      : toBigInt(burn.micropesewas) / BigInt(BURN_WINDOW_MINUTES);

  const projectedMicropesewas =
    burnPerMinute === null
      ? null
      : monthToDateMicropesewas + burnPerMinute * BigInt(minutesRemaining);

  return {
    monthStart: start,
    monthEnd: end,
    minutesElapsed,
    minutesRemaining,
    monthToDateMicropesewas,
    byResource: byResource.map((row) => ({
      resource: row.resource,
      shape: row.shape,
      unit: row.unit,
      quantity: toBigInt(row.quantity),
      micropesewas: toBigInt(row.micropesewas),
    })),
    byEnvironment: byEnvironment.map((row) => ({
      environmentId: row.environmentId,
      projectName: row.projectName,
      environmentName: row.environmentName,
      micropesewas: toBigInt(row.micropesewas),
      computeMinutes: toBigInt(row.computeMinutes),
      buildMinutes: toBigInt(row.buildMinutes),
    })),
    burnPerMinute,
    projectedMicropesewas,
  };
}
