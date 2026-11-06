import Link from "next/link";
import type { ReactNode } from "react";

/**
 * The frame every account page sits in.
 *
 * Two panes: the mark and the claim on the dark side, the work on the paper side.
 * Centred on black this was a form floating in a void — nothing to look at and
 * nowhere for the eye to start — and it is the same two rooms the public page
 * alternates between, which is the point: signing in is the first thing somebody
 * does after deciding to, and the worst possible moment for the brand to change
 * under them.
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
    <div className="rx-auth">
      <div className="rx-auth__pane rx-screen">
        <Link className="rx-auth__brand" href="/" aria-label="Ryokai home">
          Ryo<b>kai</b>
        </Link>

        <p className="rx-auth__claim">
          Your code finds its <em>region.</em>
        </p>

        <div className="rx-auth__foot">
          <span>Accra, Ghana</span>
          <Link href="/">Back to ryokai</Link>
        </div>
      </div>

      <div className="rx-auth__work">
        <main className="rx-auth__card">
          <h1 className="rx-auth__title">{title}</h1>

          {intro !== undefined && <p className="rx-auth__intro">{intro}</p>}

          {children ?? null}

          {footer !== undefined && <div className="rx-auth__aside">{footer}</div>}
        </main>
      </div>
    </div>
  );
}
