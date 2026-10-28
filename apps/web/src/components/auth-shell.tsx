import Link from "next/link";
import type { ReactNode } from "react";

/**
 * The frame every account page sits in: the wordmark, one heading, one measure of
 * text. Narrow on purpose — these pages exist to be got through.
 */
export function AuthShell({
  title,
  intro,
  children,
  footer,
}: {
  title: string;
  intro?: string;
  children?: ReactNode;
  footer?: ReactNode;
}) {
  return (
    <div className="mx-auto flex min-h-screen max-w-md flex-col px-4 py-10 sm:py-16">
      <Link href="/" className="brand-mark" aria-label="Ryokai home">
        <span aria-hidden="true" className="brand-mark__glyph">
          ★
        </span>
        <span>Ryokai</span>
      </Link>

      <main className="plate mt-8 bg-paper">
        <div className="p-6 sm:p-8">
          <h1 className="text-[1.75rem]">{title}</h1>

          {intro !== undefined && (
            <p className="mt-3 text-base leading-relaxed text-ink-soft">{intro}</p>
          )}

          {children ?? null}
        </div>
      </main>

      {footer !== undefined && <div className="mt-6 text-base text-ink-soft">{footer}</div>}
    </div>
  );
}
