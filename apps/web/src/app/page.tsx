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
    <div className="min-h-screen overflow-hidden">
      <header className="site-masthead">
        <div className="mx-auto flex max-w-6xl items-center gap-5 px-5 py-5 sm:px-8">
          <Link href="/" className="brand-mark" aria-label="Ryokai home">
            <span aria-hidden="true" className="brand-mark__glyph">R</span>
            <span>Ryokai</span>
          </Link>
          <span className="hidden h-5 w-px bg-ink/25 sm:block" aria-hidden="true" />
          <p className="hidden text-sm text-ink-soft sm:block">Hosting in cedis</p>
          <nav className="ml-auto flex items-center gap-2 text-sm sm:gap-6 sm:text-base" aria-label="Main navigation">
            <a href="#cost" className="nav-link">
            What it costs
            </a>
            <Link href="/sign-in" className="nav-link">
            Sign in
            </Link>
            <Link href="/sign-up" className="nav-cta">
              Start free <span aria-hidden="true">↗</span>
            </Link>
          </nav>
        </div>
      </header>

      <main>
        <section className="hero-shell">
          <div className="hero-grid mx-auto max-w-6xl px-5 py-12 sm:px-8 sm:py-16 lg:min-h-[39rem] lg:py-20">
            <div className="relative z-10 flex max-w-[39rem] flex-col justify-center">
              <p className="eyebrow eyebrow--light">A calmer way to ship</p>
              <h1 className="hero-title mt-5">
                Deploy from your repo. <em>Stay close</em> to your users.
              </h1>
              <p className="mt-7 max-w-[37rem] text-lg leading-relaxed text-paper/75 sm:text-xl">
                Ryokai builds from GitHub, runs near your customers in Accra, and lets idle
                apps sleep. You only pay for the minutes your compute actually works.
              </p>

              <div className="mt-9 flex flex-wrap items-center gap-3">
                <Link href="/sign-up" className="hero-cta">
                  Start deploying <span aria-hidden="true">→</span>
                </Link>
                <a href="#cost" className="hero-secondary">
                  Explore the pricing
                </a>
              </div>

              <dl className="proof-rail mt-12 grid max-w-[42rem] grid-cols-3">
                <div>
                  <dt>Source</dt>
                  <dd>GitHub repository</dd>
                </div>
                <div>
                  <dt>Region</dt>
                  <dd>Accra, Ghana</dd>
                </div>
                <div>
                  <dt>Billing</dt>
                  <dd>Cedi wallet</dd>
                </div>
              </dl>
            </div>

            <DeploymentField />
          </div>
        </section>

        <section className="mx-auto max-w-6xl px-5 sm:px-8">
          <div className="hero-caption grid border-x border-b border-ink/15 sm:grid-cols-[1.1fr_1fr]">
            <p className="px-5 py-4 text-sm leading-relaxed text-ink-soft sm:px-7">
              Built for the moments between a first commit and a real customer. No server
              arithmetic, no foreign-currency surprise.
            </p>
            <p className="border-t border-ink/15 px-5 py-4 text-sm text-ink-soft sm:border-l sm:border-t-0 sm:px-7">
              <span className="mr-3 text-cedi">●</span> Local region active · Accra
            </p>
          </div>
        </section>

        <div className="mx-auto max-w-6xl px-5 sm:px-8">
          <section className="grid gap-12 py-16 lg:grid-cols-[1fr_22rem] lg:gap-16 lg:py-24">
            <div className="max-w-[42rem]">
              <p className="eyebrow">Metered, not mysterious</p>
              <h2 className="mt-4 font-display text-4xl leading-none tracking-tight sm:text-5xl">
                An idle app should cost nothing.
              </h2>

              <p className="mt-6 max-w-[52ch] text-lg leading-relaxed text-ink-soft">
                Everything is measured by the minute and visible before you deploy. Set a spending
                limit, top up with mobile money, and keep control without learning cloud billing.
              </p>

              <a href="#cost" className="text-link mt-7 inline-flex">
                Read the rates <span aria-hidden="true">→</span>
              </a>
            </div>

            <SleepMeter />
          </section>

          <section id="cost" className="scroll-mt-8 border-t border-ink pt-12">
            <p className="eyebrow">Transparent pricing</p>
            <h2 className="mt-3 font-display text-3xl">What it costs</h2>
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
        </div>
      </main>

      <footer className="mx-auto mt-20 max-w-6xl border-t border-ink px-5 py-8 sm:px-8">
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

function DeploymentField() {
  return (
    <div className="deployment-field" aria-hidden="true">
      <svg className="deployment-field__grid" viewBox="0 0 640 520" fill="none" preserveAspectRatio="none">
        <path d="M0 102H640M0 206H640M0 310H640M0 414H640M128 0V520M256 0V520M384 0V520M512 0V520" />
        <path className="deployment-field__route" d="M38 390C160 278 195 335 302 252C390 184 436 133 603 88" />
        <path className="deployment-field__route deployment-field__route--quiet" d="M96 78C210 148 321 104 448 196C509 240 554 282 620 328" />
      </svg>
      <div className="field-node field-node--source"><span>GH</span><small>source</small></div>
      <div className="field-node field-node--edge"><span>01</span><small>edge</small></div>
      <div className="field-node field-node--accra"><span className="field-node__pulse" /><strong>Accra</strong><small>local region</small></div>
      <div className="field-node field-node--wallet"><span>₵</span><small>wallet</small></div>
      <p className="deployment-field__legend">RYOKAI / ACCRA-01 / ONLINE</p>
    </div>
  );
}
