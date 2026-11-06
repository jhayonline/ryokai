import Link from "next/link";
import type { ReactNode } from "react";

/**
 * The frame every account page sits in.
 *
 * The same dark room as the landing page, down to the halftone and the violet,
 * because signing in is the first thing somebody does after deciding to and it is
 * the worst possible moment for the brand to change under them.
 *
 * One card, narrow on purpose: these pages exist to be got through.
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
  /** The way out of this page, when there is one: sign up, or sign in instead. */
  footer?: ReactNode;
}) {
  return (
    <div className="rx-auth rx-screen">
      <Link className="rx-auth__brand" href="/" aria-label="Ryokai home">
        Ryo<b>kai</b>
      </Link>

      <main className="rx-auth__card">
        <h1 className="rx-auth__title">{title}</h1>

        {intro !== undefined && <p className="rx-auth__intro">{intro}</p>}

        {children ?? null}

        {footer !== undefined && <div className="rx-auth__aside">{footer}</div>}
      </main>

      <div className="rx-auth__foot">
        <span>Accra, Ghana</span>
        <Link href="/">Back to ryokai</Link>
      </div>
    </div>
  );
}
