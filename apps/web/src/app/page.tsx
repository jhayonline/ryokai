import { Answers } from "@/components/landing/answers.tsx";
import { Argument } from "@/components/landing/argument.tsx";
import { Brief } from "@/components/landing/brief.tsx";
import { Footer } from "@/components/landing/footer.tsx";
import { Frameworks } from "@/components/landing/frameworks.tsx";
import { Hero } from "@/components/landing/hero.tsx";
import { Nav } from "@/components/landing/nav.tsx";
import { Rates } from "@/components/landing/rates.tsx";
import { Reasons } from "@/components/landing/reasons.tsx";
import { Reel } from "@/components/landing/reel.tsx";
import { priceList } from "@/lib/money.ts";
import { publishedWakeLatency } from "@/server/sleep.ts";
import "./landing.css";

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
    <div className="rx-page">
      <Nav />

      <main>
        <Hero />
        <Frameworks />
        <Argument />
        <Reel />
        <Rates rates={rates} />
        <Reasons wakes={wakes} />
        <Answers />
        <Brief />
      </main>

      <Footer />
    </div>
  );
}
