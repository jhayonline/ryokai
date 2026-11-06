"use client";

/**
 * The bar.
 *
 * Full width, square, sitting on the page rather than floating above it in a
 * capsule. At the very top it is nothing at all — no background, no rule — so the
 * hero reads edge to edge and the globe is not competing with a slab of chrome. The
 * moment you scroll it takes on a background, and that background is read from
 * whatever section is underneath it: the page alternates between a dark room and a
 * light one, and a full-width bar is too big to split the difference the way a small
 * pill could.
 *
 * The hairline along the bottom doubles as the read-through: it fills violet as you
 * move down the page, and the section you are currently in is the one lit in the
 * link row. Both are facts about where you are, which is the only thing a nav on a
 * one-page site is really for.
 */

import Link from "next/link";
import { useEffect, useRef, useState } from "react";
import { Arrow } from "./marks.tsx";

const LINKS = [
  { href: "#stacks", label: "Frameworks" },
  { href: "#work", label: "How it goes" },
  { href: "#rates", label: "Rates" },
  { href: "#why", label: "Why Ryokai" },
];

/** How far down the bar has to be before it stops being invisible. */
const LIFT_AT = 28;

export function Nav() {
  const [open, setOpen] = useState(false);
  const bar = useRef<HTMLElement>(null);
  const rule = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    const element = bar.current;
    if (element === null) return;

    /*
     * .rx-dark and .rx-light already say which room a section is in — that is the
     * whole contract of the design system — so the bar asks them rather than being
     * told again in a second attribute.
     */
    const rooms = Array.from(
      document.querySelectorAll<HTMLElement>(".rx-dark, .rx-light, .rx-footer"),
    );
    const marks = LINKS.map((link) =>
      document.querySelector<HTMLElement>(link.href),
    );
    const tabs = Array.from(
      element.querySelectorAll<HTMLElement>(".rx-nav__links a"),
    );

    let queued = false;

    const measure = () => {
      queued = false;

      const y = window.scrollY;
      element.dataset["lifted"] = String(y > LIFT_AT);

      // Which room the bar's own middle is sitting in.
      const probe = y + element.offsetHeight / 2;
      for (const room of rooms) {
        const top = room.offsetTop;
        if (probe >= top && probe < top + room.offsetHeight) {
          element.dataset["room"] = room.classList.contains("rx-light")
            ? "light"
            : "dark";
          break;
        }
      }

      const travel = document.documentElement.scrollHeight - window.innerHeight;
      if (rule.current !== null) {
        rule.current.style.transform = `scaleX(${travel > 0 ? y / travel : 0})`;
      }

      // The section whose top has most recently passed under the bar.
      let current = -1;
      marks.forEach((mark, index) => {
        if (mark !== null && mark.getBoundingClientRect().top <= 140) current = index;
      });

      tabs.forEach((tab, index) => {
        const on = index === current;
        tab.toggleAttribute("data-on", on);
        if (on) tab.setAttribute("aria-current", "true");
        else tab.removeAttribute("aria-current");
      });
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

  useEffect(() => {
    if (!open) return;

    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };

    // The drawer covers the page, so the page should not scroll behind it.
    const previous = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    window.addEventListener("keydown", onKey);

    return () => {
      document.body.style.overflow = previous;
      window.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <>
      <header className="rx-nav" ref={bar} data-room="dark" data-open={open}>
        <Link className="rx-nav__brand" href="/" aria-label="Ryokai home">
          Ryo<b>kai</b>
        </Link>

        <nav className="rx-nav__links" aria-label="Sections">
          {LINKS.map((link) => (
            <a key={link.href} href={link.href}>
              {link.label}
            </a>
          ))}
        </nav>

        <div className="rx-nav__actions">
          <Link className="rx-nav__plain" href="/sign-in">
            Sign in
          </Link>
          <Link className="rx-nav__cta" href="/sign-up">
            Start deploying
            <Arrow />
          </Link>
        </div>

        <button
          type="button"
          className="rx-nav__menu"
          aria-expanded={open}
          aria-controls="rx-drawer"
          onClick={() => setOpen((was) => !was)}
        >
          {open ? "Close" : "Menu"}
        </button>

        <span className="rx-nav__rule" ref={rule} aria-hidden="true" />
      </header>

      <div className="rx-drawer" id="rx-drawer" data-open={open} inert={!open}>
        <ul className="rx-drawer__links">
          {LINKS.map((link, index) => (
            <li key={link.href}>
              <a href={link.href} onClick={() => setOpen(false)}>
                <span>{String(index + 1).padStart(2, "0")}</span>
                {link.label}
              </a>
            </li>
          ))}
          <li>
            <Link href="/sign-up" onClick={() => setOpen(false)}>
              <span>05</span>
              Start deploying
            </Link>
          </li>
          <li>
            <Link href="/sign-in" onClick={() => setOpen(false)}>
              <span>06</span>
              Sign in
            </Link>
          </li>
        </ul>

        <div className="rx-drawer__foot rx-label">
          <span>Accra, Ghana</span>
          <a href="mailto:hello@ryokai.gh">hello@ryokai.gh</a>
        </div>
      </div>
    </>
  );
}
