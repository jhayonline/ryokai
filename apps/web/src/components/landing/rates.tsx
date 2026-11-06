/**
 * The price list, whole.
 *
 * Every figure here is read from the same table the meter charges from, so a reprice
 * reaches this page without anyone remembering to edit it. Nineteen rows is a lot for
 * a landing page and it gets a band of its own anyway: the one thing a Ghanaian
 * developer cannot find out about foreign hosting before signing up is what it will
 * actually cost them, and the whole product is an answer to that.
 *
 * The right-hand column is the one worth reading twice.
 */

import type { priceList } from "@/lib/money.ts";
import { Stroke } from "./marks.tsx";

const RESOURCE_LABELS: Record<string, string> = {
  process_compute: "Compute",
  build_minutes: "Builds",
  persistent_volume: "Storage",
  managed_database: "Database",
  managed_cache: "Cache",
  egress_bandwidth: "Bandwidth",
  reserved_capacity: "Always-warm",
};

export function Rates({ rates }: { rates: ReturnType<typeof priceList> }) {
  const metered = rates.filter((rate) => rate.metered);
  const planned = rates.filter((rate) => !rate.metered);

  return (
    <section id="rates" className="rx-light rx-band" style={{ scrollMarginTop: "5rem" }}>
      <div className="rx-shell">
        <div className="rx-rates">
          <div className="rx-rates__intro">
            <h2 className="rx-headline">
              What it{" "}
              <span className="rx-stroke">
                costs
                <Stroke />
              </span>
            </h2>

            <p className="rx-lede" style={{ marginTop: "1.8rem" }}>
              Compute is quoted per 30-day month and billed by the minute. A minute
              nobody used is a minute nobody pays for.
            </p>

            <p
              className="rx-rates__catch"
              style={{ marginTop: "2rem" }}
            >
              Compute really does fall to nothing while an application sleeps. A
              sleeping application keeps its disk and its database, and those keep
              charging at the storage rate. That is the whole catch, and it is on this
              page rather than in a footnote.
            </p>
          </div>

          <div>
            <table className="rx-ledger">
              <caption className="sr-only">Ryokai rates in Ghana cedis</caption>
              <thead>
                <tr>
                  <th scope="col">Resource</th>
                  <th scope="col">Size</th>
                  <th scope="col" className="is-num">
                    Price
                  </th>
                  <th scope="col" className="is-num">
                    While asleep
                  </th>
                </tr>
              </thead>
              <tbody>
                {metered.map((rate) => {
                  const stops =
                    rate.resource === "process_compute" ||
                    rate.resource === "build_minutes";

                  return (
                    <tr key={`${rate.resource}-${rate.shape ?? ""}`}>
                      <td>{RESOURCE_LABELS[rate.resource] ?? rate.resource}</td>
                      <td className="is-quiet">{rate.shape ?? "—"}</td>
                      <td className="is-num">
                        {rate.price}
                        <span className="is-quiet"> / {rate.quotedPer}</span>
                      </td>
                      <td className={`is-num ${stops ? "is-free" : "is-charged"}`}>
                        {rate.resource === "build_minutes"
                          ? "—"
                          : stops
                            ? "₵0.00"
                            : "charged"}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>

            <div className="rx-rates__planned">
              <p className="rx-label">Priced, not yet counted</p>
              <p>
                Published so you can work out a bill before committing to anything.
                Nothing accrues against them yet.
              </p>
              <ul>
                {planned.map((rate) => (
                  <li key={`${rate.resource}-${rate.shape ?? ""}`}>
                    {RESOURCE_LABELS[rate.resource] ?? rate.resource}
                    <b>{rate.price}</b>
                    <span className="is-quiet">/ {rate.quotedPer}</span>
                  </li>
                ))}
              </ul>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}
