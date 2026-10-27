import Link from "next/link";
import { SleepMeter } from "@/components/sleep-meter.tsx";

/** Indicative until phase 0 settles real rates. Labelled as such on the page. */
const SIZES = [
  { name: "nano", memory: "256 MB", cpu: "0.1 vCPU", rate: "0.09" },
  { name: "micro", memory: "512 MB", cpu: "0.25 vCPU", rate: "0.22" },
  { name: "small", memory: "1 GB", cpu: "0.5 vCPU", rate: "0.44" },
  { name: "medium", memory: "2 GB", cpu: "1 vCPU", rate: "0.88" },
  { name: "large", memory: "4 GB", cpu: "2 vCPU", rate: "1.76" },
];

export default function Home() {
  return (
    <div className="min-h-screen">
      <header className="mx-auto flex max-w-5xl items-baseline gap-6 px-4 py-6 sm:px-8">
        <Link href="/" className="font-display text-xl leading-none">
          Ryokai
        </Link>
        <nav className="ml-auto flex items-baseline gap-6 text-base">
          <a href="#cost" className="hover:text-cedi">
            What it costs
          </a>
          <Link href="/sign-in" className="hover:text-cedi">
            Sign in
          </Link>
        </nav>
      </header>

      <main className="mx-auto max-w-5xl px-4 sm:px-8">
        <section className="grid gap-12 py-10 sm:py-16 lg:grid-cols-[1fr_22rem] lg:gap-16">
          <div className="max-w-[34ch]">
            <h1 className="font-display text-5xl leading-[0.98] tracking-tight sm:text-display">
              An idle app should cost nothing.
            </h1>

            <p className="mt-7 max-w-[52ch] text-lg leading-relaxed text-ink-soft">
              Ryokai deploys straight from your GitHub repository, puts it to sleep when
              nobody is using it, and charges for the minutes it actually ran — in cedis,
              from a wallet you top up with mobile money.
            </p>

            <div className="mt-9 flex flex-wrap items-center gap-4">
              <Link
                href="/sign-up"
                className="border border-ink bg-ink px-6 py-3 text-base text-paper-bright transition-colors hover:bg-cedi hover:border-cedi"
              >
                Start deploying
              </Link>
              <a href="#cost" className="border-b border-ink/40 pb-0.5 text-base hover:border-cedi">
                See what it costs first
              </a>
            </div>
          </div>

          <SleepMeter />
        </section>

        <section id="cost" className="scroll-mt-8 border-t border-ink pt-12">
          <h2 className="font-display text-3xl">What it costs</h2>
          <p className="mt-4 max-w-[62ch] text-base leading-relaxed text-ink-soft">
            Everything is metered by the minute and shown live in your dashboard. You set a
            spending limit; when the wallet runs out, apps stop and nothing is deleted.
          </p>

          <table className="mt-8 w-full border-collapse text-base">
            <caption className="sr-only">Compute sizes and indicative hourly rates</caption>
            <thead>
              <tr className="border-b border-ink text-left">
                <th scope="col" className="py-2 pr-4 font-normal">
                  Size
                </th>
                <th scope="col" className="py-2 pr-4 font-normal">
                  Memory
                </th>
                <th scope="col" className="hidden py-2 pr-4 font-normal sm:table-cell">
                  CPU
                </th>
                <th scope="col" className="py-2 pr-4 text-right font-normal">
                  Running
                </th>
                <th scope="col" className="py-2 text-right font-normal">
                  Asleep
                </th>
              </tr>
            </thead>
            <tbody>
              {SIZES.map((size) => (
                <tr key={size.name} className="border-b border-ink/15">
                  <td className="py-2.5 pr-4">{size.name}</td>
                  <td className="py-2.5 pr-4 tabular-nums text-ink-soft">{size.memory}</td>
                  <td className="hidden py-2.5 pr-4 tabular-nums text-ink-soft sm:table-cell">
                    {size.cpu}
                  </td>
                  <td className="py-2.5 pr-4 text-right tabular-nums">₵{size.rate}/hr</td>
                  <td className="py-2.5 text-right tabular-nums text-cedi">₵0.00</td>
                </tr>
              ))}
              <tr className="border-b border-ink/15">
                <td className="py-2.5 pr-4">storage</td>
                {/* One cell per column rather than a colSpan: the CPU column is hidden
                    at small widths, and a spanned cell would stop lining up there. */}
                <td className="py-2.5 pr-4 text-ink-soft">per GB</td>
                <td className="hidden py-2.5 pr-4 sm:table-cell" />
                <td className="py-2.5 pr-4 text-right tabular-nums">₵0.90/mo</td>
                <td className="py-2.5 text-right tabular-nums text-charge">₵0.90/mo</td>
              </tr>
            </tbody>
          </table>

          <p className="mt-5 max-w-[62ch] text-sm leading-relaxed text-ink-faint">
            Storage is the column worth reading twice: a sleeping app still keeps its disk
            and its database, and those still cost something. Rates here are indicative while
            we finish pricing. The real figures appear before you deploy anything, not after.
          </p>
        </section>

        <section className="mt-16 border-t border-ink pt-12">
          <h2 className="font-display text-3xl">Getting there</h2>
          <ol className="mt-8 grid gap-px bg-ink/20 sm:grid-cols-3">
            {[
              {
                step: "Connect GitHub",
                detail:
                  "Install the Ryokai app on the repositories you choose. Nothing else gets read.",
              },
              {
                step: "Pick a repository",
                detail:
                  "We work out the framework, the build and the start command, and show you what we found.",
              },
              {
                step: "Deploy",
                detail:
                  "A URL with a certificate, in about the time it takes to install your dependencies.",
              },
            ].map((item) => (
              <li key={item.step} className="bg-paper p-6">
                <h3 className="text-lg">{item.step}</h3>
                <p className="mt-2 text-base leading-relaxed text-ink-soft">{item.detail}</p>
              </li>
            ))}
          </ol>
        </section>

        <section className="mt-16 grid gap-12 border-t border-ink pt-12 sm:grid-cols-2">
          <div>
            <h2 className="font-display text-3xl">Paying</h2>
            <p className="mt-4 max-w-[46ch] text-base leading-relaxed text-ink-soft">
              Top up your wallet with MTN MoMo, Telecel Cash or AT Money. Cards work too, for
              anyone paying from outside Ghana.
            </p>
            <p className="mt-4 max-w-[46ch] text-base leading-relaxed text-ink-soft">
              Because the wallet is prepaid, the worst a bad month can cost you is what you
              put in it. We tell you when the balance is getting low, and again before
              anything stops.
            </p>
          </div>

          <div>
            <h2 className="font-display text-3xl">Where it runs</h2>
            <p className="mt-4 max-w-[46ch] text-base leading-relaxed text-ink-soft">
              On infrastructure in Accra, peered locally, so a request from Kumasi does not
              travel to Frankfurt and back before your app sees it.
            </p>
            <p className="mt-4 max-w-[46ch] text-base leading-relaxed text-ink-soft">
              Managed Postgres, backups and point-in-time restore are part of the platform
              rather than a separate bill in a different currency.
            </p>
          </div>
        </section>
      </main>

      <footer className="mx-auto mt-20 max-w-5xl border-t border-ink px-4 py-8 sm:px-8">
        <div className="flex flex-wrap items-baseline justify-between gap-4 text-sm text-ink-faint">
          <p>Ryokai — application hosting, operated in Ghana.</p>
          <p>
            In development. <Link href="/sign-up" className="text-ink hover:text-cedi">Create an account</Link>
          </p>
        </div>
      </footer>
    </div>
  );
}
