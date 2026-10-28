import { allows, requireWorkspace } from "@/server/page-auth.ts";
import { cedis, priceList, usageSummary } from "@/server/usage.ts";

export const metadata = { title: "Usage" };

const RESOURCE_LABELS: Record<string, string> = {
  process_compute: "Compute",
  build_minutes: "Builds",
  persistent_volume: "Storage",
  managed_database: "Databases",
  egress_bandwidth: "Bandwidth",
  reserved_capacity: "Always-warm",
};

/**
 * What this month has used, and what it would have cost.
 *
 * Nothing is charged yet, and the page says so in the first sentence rather than
 * leaving someone to work it out. The figures are real; the bill is not.
 */
export default async function UsagePage({
  params,
}: {
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  if (!allows(workspace, "billing.view")) {
    return (
      <div className="max-w-3xl">
        <h1 className="font-display text-3xl">Usage</h1>
        <p className="mt-3 text-base text-ink-soft">
          Your role cannot see this workspace&rsquo;s usage.
        </p>
      </div>
    );
  }

  const summary = await usageSummary(workspace.id, user.userId);
  const month = summary.monthStart.toLocaleDateString("en-GH", {
    month: "long",
    year: "numeric",
    timeZone: "UTC",
  });

  const nothingYet = summary.monthToDateMicropesewas === 0n;

  return (
    <div className="max-w-3xl">
      <h1 className="font-display text-3xl">Usage</h1>
      <p className="mt-3 max-w-[62ch] text-base leading-relaxed text-ink-soft">
        What {month} has used so far, and what it would come to. Nothing is being charged:
        there is no wallet and no balance yet, and these figures exist so the price is
        known before the money is.
      </p>

      <dl className="rule mt-7 grid grid-cols-1 gap-x-10 gap-y-5 pt-6 sm:grid-cols-3">
        <Figure label={`${month} so far`} value={cedis(summary.monthToDateMicropesewas)} />
        <Figure
          label="If nothing changes"
          value={
            summary.projectedMicropesewas === null
              ? "—"
              : cedis(summary.projectedMicropesewas)
          }
          note={
            summary.projectedMicropesewas === null
              ? "nothing running"
              : `${summary.minutesRemaining.toLocaleString("en-GH")} minutes left in the month`
          }
        />
        <Figure
          label="Burning now"
          value={
            summary.burnPerMinute === null
              ? "—"
              : `${cedis(summary.burnPerMinute * 60n * 24n)} / day`
          }
          note={summary.burnPerMinute === null ? "no usage in the last 15 minutes" : undefined}
        />
      </dl>

      {nothingYet ? (
        <p className="rule mt-8 pt-6 text-base text-ink-soft">
          Nothing has been metered this month. Compute is counted while a replica runs and
          builds while a build job runs, both to the minute.
        </p>
      ) : (
        <>
          <section className="mt-10">
            <h2 className="font-display text-xl">By resource</h2>
            <table className="rule mt-4 w-full text-base">
              <thead>
                <tr className="text-left text-sm text-ink-faint">
                  <th className="pb-2 font-normal">Resource</th>
                  <th className="pb-2 font-normal">Size</th>
                  <th className="pb-2 text-right font-normal">Counted</th>
                  <th className="pb-2 text-right font-normal">Cost</th>
                </tr>
              </thead>
              <tbody>
                {summary.byResource.map((row) => (
                  <tr key={`${row.resource}-${row.shape ?? ""}`} className="border-t border-rule">
                    <td className="py-2">{RESOURCE_LABELS[row.resource] ?? row.resource}</td>
                    <td className="py-2 text-ink-soft">{row.shape ?? "—"}</td>
                    <td className="py-2 text-right tabular-nums">
                      {row.quantity.toLocaleString("en-GH")}{" "}
                      <span className="text-sm text-ink-faint">
                        {row.unit === "minute" ? "min" : row.unit}
                      </span>
                    </td>
                    <td className="py-2 text-right tabular-nums">{cedis(row.micropesewas)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>

          <section className="mt-10">
            <h2 className="font-display text-xl">By environment</h2>
            <p className="mt-2 max-w-[62ch] text-base text-ink-soft">
              A deleted environment still appears for the usage it accrued this month, so
              these rows add up to the figure above.
            </p>
            <table className="rule mt-4 w-full text-base">
              <thead>
                <tr className="text-left text-sm text-ink-faint">
                  <th className="pb-2 font-normal">Environment</th>
                  <th className="pb-2 text-right font-normal">Compute</th>
                  <th className="pb-2 text-right font-normal">Builds</th>
                  <th className="pb-2 text-right font-normal">Cost</th>
                </tr>
              </thead>
              <tbody>
                {summary.byEnvironment.map((row) => (
                  <tr key={row.environmentId} className="border-t border-rule">
                    <td className="py-2">
                      {row.projectName}{" "}
                      <span className="text-ink-soft">{row.environmentName}</span>
                    </td>
                    <td className="py-2 text-right tabular-nums">
                      {row.computeMinutes.toLocaleString("en-GH")}{" "}
                      <span className="text-sm text-ink-faint">min</span>
                    </td>
                    <td className="py-2 text-right tabular-nums">
                      {row.buildMinutes.toLocaleString("en-GH")}{" "}
                      <span className="text-sm text-ink-faint">min</span>
                    </td>
                    <td className="py-2 text-right tabular-nums">{cedis(row.micropesewas)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </section>
        </>
      )}

      <section className="mt-12">
        <h2 className="font-display text-xl">Prices</h2>
        <p className="mt-2 max-w-[62ch] text-base leading-relaxed text-ink-soft">
          Compute and databases are quoted per 30-day month, builds per minute, storage per
          GB-month. A minute is counted whenever a replica was running for any part of it,
          and the rate is recorded on each minute as it is counted — so changing a price
          changes what the next minute costs and never what a past one did.
        </p>
        <table className="rule mt-4 w-full text-base">
          <thead>
            <tr className="text-left text-sm text-ink-faint">
              <th className="pb-2 font-normal">Resource</th>
              <th className="pb-2 font-normal">Size</th>
              <th className="pb-2 text-right font-normal">Price</th>
              <th className="pb-2 text-right font-normal">Counted</th>
            </tr>
          </thead>
          <tbody>
            {priceList().map((rate) => (
              <tr key={`${rate.resource}-${rate.shape ?? ""}`} className="border-t border-rule">
                <td className="py-2">{RESOURCE_LABELS[rate.resource] ?? rate.resource}</td>
                <td className="py-2 text-ink-soft">{rate.shape ?? "—"}</td>
                <td className="py-2 text-right tabular-nums">
                  {rate.price}
                  <span className="text-sm text-ink-faint"> / {rate.quotedPer}</span>
                </td>
                <td className="py-2 text-right text-sm text-ink-faint">
                  {rate.metered ? "yes" : "not yet"}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      </section>
    </div>
  );
}

function Figure({
  label,
  value,
  note,
}: {
  label: string;
  value: string;
  note?: string | undefined;
}) {
  return (
    <div>
      <dt className="text-sm text-ink-faint">{label}</dt>
      <dd className="mt-0.5 text-2xl tabular-nums">{value}</dd>
      {note !== undefined && <p className="mt-1 text-sm text-ink-faint">{note}</p>}
    </div>
  );
}
