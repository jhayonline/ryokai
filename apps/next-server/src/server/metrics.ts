/**
 * The numbers a developer looks at when their application is slow.
 *
 * Read from VictoriaMetrics, which scrapes Traefik and cAdvisor. Nothing here asks
 * the application to be instrumented: request rate, latency and error rate come from
 * the proxy every request already passes through, and CPU and memory from the
 * container runtime. A platform that required a library to answer "is it slow" would
 * be answering a different question.
 */

import { withScope } from "./db.ts";

/** Where the metrics store is. In the cluster this is a service; locally, a forward. */
function metricsUrl(): string {
  return (process.env["METRICS_URL"] ?? "http://localhost:18428").replace(/\/$/, "");
}

/** Windows offered, and the rate window each implies. */
export const WINDOWS = {
  "15m": "5m",
  "1h": "5m",
  "6h": "15m",
  "24h": "30m",
} as const;

export type Window = keyof typeof WINDOWS;

interface InstantResult {
  readonly metric: Record<string, string>;
  readonly value: [number, string];
}

/**
 * Runs one query.
 *
 * `null` means the store could not be reached; an empty array means it answered and
 * had nothing. The distinction is the whole reason this does not just return a number:
 * an unreachable metrics store and an idle application produce identical readings and
 * are completely different problems.
 */
async function query(expression: string): Promise<InstantResult[] | null> {
  const url = new URL(`${metricsUrl()}/api/v1/query`);
  url.searchParams.set("query", expression);

  let response: Response;
  try {
    response = await fetch(url, { signal: AbortSignal.timeout(8000) });
  } catch {
    return null;
  }

  if (!response.ok) return null;

  const body = (await response.json()) as {
    data?: { result?: InstantResult[] };
  };

  return body.data?.result ?? [];
}

function firstValue(results: InstantResult[] | null): number | null {
  const raw = results?.[0]?.value[1];
  if (raw === undefined) return null;
  const value = Number(raw);
  return Number.isFinite(value) ? value : null;
}

export interface EnvironmentMetrics {
  readonly window: Window;
  /** Requests per second, averaged over the rate window. */
  readonly requestsPerSecond: number | null;
  /** Ninety-fifth percentile latency, in seconds. */
  readonly latencyP95: number | null;
  /** Share of responses that were 5xx, between 0 and 1. */
  readonly errorRate: number | null;
  /** vCPU being used, and the ceiling the size allows. */
  readonly cpuUsed: number | null;
  readonly cpuCeiling: number | null;
  /** Bytes in use, and the ceiling. */
  readonly memoryUsed: number | null;
  readonly memoryCeiling: number | null;
  /** False when the metrics store could not be reached at all. */
  readonly available: boolean;
}

/** What each named size allows, matching the controller's own table. */
const CEILINGS: Record<string, { cpu: number; memoryBytes: number }> = {
  nano: { cpu: 0.1, memoryBytes: 256 * 1024 * 1024 },
  micro: { cpu: 0.25, memoryBytes: 512 * 1024 * 1024 },
  small: { cpu: 0.5, memoryBytes: 1024 * 1024 * 1024 },
  medium: { cpu: 1, memoryBytes: 2048 * 1024 * 1024 },
  large: { cpu: 2, memoryBytes: 4096 * 1024 * 1024 },
};

export async function environmentMetrics(
  workspaceId: string,
  userId: string,
  environmentId: string,
  window: Window,
): Promise<EnvironmentMetrics> {
  const namespace = `ryokai-env-${environmentId}`;
  const rate = WINDOWS[window];

  // The ceiling comes from the revision that is serving, not from the metrics store:
  // it is a decision the platform made, and reading it back from a scrape would be
  // inferring something we already know.
  const [serving] = await withScope({ workspaceId, userId }, (tx) =>
    tx<{ size: string }[]>`
      SELECT ps.size::text AS size
      FROM environments e
      JOIN revisions r ON r.id = e.active_revision_id
      JOIN process_specs ps ON ps.runtime_profile_id = r.runtime_profile_id
      WHERE e.id = ${environmentId} AND ps.process_type = 'web'
      LIMIT 1
    `,
  );

  const ceiling = serving === undefined ? undefined : CEILINGS[serving.size];

  // Traefik labels its services `<namespace>-<ingress>-<...>@kubernetes`, so the
  // namespace is the stable part to match on — the rest changes with the host.
  const service = `.*${namespace}.*`;

  const [requests, latency, errors, cpu, memory] = await Promise.all([
    query(`sum(rate(traefik_service_requests_total{service=~"${service}"}[${rate}]))`),
    query(
      `histogram_quantile(0.95, sum by (le) (rate(traefik_service_request_duration_seconds_bucket{service=~"${service}"}[${rate}])))`,
    ),
    // `or vector(0)` because an application that has served no 5xx has no 5xx series
    // at all, and dividing by a series that does not exist yields nothing — so "no
    // errors" would read as "no data", which is the opposite of reassuring.
    query(
      `(sum(rate(traefik_service_requests_total{service=~"${service}",code=~"5.."}[${rate}])) or vector(0))` +
        ` / clamp_min(sum(rate(traefik_service_requests_total{service=~"${service}"}[${rate}])), 1)`,
    ),
    query(`sum(rate(container_cpu_usage_seconds_total{namespace="${namespace}",container!=""}[${rate}]))`),
    query(`sum(container_memory_working_set_bytes{namespace="${namespace}",container!=""})`),
  ]);

  // Reachability, not emptiness. Every query returning null means the store could not
  // be reached; an answer with no rows is an idle application, which is fine and
  // should not be reported as a platform problem.
  const available = [requests, latency, errors, cpu, memory].some(
    (result) => result !== null,
  );

  return {
    window,
    requestsPerSecond: firstValue(requests),
    latencyP95: firstValue(latency),
    errorRate: firstValue(errors),
    cpuUsed: firstValue(cpu),
    cpuCeiling: ceiling?.cpu ?? null,
    memoryUsed: firstValue(memory),
    memoryCeiling: ceiling?.memoryBytes ?? null,
    available,
  };
}
