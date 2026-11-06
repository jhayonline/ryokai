"use client";

/**
 * The sentence that has to land.
 *
 * It arrives grey and fills in word by word as you scroll past it, which is the one
 * piece of unprompted motion on the page. It earns its place because the sentence is
 * the product's whole argument, and because reading it slowly is the point: the
 * clause people skim past is the one about the server that sits there.
 */

import { useEffect, useRef, useState } from "react";

const SENTENCE =
  "We charge for the minutes your application actually runs, not for a server that sits there being yours.";

const WORDS = SENTENCE.split(" ");

export function Argument() {
  const host = useRef<HTMLParagraphElement>(null);
  const [lit, setLit] = useState(0);

  useEffect(() => {
    const element = host.current;
    if (element === null) return;

    if (window.matchMedia("(prefers-reduced-motion: reduce)").matches) {
      setLit(WORDS.length);
      return;
    }

    let queued = false;

    const measure = () => {
      queued = false;
      const box = element.getBoundingClientRect();
      // Nought when the sentence is still below the fold, one by the time its top
      // edge has reached a third of the way up the screen.
      const span = window.innerHeight * 0.62;
      const travelled = window.innerHeight * 0.86 - box.top;
      const progress = Math.min(1, Math.max(0, travelled / span));
      setLit(Math.round(progress * WORDS.length));
    };

    const onScroll = () => {
      if (queued) return;
      queued = true;
      requestAnimationFrame(measure);
    };

    measure();
    window.addEventListener("scroll", onScroll, { passive: true });
    window.addEventListener("resize", onScroll);

    return () => {
      window.removeEventListener("scroll", onScroll);
      window.removeEventListener("resize", onScroll);
    };
  }, []);

  return (
    <section className="rx-light rx-band">
      <div className="rx-shell">
        <p className="rx-argument" ref={host}>
          {WORDS.map((word, index) => (
            <span
              // Words repeat in the sentence, so position is the identity here.
              key={index}
              className={index < lit ? "is-lit" : undefined}
            >
              {word}{" "}
            </span>
          ))}
        </p>
      </div>
    </section>
  );
}
