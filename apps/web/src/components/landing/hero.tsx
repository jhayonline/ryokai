/**
 * The opening.
 *
 * Two halves that argue the same point from opposite directions: the sentence says
 * where your code ends up, and the globe shows it. The globe is the only element on
 * the page the visitor can take hold of, which is the point — "close to your users"
 * is a claim until you spin it round and find Accra lit up.
 */

import Link from "next/link";
import { Globe } from "./globe.tsx";
import { Arrow, Stroke } from "./marks.tsx";

export function Hero() {
  return (
    <section className="rx-hero rx-dark rx-screen">
      <div className="rx-shell">
        <div className="rx-hero__grid">
          <div className="rx-hero__copy">
            <h1 className="rx-display rx-hero__display">
              Your code
              <br />
              finds its{" "}
              <span className="rx-stroke">
                <span className="rx-counter">region.</span>
                <Stroke />
              </span>
            </h1>

            <p className="rx-lede" style={{ marginTop: "2.4rem" }}>
              Ryokai builds your repository, runs it a few milliseconds from Accra,
              and stops charging for compute the moment it goes idle.
            </p>

            <div className="rx-hero__actions">
              <Link className="rx-btn" href="/sign-up">
                Start deploying
                <Arrow />
              </Link>
              <a className="rx-btn rx-btn--ghost" href="#rates">
                See the rates
                <Arrow />
              </a>
            </div>
          </div>

          <div className="rx-hero__stage">
            <Globe />
          </div>
        </div>
      </div>

      <div className="rx-hero__foot">
        <p className="rx-label rx-hero__hint">Drag to spin</p>
      </div>
    </section>
  );
}
