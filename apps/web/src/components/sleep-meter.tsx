"use client";

import { useCallback, useEffect, useRef, useState } from "react";

/**
 * The hero: a billing readout that actually goes to sleep.
 *
 * Describing scale-to-zero in a sentence asks the reader to take it on trust.
 * Letting them watch the compute line fall to zero, and then wake it and wait the
 * real couple of seconds for it to come back, teaches both halves of the deal —
 * including the cold start, which is the part a louder page would hide.
 *
 * Nothing here pretends to tick money upward. Rates are per hour and shown as rates;
 * an animated balance would be a fiction, and this is the one component on the page
 * that has to be believable.
 */

type State = "running" | "sleeping" | "waking";

const IDLE_BEFORE_SLEEP_MS = 7000;
const WAKE_MS = 2100;

const COMPUTE_RATE = "0.22";
const STORAGE_RATE = "0.01";

export function SleepMeter() {
  const [state, setState] = useState<State>("running");
  const [wokeCount, setWokeCount] = useState(0);
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null);

  const clear = useCallback(() => {
    if (timer.current !== null) clearTimeout(timer.current);
    timer.current = null;
  }, []);

  useEffect(() => {
    // Under reduced motion the panel settles asleep and waits to be asked, rather
    // than changing on its own while someone is reading the headline beside it.
    const reduced =
      typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    if (reduced) {
      setState("sleeping");
      return;
    }

    if (state === "running") {
      timer.current = setTimeout(() => setState("sleeping"), IDLE_BEFORE_SLEEP_MS);
    }

    if (state === "waking") {
      timer.current = setTimeout(() => {
        setState("running");
        setWokeCount((count) => count + 1);
      }, WAKE_MS);
    }

    return clear;
  }, [state, clear]);

  const wake = (): void => {
    clear();
    setState("waking");
  };

  const asleep = state === "sleeping";

  return (
    <figure className="plate m-0 bg-paper-bright">
      <div className="p-6 sm:p-7">
        <figcaption className="flex items-baseline justify-between gap-4 pb-4">
          <span className="font-display text-lg leading-none">ama-studio</span>
          <span className="text-sm text-ink-soft">production, Accra</span>
        </figcaption>

        <div className="rule flex items-center gap-3 pt-4">
          <Lamp state={state} />
          <span className="text-base">
            {state === "running" && "Running"}
            {state === "sleeping" && "Sleeping"}
            {state === "waking" && "Waking up"}
          </span>
          <span className="ml-auto text-sm text-ink-faint">
            {state === "sleeping" && "no requests for 7 minutes"}
            {state === "waking" && "pulling the image"}
            {state === "running" &&
              (wokeCount === 0 ? "serving" : `woke in ${(WAKE_MS / 1000).toFixed(1)}s`)}
          </span>
        </div>

        <dl className="mt-6 grid grid-cols-[1fr_auto] gap-x-6 gap-y-3 text-base" data-figures>
          <dt className="text-ink-soft">Compute, micro</dt>
          <dd
            className={`text-right tabular-nums ${asleep ? "text-cedi" : "text-charge"}`}
          >
            {asleep ? "₵0.00" : `₵${COMPUTE_RATE}`}
            <span className="text-ink-faint"> /hr</span>
          </dd>

          <dt className="text-ink-soft">Storage, 1 GB</dt>
          <dd className="text-right tabular-nums text-charge">
            ₵{STORAGE_RATE}
            <span className="text-ink-faint"> /hr</span>
          </dd>
        </dl>

        <p className="rule-faint mt-5 pt-4 text-sm leading-relaxed text-ink-soft">
          {asleep
            ? "Compute has stopped billing. Storage has not — your files and database are still there, and still cost something to keep."
            : "After a few minutes without a request, compute stops billing. Storage keeps going."}
        </p>

        <button
          type="button"
          onClick={wake}
          disabled={state !== "sleeping"}
          className="mt-5 w-full border border-ink py-2.5 text-base text-ink transition-colors hover:bg-ink hover:text-paper-bright disabled:border-ink/25 disabled:bg-transparent disabled:text-ink-faint"
        >
          {state === "sleeping" ? "Send it a request" : "Serving requests"}
        </button>
      </div>
    </figure>
  );
}

/** A small engraved indicator: filled when running, hollow when asleep. */
function Lamp({ state }: { state: State }) {
  const base = "inline-block h-2.5 w-2.5 rounded-full border transition-colors";

  if (state === "running") {
    return <span className={`${base} border-cedi bg-cedi`} aria-hidden="true" />;
  }
  if (state === "waking") {
    return <span className={`${base} animate-pulse border-gold bg-gold`} aria-hidden="true" />;
  }
  return <span className={`${base} border-ink-faint bg-transparent`} aria-hidden="true" />;
}
