/**
 * The last thing on the page, and the only place the accent gets the whole room.
 *
 * The wordmark is set with textLength, so its proportions hold whatever the viewport
 * is doing and whether or not the display face has finished loading. A headline that
 * reflows at the bottom of a page is nobody's problem; a six-foot wordmark that
 * reflows is everybody's. Its size comes from the stylesheet's height rather than
 * the width available, which is what keeps the footer from becoming another screen.
 */

import Link from "next/link";

const EXPLORE = [
  { href: "#stacks", label: "Frameworks" },
  { href: "#work", label: "How a deploy goes" },
  { href: "#why", label: "Why Ryokai" },
  { href: "#start", label: "Start a deploy" },
];

export function Footer() {
  return (
    <footer className="rx-footer">
      <div className="rx-shell">
        <div className="rx-footer__top">
          <div>
            <h2 className="rx-footer__title">Application hosting, operated in Ghana</h2>
            <a className="rx-footer__mail" href="mailto:hello@ryokai.gh">
              hello@ryokai.gh
            </a>
          </div>

          <nav className="rx-footer__col" aria-label="Explore">
            <p>Explore</p>
            {EXPLORE.map((link) => (
              <a key={link.href} href={link.href}>
                {link.label}
              </a>
            ))}
          </nav>

          <nav className="rx-footer__col" aria-label="Account">
            <p>Account</p>
            <Link href="/sign-in">Sign in</Link>
            <Link href="/sign-up">Start deploying</Link>
            <a href="#rates">Rates</a>
          </nav>
        </div>

        <svg
          className="rx-footer__wordmark"
          viewBox="0 0 1000 192"
          preserveAspectRatio="xMinYMid meet"
          role="img"
          aria-label="Ryokai"
        >
          <text
            x="0"
            y="188"
            textLength="1000"
            lengthAdjust="spacingAndGlyphs"
            fontSize="256"
            fontWeight="800"
            fill="currentColor"
            style={{ fontFamily: "var(--font-display)" }}
          >
            RYOKAI
          </text>
        </svg>

        <div className="rx-footer__bar">
          <span>© 2026 Ryokai</span>
          <a href="/privacy">Privacy</a>
          <span>Made in Accra</span>
        </div>
      </div>
    </footer>
  );
}
