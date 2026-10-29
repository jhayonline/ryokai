/**
 * Sleep, and what waking costs.
 *
 * Three questions, which a customer asks in this order: is my application asleep
 * right now, how long will the next visitor wait, and can I pay for that not to
 * happen. This answers all three from recorded measurements — the warden writes every
 * sleep and every wake, so nothing here estimates anything.
 *
 * The published figures are read from `wake_latency_stats`, which the warden
 * aggregates across the whole platform. The marketing page and the console read the
 * same row, because the alternative is two numbers that drift until the public one is
 * the flattering one.
 */

import { withScope, unscoped } from "./db.ts";
import { record } from "./audit.ts";

/** Why an environment will not sleep, in the words a customer would use. */
const BLOCKER_PROSE: Record<string, string> = {
  eligible: "Sleeps when idle.",
  not_web: "Background processes do not sleep — nothing wakes them.",
  replica_floor: "Held awake by a replica floor above zero.",
  always_warm: "Always warm, because you are paying to keep it that way.",
  profile_disabled: "Sleep is switched off for this environment.",
};

export interface EnvironmentSleep {
  readonly blocker: string;
  /** The blocker explained, for showing instead of the enum. */
  readonly explanation: string;
  readonly reserved: boolean;
  readonly idleThresholdSeconds: number;
  /** The size the web process runs at, which is what always-warm is priced on. */
  readonly size: string;
  /** What the build detected, for looking the published figure up. Null if nothing. */
  readonly framework: string | null;

  /** When the current sleep began, or null if the application is awake. */
  readonly asleepSince: Date | null;

  /** This environment's own measured wakes, newest first. */
  readonly recentWakes: readonly MeasuredWake[];
  /** The slowest and the middling of them, or null below two measurements. */
  readonly p50Ms: number | null;
  readonly p95Ms: number | null;
}

export interface MeasuredWake {
  readonly sleptAt: Date;
  readonly wokeAt: Date;
  readonly trigger: string;
  /** Null when the pod came back and never answered: not a fast wake, no wake. */
  readonly latencyMs: number | null;
}

/** How far back an environment's own wake history is read. */
const HISTORY_DAYS = 7;

export async function environmentSleep(
  workspaceId: string,
  userId: string,
  environmentId: string,
): Promise<EnvironmentSleep | null> {
  return withScope({ workspaceId, userId }, async (tx) => {
    const [state] = await tx<
      {
        blocker: string;
        reserved: boolean;
        idleThresholdSeconds: number;
        size: string;
        framework: string | null;
        asleepSince: Date | null;
      }[]
    >`
      SELECT e.sleep_blocker::text AS blocker,
             coalesce(ps.reserved, false) AS reserved,
             coalesce(rp.idle_threshold_seconds, 0) AS idle_threshold_seconds,
             coalesce(ps.size::text, 'nano') AS size,
             (SELECT d.framework::text FROM deployments d
               WHERE d.environment_id = e.id AND d.status = 'live'
               ORDER BY d.finished_at DESC NULLS LAST
               LIMIT 1) AS framework,
             (SELECT slept_at FROM sleep_windows w
               WHERE w.environment_id = e.id AND w.woke_at IS NULL
               LIMIT 1) AS asleep_since
      FROM environments e
      LEFT JOIN revisions rev ON rev.id = e.active_revision_id
      LEFT JOIN runtime_profiles rp ON rp.id = rev.runtime_profile_id
      LEFT JOIN process_specs ps
             ON ps.runtime_profile_id = rp.id AND ps.process_type = 'web'
      WHERE e.id = ${environmentId} AND e.deleted_at IS NULL
    `;

    if (state === undefined) return null;

    const wakes = await tx<MeasuredWake[]>`
      SELECT slept_at, woke_at, wake_trigger::text AS trigger, wake_latency_ms AS latency_ms
      FROM sleep_windows
      WHERE environment_id = ${environmentId}
        AND woke_at IS NOT NULL
        AND slept_at >= now() - make_interval(days => ${HISTORY_DAYS})
      ORDER BY woke_at DESC
      LIMIT 20
    `;

    // Only the wakes somebody waited through. A deploy wake had nobody waiting on it,
    // and counting it would improve the figure without improving the experience.
    const measured = wakes
      .filter((wake) => wake.trigger === "request" && wake.latencyMs !== null)
      .map((wake) => wake.latencyMs as number)
      .sort((a, b) => a - b);

    return {
      blocker: state.blocker,
      explanation: BLOCKER_PROSE[state.blocker] ?? "Sleep eligibility is being worked out.",
      reserved: state.reserved,
      idleThresholdSeconds: state.idleThresholdSeconds,
      size: state.size,
      framework: state.framework,
      asleepSince: state.asleepSince,
      recentWakes: wakes,
      // Below two measurements there is no distribution, only a reading. Showing one
      // number twice, labelled p50 and p95, would dress a single sample up as data.
      p50Ms: measured.length < 2 ? null : quantile(measured, 0.5),
      p95Ms: measured.length < 2 ? null : quantile(measured, 0.95),
    };
  });
}

/**
 * Nearest-rank, and deliberately the same rule the warden uses.
 *
 * An interpolating percentile would report a wake latency nobody ever measured, which
 * is a strange thing to publish about a number whose whole appeal is that it was
 * measured.
 */
function quantile(sorted: readonly number[], q: number): number {
  const rank = Math.ceil(sorted.length * q);
  const index = Math.min(Math.max(rank - 1, 0), sorted.length - 1);
  return sorted[index] as number;
}

export interface PublishedWakeLatency {
  readonly framework: string;
  readonly measured: number;
  readonly p50Ms: number;
  readonly p95Ms: number;
  readonly windowStart: Date;
  readonly windowEnd: Date;
}

/**
 * The platform's own cold-start figures.
 *
 * Unscoped because there is nothing to scope: the warden has already aggregated
 * across every workspace and the rows carry no workspace, no environment and no
 * customer. Published figures are public, which is why this is the one read in the
 * application that steps outside row-level security without a workspace in hand.
 *
 * Returns null when the figures cannot be read at all, which the public page needs to
 * tell apart from an empty list. An empty list means nothing has been measured yet
 * and is worth saying out loud; a failed read means we do not know, and a page that
 * renders "not enough wakes measured" during a database outage would be stating
 * something it has no way of knowing. The landing page is also the page that most
 * needs to stay up when the database is down, since it is where people arrive.
 */
export async function publishedWakeLatency(): Promise<
  readonly PublishedWakeLatency[] | null
> {
  try {
    const sql = unscoped();

    return await sql<PublishedWakeLatency[]>`
      SELECT framework, measured, p50_ms, p95_ms, window_start, window_end
      FROM wake_latency_stats
      ORDER BY measured DESC, framework
    `;
  } catch (error) {
    // Logged rather than swallowed. Degrading quietly is right for the page and wrong
    // for whoever has to work out why the figures stopped appearing.
    console.error("could not read the published wake latencies", error);
    return null;
  }
}

/**
 * Buys or cancels always-warm for an environment's web process.
 *
 * Charged at the same per-minute rate as the compute it replaces, which is the honest
 * price: the customer is buying the absence of a cold start, not a bigger pod. The
 * difference is that it is charged while nobody is visiting.
 *
 * The floor moves with it. A reserved process on a floor of zero is a contradiction
 * the database refuses, and rightly: it would be a purchase with nothing held.
 */
export async function setAlwaysWarm(
  workspaceId: string,
  userId: string,
  environmentId: string,
  reserved: boolean,
): Promise<void> {
  await withScope({ workspaceId, userId }, async (tx) => {
    const [spec] = await tx<{ id: string; reserved: boolean; replicaFloor: number }[]>`
      SELECT ps.id, ps.reserved, ps.replica_floor
      FROM environments e
      JOIN revisions rev ON rev.id = e.active_revision_id
      JOIN process_specs ps
        ON ps.runtime_profile_id = rev.runtime_profile_id AND ps.process_type = 'web'
      WHERE e.id = ${environmentId} AND e.deleted_at IS NULL
    `;

    if (spec === undefined) {
      throw new Error("This environment has no web process to keep warm.");
    }

    if (spec.reserved === reserved) return;

    // One when buying, back to zero when cancelling — but only from one, so a
    // customer who had deliberately set a floor of three keeps it.
    const floor = reserved ? Math.max(spec.replicaFloor, 1) : spec.replicaFloor > 1 ? spec.replicaFloor : 0;

    await tx`
      UPDATE process_specs
      SET reserved = ${reserved}, replica_floor = ${floor}
      WHERE id = ${spec.id}
    `;

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: reserved ? "environment.reserved" : "environment.unreserved",
      subjectType: "Environment",
      subjectId: environmentId,
      before: { reserved: spec.reserved, replicaFloor: spec.replicaFloor },
      after: { reserved, replicaFloor: floor },
    });
  });
}
