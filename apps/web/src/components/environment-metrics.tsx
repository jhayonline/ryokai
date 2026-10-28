"use client";

import { useEffect, useState } from "react";
import { get } from "@/lib/api.ts";

interface Metrics {
  readonly window: string;
  readonly requestsPerSecond: number | null;
  readonly latencyP95: number | null;
  readonly errorRate: number | null;
  readonly cpuUsed: number | null;
  readonly cpuCeiling: number | null;
  readonly memoryUsed: number | null;
  readonly memoryCeiling: number | null;
  readonly available: boolean;
}

const WINDOWS = ["15m", "1h", "6h", "24h"] as const;

/**
 * Five readings, not a chart.
 *
 * What a developer asks of this screen is "is it slow, and is it running out of
 * something". Five numbers against their ceilings answer that; a chart answers "when
 * did it change", which is a different question and the next one to earn a screen.
 */
export function EnvironmentMetrics({
  workspace,
  environmentId,
}: {
  workspace: string;
  environmentId: string;
}) {
  const [window, setWindow] = useState<(typeof WINDOWS)[number]>("1h");
  const [metrics, setMetrics] = useState<Metrics | null>(null);
  const [loading, setLoading] = useState(true);

  useEffect(() => {
    let cancelled = false;
    setLoading(true);

    const load = async (): Promise<void> => {
      const result = await get<{ metrics: Metrics }>(
        `/api/workspaces/${workspace}/environments/${environmentId}/metrics?window=${window}`,
      );
      if (cancelled) return;
      setMetrics(result.ok ? result.data.metrics : null);
      setLoading(false);
    };

    void load();
    // Half the shortest rate window: often enough to feel current, rarely enough that
    // an open tab is not a load generator against the metrics store.
    const timer = setInterval(() => void load(), 30_000);

    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [workspace, environmentId, window]);

  return (
    <div className="mt-4">
      <div className="flex flex-wrap items-baseline gap-4">
        <div className="flex gap-3">
          {WINDOWS.map((option) => (
            <button
              key={option}
              type="button"
              onClick={() => setWindow(option)}
              aria-current={option === window ? "true" : undefined}
              className={`border-b-2 pb-0.5 text-base ${
                option === window
                  ? "border-cedi text-ink"
                  : "border-transparent text-ink-soft hover:text-ink"
              }`}
            >
              {option}
            </button>
          ))}
        </div>
        {loading && metrics === null && (
          <span className="text-sm text-ink-faint">reading…</span>
        )}
      </div>

      {metrics !== null && !metrics.available ? (
        // Said rather than shown as zeros: an unreachable metrics store and a quiet
        // application look identical in the numbers and are different problems.
        <p className="mt-4 text-base text-ink-soft">
          No measurements for this window. Either nothing has been requested from it, or
          the metrics store cannot be reached.
        </p>
      ) : (
        <dl
          className="rule mt-4 grid grid-cols-2 gap-x-8 gap-y-4 pt-5 sm:grid-cols-3"
          data-figures
        >
          <Reading label="Requests" value={rate(metrics?.requestsPerSecond)} />
          <Reading label="Latency, p95" value={duration(metrics?.latencyP95)} />
          <Reading
            label="Errors"
            value={percentage(metrics?.errorRate)}
            warn={(metrics?.errorRate ?? 0) > 0.01}
          />
          <Reading
            label="CPU"
            value={against(metrics?.cpuUsed, metrics?.cpuCeiling, (n) => `${n.toFixed(2)}`)}
            warn={share(metrics?.cpuUsed, metrics?.cpuCeiling) > 0.85}
          />
          <Reading
            label="Memory"
            value={against(metrics?.memoryUsed, metrics?.memoryCeiling, bytes)}
            warn={share(metrics?.memoryUsed, metrics?.memoryCeiling) > 0.85}
          />
        </dl>
      )}
    </div>
  );
}

function Reading({
  label,
  value,
  warn = false,
}: {
  label: string;
  value: string;
  warn?: boolean;
}) {
  return (
    <div>
      <dt className="text-sm text-ink-faint">{label}</dt>
      <dd className={`mt-0.5 text-lg tabular-nums ${warn ? "text-charge" : ""}`}>{value}</dd>
    </div>
  );
}

const unknown = "—";

function rate(value: number | null | undefined): string {
  if (value === null || value === undefined) return unknown;
  // Per minute below one a second: "0.02/s" is a number nobody reads as traffic.
  return value < 1 ? `${(value * 60).toFixed(1)}/min` : `${value.toFixed(1)}/s`;
}

function duration(seconds: number | null | undefined): string {
  if (seconds === null || seconds === undefined || Number.isNaN(seconds)) return unknown;
  return seconds < 1 ? `${Math.round(seconds * 1000)} ms` : `${seconds.toFixed(2)} s`;
}

function percentage(value: number | null | undefined): string {
  if (value === null || value === undefined) return unknown;
  return `${(value * 100).toFixed(value < 0.01 ? 2 : 1)}%`;
}

function bytes(value: number): string {
  const mb = value / (1024 * 1024);
  return mb >= 1024 ? `${(mb / 1024).toFixed(2)} GB` : `${Math.round(mb)} MB`;
}

function share(used: number | null | undefined, ceiling: number | null | undefined): number {
  if (!used || !ceiling) return 0;
  return used / ceiling;
}

/** A reading against what the chosen size allows, which is the comparison that matters. */
function against(
  used: number | null | undefined,
  ceiling: number | null | undefined,
  format: (value: number) => string,
): string {
  if (used === null || used === undefined) return unknown;
  if (ceiling === null || ceiling === undefined) return format(used);
  return `${format(used)} / ${format(ceiling)}`;
}
