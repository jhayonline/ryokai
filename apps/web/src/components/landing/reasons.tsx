"use client";

/**
 * Four reasons, four exhibits.
 *
 * The left column makes a claim and the right column has to back it up, which is why
 * each tab gets a different panel rather than four variations on a feature card: a
 * conversation, a price list, a pipeline and a measurement. Two of the four are read
 * from the same tables the product bills and the warden measures from, so this
 * section cannot drift away from the thing it describes.
 *
 * The section pins while you scroll through it and the exhibit advances with you, so
 * reading the four reasons is the same gesture as reading the rest of the page
 * rather than a thing you have to notice is clickable. The tabs still work, and
 * clicking one scrolls to its stretch; on a short viewport, where pinning something
 * taller than the screen would trap the reader, the pin is dropped and they go back
 * to being plain tabs.
 */

import { useEffect, useRef, useState } from "react";
import type { PublishedWakeLatency } from "@/server/sleep.ts";
import { Stroke } from "./marks.tsx";

const TABS = [
  {
    key: "config",
    tab: "No config",
    step: "Nothing to configure",
    claim: ["We read ", "your repo."],
    note: "No Dockerfile to write. No pipeline to maintain.",
  },
  {
    key: "cedis",
    tab: "Cedis",
    step: "Priced where you are",
    claim: ["Every figure ", "is in cedis."],
    note: "Mobile money, or a card from your own bank.",
  },
  {
    key: "live",
    tab: "Push to live",
    step: "One path, every time",
    claim: ["Push once, ", "live in a minute."],
    note: "Each release is an image you can go back to.",
  },
  {
    key: "plain",
    tab: "Straight talk",
    step: "Including the bad part",
    claim: ["Sleeping apps ", "still pay rent."],
    note: "Compute stops. The disk does not. Here is what that costs.",
  },
] as const;

export function Reasons({
  wakes,
}: {
  wakes: readonly PublishedWakeLatency[] | null;
}) {
  const [active, setActive] = useState(0);
  const current = TABS[active] ?? TABS[0];

  const track = useRef<HTMLDivElement>(null);
  const pin = useRef<HTMLDivElement>(null);
  const bar = useRef<HTMLSpanElement>(null);
  const reduced = useRef(false);

  // The scroll handler is registered once and has to read the current tab without
  // being torn down and rebuilt every time it changes one.
  const at = useRef(0);
  at.current = active;

  /*
   * The geometry is measured when it can change and never while scrolling.
   *
   * Reading offsetHeight and getBoundingClientRect inside a scroll handler forces a
   * layout on every tick; caching them leaves the handler as arithmetic over
   * scrollY, which also means it does not have to wait for an animation frame to
   * deliver it. On a page carrying a WebGL globe, frames are not something to make
   * reading the scroll position depend on.
   *
   * Null when the pin is off, which is the signal for everything else to fall back
   * to clicking.
   */
  const reach = useRef<{ start: number; travel: number } | null>(null);

  const remeasure = () => {
    const outer = track.current;
    const inner = pin.current;
    if (outer === null || inner === null) {
      reach.current = null;
      return;
    }

    const travel = outer.offsetHeight - inner.offsetHeight;
    if (travel <= 0) {
      reach.current = null;
      return;
    }

    // From the viewport rather than offsetTop: the track's offset parent is the
    // section, which is positioned, so offsetTop is zero and says nothing about
    // where on the page this is.
    const top = Number.parseFloat(getComputedStyle(inner).top) || 0;
    reach.current = {
      travel,
      start: outer.getBoundingClientRect().top + window.scrollY - top,
    };
  };

  useEffect(() => {
    const outer = track.current;
    if (outer === null) return;

    reduced.current = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    const paint = () => {
      const here = reach.current;

      if (here === null) {
        // Not pinned. The rule follows whichever tab was clicked instead.
        if (bar.current !== null) {
          bar.current.style.width = `${((at.current + 1) / TABS.length) * 100}%`;
        }
        return;
      }

      const gone = Math.min(
        1,
        Math.max(0, (window.scrollY - here.start) / here.travel),
      );

      if (bar.current !== null) bar.current.style.width = `${gone * 100}%`;

      const next = Math.min(TABS.length - 1, Math.floor(gone * TABS.length));
      setActive((was) => (was === next ? was : next));
    };

    const settle = () => {
      remeasure();
      paint();
    };

    settle();

    // Fonts landing and the exhibit changing height both move the track under us.
    const watcher = new ResizeObserver(settle);
    watcher.observe(outer);

    window.addEventListener("scroll", paint, { passive: true });
    window.addEventListener("resize", settle);

    return () => {
      watcher.disconnect();
      window.removeEventListener("scroll", paint);
      window.removeEventListener("resize", settle);
    };
  }, []);

  /** Clicking a tab means "take me to that part of the scroll", not "swap the card". */
  const show = (index: number) => {
    remeasure();
    const here = reach.current;

    if (here === null) {
      setActive(index);
      return;
    }

    const step = here.travel / TABS.length;
    window.scrollTo({
      top: here.start + step * (index + 0.5),
      behavior: reduced.current ? "auto" : "smooth",
    });
  };

  return (
    <section id="why" className="rx-light rx-reasons-section">
      <div className="rx-reasons-track" ref={track}>
        <div className="rx-reasons-pin" ref={pin}>
          <div className="rx-shell">
            <div className="rx-reasons">
              <div>
                <h2 className="rx-headline">
                  <span className="rx-stroke">
                    Why teams
                    <Stroke />
                  </span>
                  <br />
                  build on Ryokai
                </h2>

                <div style={{ marginTop: "clamp(2.5rem, 5vw, 4.5rem)" }}>
                  <p className="rx-reason__step rx-label">
                    <b>{String(active + 1).padStart(2, "0")}</b>
                    <i aria-hidden="true" />
                    {current.step}
                  </p>

                  <h3 className="rx-reason__claim">
                    {current.claim[0]}
                    <em>{current.claim[1]}</em>
                  </h3>

                  <p className="rx-lede" style={{ marginTop: "1.1rem" }}>
                    {current.note}
                  </p>
                </div>

                <div
                  className="rx-tabs"
                  role="tablist"
                  aria-label="Why teams build on Ryokai"
                >
                  {TABS.map((tab, index) => (
                    <button
                      key={tab.key}
                      type="button"
                      role="tab"
                      className="rx-tab"
                      aria-selected={index === active}
                      aria-controls={`rx-panel-${tab.key}`}
                      id={`rx-tab-${tab.key}`}
                      onClick={() => show(index)}
                    >
                      <b>{String(index + 1).padStart(2, "0")}</b>
                      {tab.tab}
                    </button>
                  ))}
                </div>

                <div className="rx-progress" aria-hidden="true">
                  <span ref={bar} />
                </div>
              </div>

              <div>
                <div className="rx-desk__bar">
                  <span className="rx-desk__wordmark">
                    Ryo<b>kai</b>
                  </span>
                  <span className="rx-label" style={{ color: "var(--rx-on-light-dim)" }}>
                    Deploy desk
                  </span>
                  <span className="rx-desk__note">Illustrative</span>
                </div>

                <div className="rx-desk-stack">
                  {TABS.map((tab, index) => (
                    <div
                      key={tab.key}
                      className="rx-desk"
                      role="tabpanel"
                      id={`rx-panel-${tab.key}`}
                      aria-labelledby={`rx-tab-${tab.key}`}
                      data-on={index === active ? "" : undefined}
                      inert={index !== active}
                    >
                      {tab.key === "config" && <Conversation />}
                      {tab.key === "cedis" && <Wallet />}
                      {tab.key === "live" && <Pipeline />}
                      {tab.key === "plain" && <ColdStarts wakes={wakes} />}
                    </div>
                  ))}
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>
    </section>
  );
}

function Conversation() {
  return (
    <>
      <div className="rx-msg">
        <span className="rx-msg__who">YOU</span>
        <div>
          <p className="rx-msg__name">A developer</p>
          <p className="rx-msg__text">
            It is a Django app with a Postgres database and a worker. What do I have to
            set up before it will run?
          </p>
        </div>
      </div>

      <div className="rx-msg rx-msg--us">
        <span className="rx-msg__who">RK</span>
        <div>
          <p className="rx-msg__name">Ryokai</p>
          <p className="rx-msg__text">
            Nothing. We found <mark>manage.py</mark>, so this builds with Gunicorn and
            starts on the port we hand it. The database is one click and the worker is a
            second process from the same image.{" "}
            <mark>You approve the plan before anything runs.</mark>
          </p>
        </div>
      </div>

      <div className="rx-desk__foot">
        <span className="rx-tag">Django</span>
        <span className="rx-tag">Postgres</span>
        <span className="rx-tag">Worker</span>
        <span className="rx-desk__verdict">Plan ready ✓</span>
      </div>
    </>
  );
}

/**
 * The wallet.
 *
 * Prepaid, because the alternative is a card on file and a bill that can surprise
 * you, and a developer in Accra paying in cedis has no appetite for either. The
 * channels are named in full: a page that lists only the three mobile networks tells
 * everyone who banks instead that the product is not for them.
 */
function Wallet() {
  const lines = [
    { label: "Top-up · MTN MoMo", amount: "+₵100.00", tone: "" },
    { label: "Compute · nano, 18 days", amount: "−₵17.99", tone: "" },
    { label: "Storage · 4 GB", amount: "−₵0.19", tone: "is-charged" },
    { label: "Asleep · 14 hours today", amount: "₵0.00", tone: "is-free" },
  ];

  return (
    <>
      <div className="rx-desk__bar" style={{ marginBottom: "1.8rem" }}>
        <strong style={{ fontWeight: 600 }}>Wallet</strong>
        <span
          className="rx-label"
          style={{ marginLeft: "auto", color: "var(--rx-on-dark-dim)" }}
        >
          Prepaid · cedis
        </span>
      </div>

      <p className="rx-wallet__balance">₵81.82</p>
      <p className="rx-label" style={{ color: "var(--rx-on-dark-dim)" }}>
        Balance
      </p>

      <table className="rx-ledger" style={{ marginTop: "2rem" }}>
        <caption className="sr-only">This month, so far</caption>
        <tbody>
          {lines.map((line) => (
            <tr key={line.label}>
              <td>{line.label}</td>
              <td className={`is-num ${line.tone}`}>{line.amount}</td>
            </tr>
          ))}
        </tbody>
      </table>

      <p className="rx-msg__text" style={{ marginTop: "1.6rem", maxWidth: "48ch" }}>
        Top up from MTN MoMo, Telecel Cash or AT Money — or with a Visa or Mastercard
        from the bank where you already keep your money. The worst a bad month can
        cost you is what you put in it.
      </p>

      <div className="rx-desk__foot">
        <span className="rx-tag">MTN MoMo</span>
        <span className="rx-tag">Telecel Cash</span>
        <span className="rx-tag">AT Money</span>
        <span className="rx-desk__verdict">No card on file ✓</span>
      </div>
    </>
  );
}

function Pipeline() {
  const steps = [
    { title: "Push", detail: "To any branch you have connected" },
    { title: "Detect", detail: "Framework, build command, start command" },
    { title: "Build", detail: "One image, tagged and kept" },
    { title: "Release", detail: "Swapped in when it answers" },
    { title: "Live", detail: "Or rolled back to the one that worked" },
  ];

  return (
    <>
      <div className="rx-desk__bar" style={{ marginBottom: "1.8rem" }}>
        <strong style={{ fontWeight: 600 }}>ama-studio/checkout</strong>
        <span
          className="rx-label"
          style={{ marginLeft: "auto", color: "var(--rx-on-dark-dim)" }}
        >
          main · release 0042
        </span>
      </div>

      <ol className="rx-steps">
        {steps.map((step) => (
          <li key={step.title}>
            <i aria-hidden="true" />
            <span>
              <b>{step.title}</b>
              <span>{step.detail}</span>
            </span>
          </li>
        ))}
      </ol>

      <div className="rx-desk__foot">
        <span className="rx-desk__verdict" style={{ marginLeft: 0 }}>
          54 seconds, start to finish
        </span>
      </div>
    </>
  );
}

/**
 * The cold start, from the platform's own records.
 *
 * Every host that sells scale-to-zero calls the wake "almost instant" and none of
 * them says how they know. This is the measured figure and the number of wakes
 * behind it — and nothing at all when there is nothing, because an empty table is a
 * truer sentence than a confident number with no measurements under it.
 */
function ColdStarts({ wakes }: { wakes: readonly PublishedWakeLatency[] | null }) {
  return (
    <>
      <p className="rx-msg__text" style={{ color: "#fff", maxWidth: "46ch" }}>
        Compute really does fall to nothing while your application sleeps. The disk and
        the database do not — they keep costing at the storage rate. That is the whole
        catch, and it is here rather than in a footnote.
      </p>

      <p className="rx-msg__text" style={{ marginTop: "1.4rem", maxWidth: "46ch" }}>
        The first request after a sleep waits. Here is how long, measured — not
        benchmarked on a good day.
      </p>

      {wakes === null || wakes.length === 0 ? (
        <p className="rx-msg__text" style={{ marginTop: "0.9rem", maxWidth: "46ch" }}>
          Not enough wakes measured yet to publish a figure. This fills in from real
          traffic rather than from a benchmark run on a good day.
        </p>
      ) : (
        <table className="rx-ledger" style={{ marginTop: "1rem" }}>
          <caption className="sr-only">
            Measured cold start by framework, over the last seven days
          </caption>
          <thead>
            <tr>
              <th scope="col">Framework</th>
              <th scope="col" className="is-num">
                Typical
              </th>
              <th scope="col" className="is-num">
                Slowest 5%
              </th>
              <th scope="col" className="is-num">
                Wakes
              </th>
            </tr>
          </thead>
          <tbody>
            {wakes.slice(0, 5).map((wake) => (
              <tr key={wake.framework}>
                <td>{wake.framework}</td>
                <td className="is-num">{(wake.p50Ms / 1000).toFixed(1)}s</td>
                <td className="is-num">{(wake.p95Ms / 1000).toFixed(1)}s</td>
                <td className="is-num" style={{ color: "var(--rx-on-dark-faint)" }}>
                  {wake.measured}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}

      <div className="rx-desk__foot">
        <span className="rx-tag">Compute stops</span>
        <span className="rx-tag">Storage charges</span>
        <span className="rx-desk__verdict">Both on this page ✓</span>
      </div>
    </>
  );
}
