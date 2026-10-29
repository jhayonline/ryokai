/**
 * The pieces of the real product shown on the landing page.
 *
 * Drawn in the page's own type and rules rather than screenshotted, so they stay
 * sharp, stay readable at phone width, and cannot go stale against a redesign. Every
 * value in them is a value the product would actually produce — the framework
 * detection, the log lines, the five metrics, the rate table.
 */

export function DeploySurface() {
  const steps = [
    { label: "Repository connected", detail: "ama-studio/checkout · main" },
    { label: "Framework detected", detail: "Next.js · bun install · bun run build" },
    { label: "Image built", detail: "sha256:33c149e0 · 1m 12s" },
    { label: "Certificate issued", detail: "checkout-ama-studio.ryokai.app" },
  ];

  return (
    <div className="panel">
      <div className="panel__bar">
        <span className="pip" aria-hidden="true" />
        <span>deploying · release 0042</span>
        <span className="ml-auto">54s</span>
      </div>

      <ol className="panel__body space-y-0">
        {steps.map((step, index) => (
          <li key={step.label} className="flex gap-3 py-2">
            <span className="relative flex flex-col items-center">
              <span className="mt-1.5 grid size-4 place-items-center rounded-full bg-cedi text-[0.5rem] leading-none text-paper">
                ✓
              </span>
              {index < steps.length - 1 && (
                <span className="mt-1 w-px flex-1 bg-rule" aria-hidden="true" />
              )}
            </span>
            <span className="min-w-0">
              <span className="block text-[0.9375rem] leading-tight text-ink">
                {step.label}
              </span>
              <span className="mt-0.5 block truncate font-mono text-[0.75rem] text-ink-faint">
                {step.detail}
              </span>
            </span>
          </li>
        ))}
      </ol>
    </div>
  );
}

export function LogSurface() {
  // The fourth line is the one that matters: a token the customer committed by
  // accident, masked before it was ever written down.
  const lines = [
    { time: "10:42:08", text: "Resolving Node Engine version" },
    { time: "10:42:19", text: "added 423 packages in 11s" },
    { time: "10:42:44", text: "Compiled successfully in 4.4s" },
    { time: "10:42:45", text: "DATABASE_PASSWORD=[redacted]", masked: true },
    { time: "10:43:02", text: "Listening on :8080" },
  ];

  return (
    <div className="panel">
      <div className="panel__bar">
        <span className="pip" aria-hidden="true" />
        <span>build log · live</span>
        <span className="ml-auto">secrets removed</span>
      </div>

      <div className="panel__body font-mono text-[0.75rem] leading-relaxed">
        {lines.map((line) => (
          <p key={line.time} className="flex gap-3">
            <span className="shrink-0 text-ink-faint">{line.time}</span>
            <span className={line.masked === true ? "text-charge" : "text-ink-soft"}>
              {line.text}
            </span>
          </p>
        ))}
      </div>
    </div>
  );
}

export function MetricsSurface() {
  const readings = [
    { label: "Requests", value: "0.57", unit: "/s" },
    { label: "p95 latency", value: "47", unit: "ms" },
    { label: "Errors", value: "0.0", unit: "%" },
    { label: "CPU", value: "14", unit: "% of 0.5 vCPU" },
    { label: "Memory", value: "7.5", unit: "MB of 1 GB" },
  ];

  return (
    <div className="panel">
      <div className="panel__bar">
        <span className="pip" aria-hidden="true" />
        <span>production · last hour</span>
      </div>

      <dl className="grid grid-cols-2 gap-px bg-rule sm:grid-cols-3">
        {readings.map((reading) => (
          <div key={reading.label} className="bg-paper-sunk p-3">
            <dt className="text-[0.8125rem] text-ink-soft">{reading.label}</dt>
            <dd className="mt-0.5 font-mono text-lg tabular-nums text-ink">
              {reading.value}
              <span className="ml-1 text-[0.6875rem] text-ink-faint">{reading.unit}</span>
            </dd>
          </div>
        ))}
        <div className="bg-paper-sunk p-3">
          <dt className="text-[0.8125rem] text-ink-soft">Replicas</dt>
          <dd className="mt-0.5 font-mono text-lg tabular-nums text-ink">3</dd>
        </div>
      </dl>
    </div>
  );
}

export function WalletSurface() {
  const rows = [
    { label: "Compute", value: "₵12.40" },
    { label: "Storage", value: "₵3.00", charging: true },
    { label: "Builds", value: "₵0.45" },
  ];

  return (
    <div className="panel">
      <div className="panel__bar">
        <span>wallet · October</span>
        {/* Deliberately no payment method here. Naming one in the only wallet on the
            page made it read as the only one accepted, which is the impression this
            product cannot afford to give someone who banks rather than uses MoMo. */}
      </div>

      <div className="panel__body">
        <p className="font-mono text-3xl tabular-nums text-ink">₵48.60</p>
        <p className="mt-1 text-[0.8125rem] text-ink-faint">balance after this month</p>

        <dl className="mt-4 divide-y divide-rule-soft border-t border-rule-soft">
          {rows.map((row) => (
            <div key={row.label} className="flex items-baseline justify-between py-2">
              <dt className="text-[0.9375rem] text-ink-soft">{row.label}</dt>
              <dd
                className={`font-mono text-[0.9375rem] tabular-nums ${
                  row.charging === true ? "text-charge" : "text-ink"
                }`}
              >
                {row.value}
              </dd>
            </div>
          ))}
        </dl>

        <div className="mt-4 border-t border-rule pt-3">
          <div className="flex items-baseline justify-between">
            <span className="text-[0.9375rem] text-ink-soft">Spending limit</span>
            <span className="font-mono text-[0.9375rem] tabular-nums text-ink">₵60.00</span>
          </div>
          <div className="mt-2 h-1 w-full rounded-full bg-rule">
            <div className="h-1 rounded-full bg-cedi" style={{ width: "26%" }} />
          </div>
          <p className="mt-2 text-[0.8125rem] text-ink-faint">
            Compute stops at the limit. Nothing is deleted.
          </p>
        </div>
      </div>
    </div>
  );
}

/**
 * The hero's surface: one application, at a glance.
 *
 * Deliberately shown asleep. Every hosting company's hero shows something running;
 * the state worth showing here is the one where the meter has stopped, because that
 * is the part a customer is being asked to believe.
 */
/** Eleven hours of requests, tailing off. The remaining thirteen are the quiet. */
const TRAFFIC = [38, 52, 44, 61, 70, 48, 33, 26, 18, 9, 4];

export function OverviewSurface() {
  const figures = [
    { label: "Compute today", value: "₵0.41", tone: "ink" },
    { label: "Storage today", value: "₵0.10", tone: "charge" },
    { label: "Awake", value: "2h 14m", tone: "ink" },
    { label: "Replicas", value: "0", tone: "faint" },
  ];

  return (
    <div className="panel text-left">
      <div className="panel__bar">
        <span className="pip pip--asleep" aria-hidden="true" />
        <span className="truncate">ama-studio/checkout · production</span>
        <span className="ml-auto hidden sm:inline">accra-1</span>
      </div>

      <div className="grid gap-px bg-rule md:grid-cols-[1.25fr_1fr]">
        <div className="bg-paper-sunk p-5">
          <p className="font-mono text-[0.8125rem] text-ink-soft">
            checkout-ama-studio.ryokai.app
          </p>
          <p className="mt-3 text-[1.0625rem] leading-snug text-ink">
            Asleep since 04:18. The next request wakes it.
          </p>

          {/* Twenty-four hours of traffic. The quiet half is the point, so it is drawn
              as a region with a name rather than as a row of two-pixel stubs — the
              absence is the thing being sold. */}
          <div className="mt-5">
            <div className="flex h-12 items-end gap-[2px]" aria-hidden="true">
              {TRAFFIC.map((height, index) => (
                <span
                  key={index}
                  className="flex-1 rounded-[1px] bg-cedi"
                  style={{ height: `${Math.max(height, 2)}%` }}
                />
              ))}
              <span className="asleep-band flex-[13] self-stretch" />
            </div>

            <div className="mt-1.5 flex gap-[2px] font-mono text-[0.6875rem] text-ink-faint">
              <span className="flex-[11]">awake</span>
              <span className="flex-[13]">asleep</span>
            </div>
          </div>
        </div>

        <dl className="grid grid-cols-2 gap-px bg-rule">
          {figures.map((figure) => (
            <div key={figure.label} className="bg-paper p-4">
              <dt className="text-[0.8125rem] text-ink-soft">{figure.label}</dt>
              <dd
                className={`mt-0.5 font-mono text-xl tabular-nums ${
                  figure.tone === "charge"
                    ? "text-charge"
                    : figure.tone === "faint"
                      ? "text-ink-faint"
                      : "text-ink"
                }`}
              >
                {figure.value}
              </dd>
            </div>
          ))}
        </dl>
      </div>
    </div>
  );
}
