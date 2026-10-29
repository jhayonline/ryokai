import Link from "next/link";
import { SleepMeter } from "@/components/sleep-meter.tsx";
import {
  DeploySurface,
  LogSurface,
  MetricsSurface,
  OverviewSurface,
  WalletSurface,
} from "@/components/product-surfaces.tsx";
import { priceList } from "@/lib/money.ts";
import { publishedWakeLatency, type PublishedWakeLatency } from "@/server/sleep.ts";

const RESOURCE_LABELS: Record<string, string> = {
  process_compute: "Compute",
  build_minutes: "Builds",
  persistent_volume: "Storage",
  managed_database: "Database",
  managed_cache: "Cache",
  egress_bandwidth: "Bandwidth",
  reserved_capacity: "Always-warm",
};

export default async function Home() {
  // The same table the meter charges from. A marketing page quoting its own numbers
  // is how a price list and a bill end up disagreeing.
  const rates = priceList();

  // And the same table the dashboard reads its cold starts from. A price can be a
  // constant because somebody decided it; a wake latency cannot, because nobody
  // decides it — it is whatever the measurements say this week, including the weeks
  // they say something unflattering.
  // Null when the figures could not be read, which is not the same as none being
  // published. This page is where people arrive, so it renders without them rather
  // than failing with them.
  const wakes = await publishedWakeLatency();

  return (
    <div className="lattice min-h-screen">
      <Masthead />

      <main>
        <Hero />

        <Chapter
          ordinal="1"
          stage="DEPLOY"
          trace="ama-studio/checkout · next.js detected · live in 54s"
        />
        <DeploySection />

        <Chapter
          ordinal="2"
          stage="RUN"
          trace="production · accra-1 · 3 replicas · p95 47ms"
        />
        <RunSection />

        <Chapter
          ordinal="3"
          stage="SPEND"
          trace="wallet ₵48.60 · compute ₵12.40 · asleep 14h today"
        />
        <SpendSection wakes={wakes} />

        <Pricing rates={rates} />
        <Closing />
      </main>

      <Footer />
    </div>
  );
}

function Masthead() {
  return (
    <header className="site-masthead">
      <div className="shell flex h-16 items-center gap-8">
        <Link href="/" className="brand-mark" aria-label="Ryokai home">
          <span aria-hidden="true" className="brand-mark__glyph">
            ★
          </span>
          <span>Ryokai</span>
        </Link>

        <nav className="ml-auto flex items-center gap-6" aria-label="Main">
          <a href="#rates" className="nav-link hidden sm:inline">
            Rates
          </a>
          <a href="#deploy" className="nav-link hidden sm:inline">
            How it works
          </a>
          <Link href="/sign-in" className="nav-link">
            Sign in
          </Link>
          <Link href="/sign-up" className="nav-cta">
            Start deploying
          </Link>
        </nav>
      </div>
    </header>
  );
}

function Hero() {
  return (
    <section className="field">
      <div className="shell pt-20 pb-14 text-center sm:pt-24 sm:pb-16">
        <h1 className="display mx-auto max-w-[20ch]">
          <span className="block">
            Deploy from GitHub<span className="stop">.</span>
          </span>
          <span className="block">
            Billed in cedis<span className="stop">.</span>
          </span>
        </h1>

        <p className="lede mx-auto mt-7 text-balance">
          Ryokai builds your repository, runs it close to your users in Accra, and stops
          charging for compute the moment it goes idle.
        </p>

        <div className="mt-9 flex flex-wrap items-center justify-center gap-3">
          <Link href="/sign-up" className="hero-cta">
            Start deploying
          </Link>
          <a href="#rates" className="btn btn--ghost">
            See the rates
          </a>
        </div>
      </div>

      <div className="shell pb-16">
        <OverviewSurface />
      </div>

      {/* Four facts rather than four customer logos. There are no customers yet, and
          inventing them is the one thing a hosting company cannot come back from. */}
      <div className="shell">
        <dl className="cells cells--2 cells--tight sm:grid-cols-4">
          {[
            { term: "Region", detail: "Accra, Ghana" },
            { term: "Source", detail: "GitHub App, per repository" },
            { term: "Payment", detail: "Mobile money, card or bank" },
            { term: "Idle compute", detail: "Not charged" },
          ].map((fact) => (
            <div key={fact.term}>
              <dt className="text-[0.8125rem] text-ink-faint">{fact.term}</dt>
              <dd className="mt-0.5 text-[0.9375rem] text-ink">{fact.detail}</dd>
            </div>
          ))}
        </dl>
      </div>
    </section>
  );
}

function Chapter({
  ordinal,
  stage,
  trace,
}: {
  ordinal: string;
  stage: string;
  trace: string;
}) {
  return (
    <div className="chapter">
      <div className="shell flex">
        <div className="chapter__row min-w-0 flex-1">
          <span className="chapter__ordinal">{ordinal}</span>
          <span className="chapter__stage">{stage}</span>
          <span className="chapter__trace">{trace}</span>
        </div>
        <span className="chapter__end" aria-hidden="true" />
      </div>
    </div>
  );
}

function DeploySection() {
  return (
    <section id="deploy" className="scroll-mt-16">
      <div className="shell pt-16 pb-12 sm:pt-20">
        <h2 className="title max-w-[20ch]">Never configure a server</h2>
        <p className="lede mt-5">
          Connect a repository and Ryokai works out the rest. No Dockerfile to write, no
          pipeline to maintain, nothing to patch at midnight.
        </p>
      </div>

      <div className="shell">
        <div className="cells cells--2">
          <div>
            <p className="claim">
              <b>Ryokai reads your repository.</b> It works out the framework, the build
              command and the start command, then shows you what it found before anything
              runs — so a wrong guess is a correction, not an incident.
            </p>
            <div className="mt-6">
              <DeploySurface />
            </div>
          </div>

          <div>
            <p className="claim">
              <b>Every push deploys.</b> Each release is immutable, so going back to the
              one that worked promotes an image you already have instead of building it
              again.
            </p>
            <div className="mt-6 space-y-3">
              {[
                { release: "0042", state: "live", detail: "add checkout receipts" },
                { release: "0041", state: "rolled back", detail: "tighten cart totals" },
                { release: "0040", state: "superseded", detail: "bump dependencies" },
              ].map((item) => (
                <div
                  key={item.release}
                  className="flex items-center gap-3 border border-rule bg-paper-sunk px-3.5 py-2.5"
                >
                  <span
                    className={`pip ${item.state === "live" ? "" : "pip--asleep"}`}
                    aria-hidden="true"
                  />
                  <span className="font-mono text-[0.8125rem] text-ink">
                    {item.release}
                  </span>
                  <span className="truncate text-[0.875rem] text-ink-soft">
                    {item.detail}
                  </span>
                  <span className="ml-auto shrink-0 font-mono text-[0.75rem] text-ink-faint">
                    {item.state}
                  </span>
                </div>
              ))}
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}

function RunSection() {
  return (
    <section id="run" className="scroll-mt-16">
      <div className="shell pt-16 pb-12 sm:pt-20">
        <h2 className="title max-w-[17ch] text-balance">
          Know why it is slow, not just that it is
        </h2>
        <p className="lede mt-5">
          Logs and measurements are part of the platform. Nothing to instrument, nothing
          to wire up, nothing extra to pay for.
        </p>
      </div>

      <div className="shell">
        <div className="cells cells--2">
          <div>
            <p className="claim">
              <b>Logs as they happen.</b> Build output and your running application,
              streamed live and kept for thirty days — with anything shaped like a
              credential removed before it is written down.
            </p>
            <div className="mt-6">
              <LogSurface />
            </div>
          </div>

          <div>
            <p className="claim">
              <b>Five numbers, read from the edge.</b> Request rate, latency, errors, and
              CPU and memory against the ceiling your size allows. Your application does
              not have to report any of it.
            </p>
            <div className="mt-6">
              <MetricsSurface />
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}

function SpendSection({ wakes }: { wakes: readonly PublishedWakeLatency[] | null }) {
  return (
    <section id="spend" className="scroll-mt-16">
      <div className="shell pt-16 pb-12 sm:pt-20">
        <h2 className="title max-w-[15ch] text-balance">
          An idle app costs nothing to run
        </h2>
        <p className="lede mt-5">
          Compute is counted by the minute, and a minute nobody used is a minute nobody
          pays for. Watch it stop.
        </p>
      </div>

      <div className="shell">
        <div className="cells cells--2">
          <div>
            <p className="claim">
              <b>Storage keeps charging while you sleep.</b> Compute stops the minute the
              last request does. The disk and the database do not, and the second figure
              below is the one nobody else puts on their landing page.
            </p>
            <div className="mt-6">
              <SleepMeter />
            </div>

            {wakes !== null && <ColdStarts wakes={wakes} />}
          </div>

          <div className="flex flex-col">
            <p className="claim">
              <b>The wallet is prepaid.</b> Top up from MTN MoMo, Telecel Cash or AT
              Money — or with a Visa or Mastercard from your own bank, if that is where
              you keep it. The worst a bad month can cost you is what you put in it.
            </p>
            <div className="mt-6">
              <WalletSurface />
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}

/**
 * What waking up actually takes, from the platform's own records.
 *
 * Every hosting company that sells scale-to-zero describes the cold start as "almost
 * instant" and none of them says how they know. This is the measured figure, the
 * number of wakes it came from, and nothing when there is nothing — an empty table
 * says the platform has not measured enough yet, which is a true sentence and a
 * better one than a confident number with no wakes behind it.
 */
function ColdStarts({ wakes }: { wakes: readonly PublishedWakeLatency[] }) {
  return (
    <div className="mt-8 border-t border-rule pt-5">
      <p className="text-[0.9375rem] text-ink">
        <b>The first request after a sleep waits.</b> Here is how long, measured.
      </p>

      {wakes.length === 0 ? (
        <p className="mt-2 max-w-[56ch] text-[0.9375rem] leading-relaxed text-ink-soft">
          Not enough wakes measured yet to publish a figure. This fills in from real
          traffic rather than from a benchmark run on a good day.
        </p>
      ) : (
        <table className="mt-4 w-full border-collapse text-[0.9375rem]">
          <caption className="sr-only">
            Measured cold start by framework, over the last seven days
          </caption>
          <thead>
            <tr className="border-b border-rule text-left text-[0.8125rem] text-ink-faint">
              <th scope="col" className="py-2 pr-4 font-medium">
                Framework
              </th>
              <th scope="col" className="py-2 pr-4 text-right font-medium">
                Typical
              </th>
              <th scope="col" className="py-2 pr-4 text-right font-medium">
                Slowest 5%
              </th>
              <th scope="col" className="py-2 text-right font-medium">
                Wakes
              </th>
            </tr>
          </thead>
          <tbody>
            {wakes.map((wake) => (
              <tr key={wake.framework} className="border-b border-rule-soft">
                <td className="py-2 pr-4">{wake.framework}</td>
                <td className="py-2 pr-4 text-right font-mono tabular-nums">
                  {(wake.p50Ms / 1000).toFixed(1)}s
                </td>
                <td className="py-2 pr-4 text-right font-mono tabular-nums">
                  {(wake.p95Ms / 1000).toFixed(1)}s
                </td>
                {/* Shown rather than tucked away: a p95 over six wakes is not a
                    statistic, and the reader is owed the means to notice that. */}
                <td className="py-2 text-right font-mono tabular-nums text-ink-faint">
                  {wake.measured}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
    </div>
  );
}

function Pricing({ rates }: { rates: ReturnType<typeof priceList> }) {
  const live = rates.filter((rate) => rate.metered);
  const planned = rates.filter((rate) => !rate.metered);

  return (
    <section id="rates" className="scroll-mt-16">
      <div className="shell pt-16 pb-12 sm:pt-20">
        <h2 className="title">What it costs</h2>
        <p className="lede mt-5">
          Every figure below is the one the meter charges from. Compute is quoted per
          30-day month; you are billed for the minutes you actually use.
        </p>
      </div>

      <div className="shell pb-16">
        <table className="w-full border-collapse text-[0.9375rem]">
          <caption className="sr-only">Ryokai rates in Ghana cedis</caption>
          <thead>
            <tr className="border-y border-rule text-left text-[0.8125rem] text-ink-faint">
              <th scope="col" className="py-2.5 pr-4 font-medium">
                Resource
              </th>
              <th scope="col" className="py-2.5 pr-4 font-medium">
                Size
              </th>
              <th scope="col" className="py-2.5 pr-4 text-right font-medium">
                Price
              </th>
              <th scope="col" className="py-2.5 text-right font-medium">
                While asleep
              </th>
            </tr>
          </thead>
          <tbody>
            {live.map((rate) => {
              const charges = rate.resource !== "process_compute" && rate.resource !== "build_minutes";

              return (
                <tr
                  key={`${rate.resource}-${rate.shape ?? ""}`}
                  className="border-b border-rule-soft"
                >
                  <td className="py-2.5 pr-4">{RESOURCE_LABELS[rate.resource]}</td>
                  <td className="py-2.5 pr-4 text-ink-soft">{rate.shape ?? "—"}</td>
                  <td className="py-2.5 pr-4 text-right font-mono tabular-nums">
                    {rate.price}
                    <span className="text-ink-faint"> / {rate.quotedPer}</span>
                  </td>
                  <td
                    className={`py-2.5 text-right font-mono tabular-nums ${
                      charges ? "text-charge" : "text-cedi"
                    }`}
                  >
                    {rate.resource === "build_minutes"
                      ? "—"
                      : charges
                        ? "charged"
                        : "₵0.00"}
                  </td>
                </tr>
              );
            })}
          </tbody>
        </table>

        <p className="mt-5 max-w-[62ch] text-[0.9375rem] leading-relaxed text-ink-soft">
          The last column is the one worth reading twice. Compute really does fall to
          nothing while an application sleeps — but a sleeping application keeps its disk
          and its database, and those keep costing at the storage rate below. That is the
          whole catch, and it is on this page rather than in a footnote.
        </p>

        <div className="mt-8 border-t border-rule pt-5">
          <p className="text-[0.9375rem] text-ink">Priced, not yet counted</p>
          <p className="mt-1.5 max-w-[62ch] text-[0.9375rem] leading-relaxed text-ink-soft">
            These are published so you can work out a bill before committing to anything.
            Nothing accrues against them yet.
          </p>
          <ul className="mt-4 flex flex-wrap gap-x-8 gap-y-2 text-[0.9375rem] text-ink-soft">
            {planned.map((rate) => (
              <li key={`${rate.resource}-${rate.shape ?? ""}`}>
                {RESOURCE_LABELS[rate.resource]}
                {rate.shape !== null && (
                  <span className="text-ink-faint"> ({rate.shape})</span>
                )}
                <span className="ml-2 font-mono tabular-nums text-ink">{rate.price}</span>
                <span className="text-ink-faint"> / {rate.quotedPer}</span>
              </li>
            ))}
          </ul>
        </div>
      </div>
    </section>
  );
}

function Closing() {
  return (
    <section className="band">
      <div className="shell py-20 text-center sm:py-24">
        <h2 className="title mx-auto max-w-[16ch] text-balance">
          Your repository is already ready
        </h2>
        <p className="lede mx-auto mt-5 text-balance">
          Connect it, watch it build, and keep the first month under a hundred cedis.
        </p>
        <div className="mt-8 flex flex-wrap items-center justify-center gap-3">
          <Link href="/sign-up" className="hero-cta">
            Start deploying
          </Link>
          <Link href="/sign-in" className="btn btn--ghost">
            Sign in
          </Link>
        </div>
      </div>
    </section>
  );
}

function Footer() {
  return (
    <footer className="site-footer">
      <div className="shell grid gap-10 py-14 md:grid-cols-[1.4fr_1fr_1fr]">
        <div>
          <Link href="/" className="brand-mark" aria-label="Ryokai home">
            <span aria-hidden="true" className="brand-mark__glyph">
              ★
            </span>
            <span>Ryokai</span>
          </Link>
          <p className="mt-4 max-w-[38ch] text-[0.9375rem] leading-relaxed">
            Application hosting operated in Ghana, for people who would rather ship than
            administer servers.
          </p>
        </div>

        <div className="site-footer__links text-[0.9375rem]">
          <p className="footer-label">Platform</p>
          <a href="#rates">Rates</a>
          <a href="#deploy">How it works</a>
          <Link href="/sign-up">Deploy an app</Link>
        </div>

        <div className="site-footer__links text-[0.9375rem]">
          <p className="footer-label">Account</p>
          <Link href="/sign-in">Sign in</Link>
          <Link href="/sign-up">Create an account</Link>
          <p className="pt-0.5 text-ink-faint">Accra, Ghana</p>
        </div>
      </div>
    </footer>
  );
}
