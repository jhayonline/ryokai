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

          <section className="chapter-section">
            <ChapterLabel number="01" label="Deploy" detail="repository → build → live" />
            <div className="chapter-intro">
              <p className="eyebrow">From commit to customer</p>
              <h2>Shipping should feel like sending a message.</h2>
              <p>Connect only the repositories you choose. Ryokai detects the work, prepares the release, and gives it a home close to the people using it.</p>
            </div>
            <DeployJournal />
          </section>

          <section className="chapter-section">
            <ChapterLabel number="02" label="Run nearby" detail="Accra-first infrastructure" />
            <div className="chapter-intro chapter-intro--split">
              <div>
                <p className="eyebrow">Infrastructure that stays nearby</p>
                <h2>Built here. Served here.</h2>
              </div>
              <p>When your audience is in Ghana, your application should not take the scenic route through another continent. Ryokai keeps your application close to the people it is for.</p>
            </div>
            <RegionField />
          </section>

          <section className="chapter-section">
            <ChapterLabel number="03" label="Spend with intent" detail="prepaid, visible, controlled" />
            <div className="wallet-layout">
              <div className="chapter-intro">
                <p className="eyebrow">A wallet with a hard edge</p>
                <h2>Cloud costs should never be a surprise.</h2>
                <p>Top up in cedis, see exactly what is running, and choose the point at which compute stops. Your application sleeps; your data stays put.</p>
                <Link href="/sign-up" className="text-link mt-7 inline-flex">Create your wallet <span aria-hidden="true">→</span></Link>
              </div>
              <WalletLedger />
            </div>
          </section>

          <section className="closing-cta">
            <p className="eyebrow">Your next release</p>
            <h2>Ready when your repository is.</h2>
            <p>Start with the code you have. Keep the control you need.</p>
            <div className="mt-8 flex flex-wrap gap-3">
              <Link href="/sign-up" className="hero-cta">Start deploying <span aria-hidden="true">→</span></Link>
              <Link href="/sign-in" className="closing-cta__secondary">Sign in</Link>
            </div>
          </section>
        </div>
      </main>

      <footer className="site-footer">
        <div className="mx-auto grid max-w-6xl gap-12 px-5 py-14 sm:px-8 md:grid-cols-[1.1fr_1fr]">
          <div>
            <Link href="/" className="brand-mark brand-mark--footer"><span aria-hidden="true" className="brand-mark__glyph">R</span><span>Ryokai</span></Link>
            <p className="mt-5 max-w-sm text-base leading-relaxed">Application hosting, operated in Ghana. Built for people who would rather ship than administer servers.</p>
          </div>
          <div className="grid grid-cols-2 gap-8 text-sm">
            <div><p className="footer-label">Platform</p><a href="#cost">Pricing</a><a href="#cost">Scale to zero</a><Link href="/sign-up">Deploy an app</Link></div>
            <div><p className="footer-label">Account</p><Link href="/sign-in">Sign in</Link><Link href="/sign-up">Create account</Link><span>Accra, Ghana</span></div>
          </div>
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

function ChapterLabel({ number, label, detail }: { number: string; label: string; detail: string }) {
  return <div className="chapter-label"><span>{number}</span><strong>{label}</strong><small>{detail}</small></div>;
}

function DeployJournal() {
  return <div className="deploy-journal">
    <div className="deploy-journal__steps"><span>GitHub</span><i /> <span>Build image</span><i /> <span>Accra region</span><i /> <span className="is-live">Live</span></div>
    <div className="deploy-journal__terminal"><div><span>ryokai</span> / ama-studio / production</div><p><b>✓</b> Repository connected</p><p><b>✓</b> Framework detected: Next.js</p><p><b>✓</b> Certificate issued</p><p><b>✓</b> Release is serving in Accra</p><footer><span>release 0042</span><span>ready</span></footer></div>
  </div>;
}

function RegionField() {
  return <div className="region-field"><svg viewBox="0 0 1000 360" aria-hidden="true"><path d="M55 254C220 120 365 310 502 191S777 81 951 132" /><path d="M79 78C260 181 401 58 630 174S826 265 950 226" /><circle cx="502" cy="191" r="42" /><circle cx="502" cy="191" r="7" /></svg><div className="region-field__copy"><strong>Accra</strong><span>local region</span></div><div className="region-field__notes"><span>your repository</span><span>your users</span></div></div>;
}

function WalletLedger() {
  return <aside className="wallet-ledger"><header><span>RYOKAI WALLET</span><b>₵ 48.60</b></header><div><span>Compute this month</span><strong>₵ 12.40</strong></div><div><span>Storage this month</span><strong>₵ 3.00</strong></div><div><span>Spending limit</span><strong>₵ 60.00</strong></div><div className="wallet-ledger__meter"><span /><small>₵ 11.40 remaining before pause</small></div><footer><i /> compute pauses at your limit</footer></aside>;
}
