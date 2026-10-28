import type { ReactNode } from "react";

/**
 * One page of the console: a bar that names where you are, and the work below it.
 *
 * The bar is the same shape on every page so the eye stops looking for it, and it is
 * sticky because the actions in it apply to whatever is underneath — scrolling a list
 * should not take away the button that adds to it.
 */
export function ConsolePage({
  title,
  meta,
  actions,
  back,
  width,
  children,
}: {
  title: string;
  /** A quiet figure beside the title: a count, a state, a branch. */
  meta?: ReactNode;
  /** The one thing this page is for, aligned right. */
  actions?: ReactNode;
  /** Where this page sits under, when it sits under something. */
  back?: { href: string; label: string };
  /** Prose pages read better narrow; lists want the room. */
  width?: "wide" | "prose";
  children: ReactNode;
}) {
  return (
    <>
      <div className="console__bar">
        <div className="min-w-0">
          {back !== undefined && (
            <a
              href={back.href}
              className="mb-0.5 block truncate text-[0.8125rem] text-ink-faint hover:text-ink"
            >
              ← {back.label}
            </a>
          )}
          <div className="flex flex-wrap items-baseline gap-x-3">
            <h1 className="truncate text-[1.0625rem] font-semibold">{title}</h1>
            {meta !== undefined && (
              <span className="text-[0.875rem] text-ink-faint">{meta}</span>
            )}
          </div>
        </div>

        {actions !== undefined && <div className="ml-auto">{actions}</div>}
      </div>

      <div className="console__body">
        {/* Capped either way: forms and prose read badly past a certain measure, and a
            list stretched across an ultrawide display is just as hard to scan. */}
        <div className={width === "prose" ? "max-w-2xl" : "max-w-6xl"}>{children}</div>
      </div>
    </>
  );
}
