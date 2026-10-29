"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { put } from "@/lib/api.ts";
import { cedis, computeRatePerMinute } from "@/lib/money.ts";
import { timeAgo } from "@/lib/when.ts";

export interface SleepState {
  readonly blocker: string;
  readonly explanation: string;
  readonly reserved: boolean;
  readonly idleThresholdSeconds: number;
  /** ISO string: this crosses into a client component. */
  readonly asleepSince: string | null;
  readonly p50Ms: number | null;
  readonly p95Ms: number | null;
  readonly measured: number;
  /** The platform-wide figure for this environment's framework, when there is one. */
  readonly publishedP50Ms: number | null;
  readonly publishedMeasured: number;
  readonly framework: string | null;
  /** The size the web process runs at, for pricing always-warm. */
  readonly size: string;
}

/** 30 days, in minutes — what a reserved month actually costs. */
const MINUTES_PER_MONTH = 43_200n;

/**
 * Whether this application is asleep, what the last visitor waited, and the price of
 * never making anyone wait again.
 *
 * Every figure is a measurement rather than a projection. The platform's own claim is
 * that scale-to-zero costs a cold start of a second or two, and the only honest way
 * to support that on a dashboard is to show what this environment's wakes actually
 * took — including the one that took nine seconds.
 */
export function SleepPanel({
  workspace,
  environmentId,
  state,
  canBuy,
}: {
  workspace: string;
  environmentId: string;
  state: SleepState;
  canBuy: boolean;
}) {
  const router = useRouter();
  const [reserved, setReserved] = useState(state.reserved);
  const [saving, setSaving] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  async function change(next: boolean) {
    setProblem(null);
    setSaving(true);

    const result = await put(
      `/api/workspaces/${workspace}/environments/${environmentId}/always-warm`,
      { reserved: String(next) },
    );

    setSaving(false);

    if (result.ok) {
      setReserved(next);

      // The purchase changes more than this button: the environment is about to wake
      // or to become eligible to sleep, and the status at the top of the page says
      // so. Leaving that stale would make the two halves of one screen disagree.
      router.refresh();
      return;
    }

    setProblem(result.error.message);
  }

  const asleep = state.asleepSince !== null;
  const monthly = computeRatePerMinute(state.size) * MINUTES_PER_MONTH;

  return (
    <div className="plate bg-paper">
      <div className="flex flex-wrap items-baseline gap-x-4 gap-y-1 border-b border-rule px-6 py-4">
        <span className="inline-flex items-baseline gap-2">
          <span
            aria-hidden="true"
            className={`inline-block h-2 w-2 translate-y-[-1px] rounded-full ${
              asleep ? "bg-charge" : "bg-cedi"
            }`}
          />
          <span className="text-[0.9375rem] font-semibold">
            {asleep ? "Asleep" : "Awake"}
          </span>
        </span>

        {asleep && (
          <span className="text-sm text-ink-faint">
            since {timeAgo(state.asleepSince)} · compute stopped, storage did not
          </span>
        )}

        {!asleep && (
          <span className="text-sm text-ink-faint">
            {state.blocker === "eligible"
              ? `sleeps after ${Math.round(state.idleThresholdSeconds / 60)} min idle`
              : state.explanation}
          </span>
        )}
      </div>

      <dl className="grid grid-cols-1 gap-px bg-rule sm:grid-cols-3">
        <Figure
          label="Typical wake"
          value={state.p50Ms === null ? null : seconds(state.p50Ms)}
          note={
            state.measured === 0
              ? "no wakes measured yet"
              : state.measured === 1
                ? "one wake measured — not yet a figure"
                : `from ${state.measured} wakes this week`
          }
        />

        <Figure
          label="Slowest wake"
          value={state.p95Ms === null ? null : seconds(state.p95Ms)}
          note="95th percentile, measured"
        />

        <Figure
          label={state.framework === null ? "Across the platform" : `All ${state.framework}`}
          value={state.publishedP50Ms === null ? null : seconds(state.publishedP50Ms)}
          note={
            state.publishedMeasured === 0
              ? "nothing published yet"
              : `median of ${state.publishedMeasured} wakes`
          }
        />
      </dl>

      <div className="border-t border-rule px-6 py-5">
        <div className="flex flex-wrap items-baseline justify-between gap-x-6 gap-y-2">
          <div>
            <p className="text-[0.9375rem] font-semibold">
              {reserved ? "Always warm" : "Keep it always warm"}
            </p>
            <p className="mt-1 max-w-[58ch] text-sm leading-relaxed text-ink-soft">
              {reserved
                ? "A replica is held for this environment whether or not anyone visits, so nobody waits for a cold start. Charged every minute of the month."
                : `Hold a replica whether or not anyone visits. No cold start, and the same ${state.size} rate you already pay — charged for the idle minutes too, which is the whole difference.`}
            </p>
          </div>

          <div className="text-right">
            <p className="font-mono text-xl tabular-nums">{cedis(monthly)}</p>
            <p className="mt-0.5 text-[0.8125rem] text-ink-faint">per month, always</p>
          </div>
        </div>

        {canBuy ? (
          <button
            type="button"
            disabled={saving}
            onClick={() => void change(!reserved)}
            className={`btn mt-4 ${reserved ? "btn--ghost" : "btn--solid"}`}
          >
            {saving ? "Saving…" : reserved ? "Let it sleep again" : "Keep it warm"}
          </button>
        ) : (
          <p className="mt-4 text-[0.8125rem] text-ink-faint">
            Ask whoever manages billing to turn this on.
          </p>
        )}

        {problem !== null && <p className="mt-3 text-[0.8125rem] text-fail">{problem}</p>}
      </div>
    </div>
  );
}

/** A measurement, or an honest blank where there is no measurement. */
function Figure({
  label,
  value,
  note,
}: {
  label: string;
  value: string | null;
  note: string;
}) {
  return (
    <div className="bg-paper px-6 py-4">
      <dt className="text-sm text-ink-soft">{label}</dt>
      <dd className="mt-1 font-mono text-2xl tabular-nums">
        {/* An em dash rather than a zero. A wake nobody has measured is not a fast
            one, and 0.0s is the most flattering lie this panel could tell. */}
        {value ?? <span className="text-ink-faint">—</span>}
      </dd>
      <dd className="mt-1 text-[0.8125rem] text-ink-faint">{note}</dd>
    </div>
  );
}

/** Milliseconds as seconds to one place: 7000 reads as 7.0s. */
function seconds(ms: number): string {
  return `${(ms / 1000).toFixed(1)}s`;
}
