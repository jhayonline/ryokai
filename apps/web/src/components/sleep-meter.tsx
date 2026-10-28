"use client";

import { useEffect, useRef, useState } from "react";
import { cedis, computeRatePerMinute } from "@/lib/money.ts";

/**
 * The one thing on this page that moves.
 *
 * Every hosting company says "scale to zero". This shows it: a cost that climbs while
 * requests arrive, stops dead when the last one stops, and a second figure that keeps
 * climbing regardless, because the disk is still there. The uncomfortable half is the
 * reason the component exists — anyone can animate a number going up.
 *
 * The compute rate is the real one from the contract's price list, so this cannot
 * drift from what the meter would actually charge.
 */

/** One simulated minute, in real milliseconds. Fast enough to watch. */
const TICK_MS = 420;

/** Minutes of traffic, then the quiet. The loop is 36 simulated minutes. */
const AWAKE_MINUTES = 11;
const CYCLE_MINUTES = 36;

const SIZE = "small";
/** A gigabyte of disk, charged whether or not anything is running. */
const STORAGE_MICROPESEWAS_PER_MINUTE = 3_472n;

export function SleepMeter() {
  const [minute, setMinute] = useState(0);
  const [running, setRunning] = useState(true);
  const frame = useRef<ReturnType<typeof setInterval> | null>(null);

  useEffect(() => {
    const reduced =
      typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    // Reduced motion gets the end state, not a frozen start: the point is the
    // comparison between the two figures, and that only exists once time has passed.
    if (reduced) {
      setMinute(CYCLE_MINUTES - 1);
      setRunning(false);
      return;
    }

    if (!running) return;

    frame.current = setInterval(() => {
      setMinute((value) => (value + 1) % CYCLE_MINUTES);
    }, TICK_MS);

    return () => {
      if (frame.current !== null) clearInterval(frame.current);
    };
  }, [running]);

  const awake = minute < AWAKE_MINUTES;
  const computeMinutes = Math.min(minute, AWAKE_MINUTES);

  const compute = computeRatePerMinute(SIZE) * BigInt(computeMinutes);
  const storage = STORAGE_MICROPESEWAS_PER_MINUTE * BigInt(minute);

  return (
    <figure className="m-0">
      <div className="panel">
        <div className="panel__bar">
          <span className={`pip ${awake ? "" : "pip--asleep"}`} aria-hidden="true" />
          <span>production · accra-1</span>
          <span className="ml-auto">{awake ? "serving" : "asleep"}</span>
        </div>

        <div className="panel__body">
          {/* The whole half hour is drawn at once and a playhead sweeps it. Growing
              the bars one at a time left most of the track as a two-pixel stub, which
              reads as something unfinished rather than as something idle. */}
          <div
            className="track"
            role="img"
            aria-label={
              awake
                ? "Requests arriving; compute is being charged."
                : "No requests. Compute has stopped being charged; storage has not."
            }
          >
            {/* self-stretch matters: the bars are sized as a percentage, and a
                percentage height against an auto-height parent resolves to nothing —
                which rendered eleven invisible bars. */}
            <span className="flex flex-[11] items-end gap-[3px] self-stretch">
              {Array.from({ length: AWAKE_MINUTES }, (_, index) => (
                <span
                  key={index}
                  className={`flex-1 rounded-[1px] ${
                    index <= minute ? "bg-cedi" : "bg-cedi/20"
                  }`}
                  style={{ height: `${26 + ((index * 37) % 62)}%` }}
                />
              ))}
            </span>

            <span className="asleep-band flex-[25] self-stretch" />

            <span
              className="track__head"
              style={{ left: `${((minute + 1) / CYCLE_MINUTES) * 100}%` }}
              aria-hidden="true"
            />
          </div>

          <div className="mt-1.5 flex gap-[3px] font-mono text-[0.6875rem] text-ink-faint">
            <span className="flex-[11]">awake</span>
            <span className="flex-[25] text-charge">
              {awake ? "asleep" : `asleep ${minute - AWAKE_MINUTES + 1}m · compute ₵0.00`}
            </span>
          </div>

          <dl className="mt-4 grid grid-cols-2 gap-px bg-rule">
            <div className="bg-paper p-3">
              <dt className="text-sm text-ink-soft">Compute</dt>
              <dd className="mt-0.5 font-mono text-xl tabular-nums text-ink">
                {cedis(compute)}
              </dd>
              <dd className="mt-1 text-[0.8125rem] text-ink-faint">
                {awake ? "charging" : "stopped at sleep"}
              </dd>
            </div>

            <div className="bg-paper p-3">
              <dt className="text-sm text-ink-soft">Storage</dt>
              <dd className="mt-0.5 font-mono text-xl tabular-nums text-charge">
                {cedis(storage)}
              </dd>
              <dd className="mt-1 text-[0.8125rem] text-ink-faint">still charging</dd>
            </div>
          </dl>
        </div>
      </div>

      <figcaption className="mt-3 flex items-center gap-3 text-[0.8125rem] text-ink-faint">
        <span>1 GB disk on a {SIZE} process, at published rates.</span>
        <button
          type="button"
          onClick={() => setRunning((value) => !value)}
          className="ml-auto text-link text-[0.8125rem]"
        >
          {running ? "Pause" : "Play"}
        </button>
      </figcaption>
    </figure>
  );
}
