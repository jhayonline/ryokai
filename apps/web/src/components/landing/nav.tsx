"use client";

/**
 * The floating bar.
 *
 * It is translucent on purpose. The page alternates between a near-black room and a
 * near-white one, and a bar that picked a side would be wrong half the time; a sheet
 * of frosted glass is right in both, and over the violet footer it goes lavender
 * without anyone having to write that rule down.
 *
 * The brand plate stays opaque, because a logo that dissolves is not a logo.
 */

import Link from "next/link";
import { useEffect, useState } from "react";

const LINKS = [
  { href: "#stacks", label: "Frameworks", note: "01" },
  { href: "#work", label: "How a deploy goes", note: "02" },
  { href: "#why", label: "Why Ryokai", note: "03" },
  { href: "#start", label: "Start a deploy", note: "04" },
];

export function Nav() {
  const [open, setOpen] = useState(false);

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
      <header className="rx-nav" data-open={open}>
        <div className="rx-nav__bar">
          <Link className="rx-nav__brand" href="/" aria-label="Ryokai home">
            Ryo<b>kai</b>
          </Link>

          <button
            type="button"
            className="rx-nav__menu"
            aria-expanded={open}
            aria-controls="rx-drawer"
            onClick={() => setOpen((was) => !was)}
          >
            {open ? "Close" : "Menu"}
            <span className="rx-nav__rules" aria-hidden="true">
              <i />
              <i />
            </span>
          </button>
        </div>
      </header>

      <div className="rx-drawer" id="rx-drawer" data-open={open} inert={!open}>
        <ul className="rx-drawer__links">
          {LINKS.map((link) => (
            <li key={link.href}>
              <a href={link.href} onClick={() => setOpen(false)}>
                <span>{link.note}</span>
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
