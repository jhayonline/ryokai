import Link from "next/link";

/**
 * The sign-off.
 *
 * A brand column that says what Ryokai is and offers the one thing worth signing up
 * for, a set of link columns beside it, and the wordmark across the bottom, cropped
 * by the edge of the page so it reads as the end of the document rather than one
 * more thing on it.
 *
 * Light, after a dark section, because the page should visibly stop. The wordmark is
 * set with textLength so its proportions hold whatever the viewport is doing and
 * whether or not the display face has finished loading.
 */

const COLUMNS = [
  {
    heading: "Platform",
    links: [
      { href: "#stacks", label: "Frameworks" },
      { href: "#work", label: "How a deploy goes" },
      { href: "#rates", label: "Rates" },
      { href: "#why", label: "Why Ryokai" },
    ],
  },
  {
    heading: "Account",
    links: [
      { href: "/sign-up", label: "Start deploying" },
      { href: "/sign-in", label: "Sign in" },
      { href: "#start", label: "Start a deploy" },
      { href: "mailto:hello@ryokai.gh", label: "Talk to us" },
    ],
  },
  {
    heading: "Company",
    links: [
      { href: "mailto:hello@ryokai.gh", label: "hello@ryokai.gh" },
      { href: "/privacy", label: "Privacy" },
      { href: "#rates", label: "What it costs" },
    ],
  },
];

const SOCIAL = [
  {
    label: "GitHub",
    href: "https://github.com",
    path: "M12 2a10 10 0 0 0-3.16 19.49c.5.09.68-.22.68-.48v-1.7c-2.78.6-3.37-1.34-3.37-1.34-.45-1.16-1.11-1.47-1.11-1.47-.91-.62.07-.6.07-.6 1 .07 1.53 1.03 1.53 1.03.9 1.52 2.34 1.08 2.91.83.09-.65.35-1.09.63-1.34-2.22-.25-4.56-1.11-4.56-4.94 0-1.09.39-1.98 1.03-2.68-.1-.25-.45-1.27.1-2.64 0 0 .84-.27 2.75 1.02a9.5 9.5 0 0 1 5 0c1.91-1.29 2.75-1.02 2.75-1.02.55 1.37.2 2.39.1 2.64.64.7 1.03 1.59 1.03 2.68 0 3.84-2.34 4.68-4.57 4.93.36.31.68.92.68 1.85v2.74c0 .27.18.58.69.48A10 10 0 0 0 12 2Z",
  },
  {
    label: "X",
    href: "https://x.com",
    path: "M17.53 3h3.04l-6.64 7.59L21.75 21h-5.9l-4.62-6.04L5.94 21H2.9l7.1-8.12L2.5 3h6.05l4.18 5.52L17.53 3Zm-1.07 16.17h1.68L7.6 4.74H5.8l10.66 14.43Z",
  },
  {
    label: "LinkedIn",
    href: "https://linkedin.com",
    path: "M4.98 3.5a2.5 2.5 0 1 1 0 5 2.5 2.5 0 0 1 0-5ZM3 9h4v12H3V9Zm7 0h3.8v1.71h.05c.53-.95 1.83-1.95 3.76-1.95C21.6 8.76 22 11 22 14v7h-4v-6.3c0-1.5-.03-3.44-2.1-3.44-2.1 0-2.42 1.64-2.42 3.33V21h-4V9Z",
  },
  {
    label: "Discord",
    href: "https://discord.com",
    path: "M19.3 5.34A16.2 16.2 0 0 0 15.3 4.1l-.2.4a15 15 0 0 1 3.5 1.1 12.9 12.9 0 0 0-10.5-.4c-.4.2-.8.3-1.1.5A15 15 0 0 1 8.9 4.5L8.7 4.1A16.2 16.2 0 0 0 4.7 5.34C2.2 9.06 1.5 12.7 1.85 16.27a16.3 16.3 0 0 0 5 2.53l.6-.9a1.5 1.5 0 0 1-.9-.7l.5.2c3.2 1.5 6.7 1.5 9.9 0l.5-.2c-.2.3-.5.5-.9.7l.6.9a16.3 16.3 0 0 0 5-2.53c.4-4.14-.7-7.75-2.85-10.93ZM8.9 14.4c-1 0-1.8-.9-1.8-2s.8-2 1.8-2 1.8.9 1.8 2-.8 2-1.8 2Zm6.2 0c-1 0-1.8-.9-1.8-2s.8-2 1.8-2 1.8.9 1.8 2-.8 2-1.8 2Z",
  },
];

export function Footer() {
  return (
    <footer className="rx-footer rx-light">
      <div className="rx-shell">
        <div className="rx-footer__top">
          <div className="rx-footer__brand">
            <span className="rx-footer__mark" aria-hidden="true">
              Ryo<b>kai</b>
            </span>

            <p className="rx-footer__pitch">
              Ryokai is the shortest way from a repository to an application running
              in Accra, billed in cedis.
            </p>

            {/*
              Not a newsletter: the one thing worth hearing about before you have an
              account is the price list changing, and that is a promise the product
              can keep.
            */}
            <form
              className="rx-footer__signup"
              action="/api/notify"
              method="post"
              aria-label="Price changes"
            >
              <input name="name" placeholder="Your name" autoComplete="name" />
              <input
                name="email"
                type="email"
                placeholder="Email address"
                autoComplete="email"
                required
              />
              <button type="submit">Tell me when prices change</button>
            </form>

            <p className="rx-footer__legal">
              We write when a rate changes and at no other time. One click to stop.
            </p>

            <ul className="rx-footer__social">
              {SOCIAL.map((item) => (
                <li key={item.label}>
                  <a href={item.href} aria-label={item.label}>
                    <svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true">
                      <path d={item.path} fill="currentColor" />
                    </svg>
                  </a>
                </li>
              ))}
            </ul>

            <p className="rx-footer__meta">
              <span>© 2026 Ryokai</span>
              <Link href="/privacy">Privacy</Link>
              <span>Made in Accra</span>
            </p>
          </div>

          <div className="rx-footer__cols">
            {COLUMNS.map((column) => (
              <nav key={column.heading} aria-label={column.heading}>
                <p>{column.heading}</p>
                <ul>
                  {column.links.map((link) => (
                    <li key={`${column.heading}-${link.label}`}>
                      {link.href.startsWith("/") ? (
                        <Link href={link.href}>{link.label}</Link>
                      ) : (
                        <a href={link.href}>{link.label}</a>
                      )}
                    </li>
                  ))}
                </ul>
              </nav>
            ))}
          </div>
        </div>
      </div>

      {/* Inside the shell, so the mark starts on the same line the brand column
          does and ends where the link columns do. The viewBox stops at the baseline
          so the letters stand on the edge of the page rather than above it. */}
      <div className="rx-shell">
        <div className="rx-footer__sign" aria-hidden="true">
          <svg viewBox="0 0 1000 188" preserveAspectRatio="xMidYMin meet">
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
        </div>
      </div>
    </footer>
  );
}
