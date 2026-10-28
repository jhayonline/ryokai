"use client";

import Link from "next/link";
import { useEffect, useRef, useState } from "react";

interface Choice {
  readonly slug: string;
  readonly name: string;
  readonly role: string;
}

/**
 * Which workspace you are in, and a way to leave it.
 *
 * When there is only one it is a label, not a control. Offering a menu that opens on
 * a single entry is the kind of chrome that makes a product feel bigger than it is
 * and wastes a click proving otherwise.
 */
export function WorkspaceSwitcher({
  current,
  choices,
}: {
  current: Choice;
  choices: readonly Choice[];
}) {
  const [open, setOpen] = useState(false);
  const container = useRef<HTMLDivElement>(null);

  useEffect(() => {
    if (!open) return;

    function dismiss(event: MouseEvent | KeyboardEvent) {
      if (event instanceof KeyboardEvent) {
        if (event.key === "Escape") setOpen(false);
        return;
      }
      if (!container.current?.contains(event.target as Node)) setOpen(false);
    }

    document.addEventListener("mousedown", dismiss);
    document.addEventListener("keydown", dismiss);
    return () => {
      document.removeEventListener("mousedown", dismiss);
      document.removeEventListener("keydown", dismiss);
    };
  }, [open]);

  const label = (
    <>
      <span className="switcher__glyph" aria-hidden="true">
        {current.name.slice(0, 1).toUpperCase()}
      </span>
      <span className="min-w-0 flex-1 text-left">
        <span className="block truncate text-[0.9375rem] font-semibold text-ink">
          {current.name}
        </span>
        <span className="block text-[0.75rem] text-ink-faint">{current.role}</span>
      </span>
    </>
  );

  if (choices.length < 2) {
    return <div className="switcher switcher--static">{label}</div>;
  }

  return (
    <div ref={container} className="relative">
      <button
        type="button"
        onClick={() => setOpen((value) => !value)}
        aria-expanded={open}
        aria-haspopup="menu"
        className="switcher w-full"
      >
        {label}
        <svg
          viewBox="0 0 16 16"
          aria-hidden="true"
          className="size-3.5 shrink-0 text-ink-faint"
          fill="none"
          stroke="currentColor"
          strokeWidth="1.5"
          strokeLinecap="round"
          strokeLinejoin="round"
        >
          <path d="m5 6.5 3-3 3 3M5 9.5l3 3 3-3" />
        </svg>
      </button>

      {open && (
        <div role="menu" className="switcher__menu">
          {choices.map((choice) => (
            <Link
              key={choice.slug}
              href={`/${choice.slug}`}
              role="menuitem"
              onClick={() => setOpen(false)}
              className="switcher__option"
              aria-current={choice.slug === current.slug ? "true" : undefined}
            >
              <span className="switcher__glyph" aria-hidden="true">
                {choice.name.slice(0, 1).toUpperCase()}
              </span>
              <span className="min-w-0 flex-1 truncate">{choice.name}</span>
              {choice.slug === current.slug && (
                <span className="pip" aria-label="current" />
              )}
            </Link>
          ))}
        </div>
      )}
    </div>
  );
}
