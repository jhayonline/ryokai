"use client";

/**
 * The opening.
 *
 * Two halves that argue the same point from opposite directions: the sentence says
 * where your code ends up, and the globe shows it. The globe is the only element on
 * the page the visitor can take hold of, which is the point — "close to your users"
 * is a claim until you spin it round and find Accra lit up.
 */

import Link from "next/link";
import { useState } from "react";
import { Globe } from "./globe.tsx";
import { Arrow, Stroke } from "./marks.tsx";

export function Hero() {
  const [spinning, setSpinning] = useState(true);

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
            <Globe spinning={spinning} />
          </div>
        </div>
      </div>

      <div className="rx-hero__foot">
        <button
          type="button"
          className="rx-iconbtn"
          onClick={() => setSpinning((was) => !was)}
          aria-pressed={!spinning}
        >
          {spinning ? (
            <svg width="11" height="13" viewBox="0 0 11 13" aria-hidden="true">
              <path d="M0 0h3.6v13H0zM7.4 0H11v13H7.4z" fill="currentColor" />
            </svg>
          ) : (
            <svg width="11" height="13" viewBox="0 0 11 13" aria-hidden="true">
              <path d="M0 0l11 6.5L0 13z" fill="currentColor" />
            </svg>
          )}
          <span className="sr-only">
            {spinning ? "Stop the globe" : "Spin the globe"}
          </span>
        </button>

        <p className="rx-label rx-hero__hint">Drag to spin</p>
      </div>
    </section>
  );
}
