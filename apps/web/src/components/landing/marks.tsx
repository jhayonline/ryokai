/**
 * The two drawn marks the page reuses.
 *
 * Everything else here is type, rule or photograph of a sphere. These are the only
 * shapes, so they are kept together and kept small.
 */

/**
 * The stroke under a heading's load-bearing word.
 *
 * Deliberately not an underline: it overshoots at both ends, rides below the
 * baseline, and stretches to whatever it is sitting under, so it reads as something
 * somebody drew on the page rather than something the browser decorated.
 */
export function Stroke() {
  return (
    <svg viewBox="0 0 424 34" preserveAspectRatio="none" aria-hidden="true">
      <path
        d="M4 26C96 8 302 2 420 13"
        fill="none"
        stroke="currentColor"
        strokeWidth="6"
        strokeLinecap="round"
      />
    </svg>
  );
}

/** The arrow on an action. It points at what happens next. */
export function Arrow() {
  return (
    <svg width="16" height="12" viewBox="0 0 16 12" aria-hidden="true">
      <path
        d="M0 6h13.4M9.4 1.4 14 6l-4.6 4.6"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.5"
      />
    </svg>
  );
}
