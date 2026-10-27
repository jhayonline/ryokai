/**
 * Slugs for workspaces and projects.
 *
 * A slug appears in hostnames, so the rules are DNS's rather than ours: lowercase,
 * alphanumeric and hyphens, no leading or trailing hyphen, 40 characters at most.
 * The database enforces the same shape, so a slug that escapes this function is
 * rejected rather than deployed.
 */

const MAX_LENGTH = 40;

/**
 * Slugs that would shadow a route.
 *
 * A workspace lives at `/<slug>`, so a workspace called "Dashboard" would sit on top
 * of `/dashboard`. Next.js resolves its static routes first, which means the customer
 * does not get a broken page — they get somebody else's page, and no way to reach
 * their own. Reserved here rather than in a route guard so the name is never issued.
 */
const RESERVED = new Set([
  "about",
  "accept-invitation",
  "account",
  "admin",
  "api",
  "assets",
  "billing",
  "blog",
  "contact",
  "dashboard",
  "docs",
  "forgot-password",
  "health",
  "help",
  "legal",
  "login",
  "logout",
  "new",
  "pricing",
  "privacy",
  "public",
  "reset-password",
  "settings",
  "sign-in",
  "sign-out",
  "sign-up",
  "static",
  "status",
  "support",
  "team",
  "terms",
  "verify-email",
  "workspace",
  "workspaces",
  "www",
  "_next",
]);

export function isReservedSlug(slug: string): boolean {
  return RESERVED.has(slug);
}

export function slugify(input: string): string {
  const slug = input
    .normalize("NFKD")
    .replace(/[̀-ͯ]/g, "") // strip accents rather than drop the letter
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "")
    .slice(0, MAX_LENGTH)
    .replace(/-+$/g, "");

  // Anything that slugified to nothing — an all-emoji or all-script name — still
  // needs a usable hostname.
  return slug === "" ? "workspace" : slug;
}

/**
 * A candidate stream for a base slug: the slug itself, then suffixed variants.
 *
 * Suffixes are random rather than sequential. `acme-2` tells the next person that
 * `acme` exists and is taken by someone else, which is a small information leak and a
 * steady stream of support questions about who has their name.
 */
export function* slugCandidates(input: string, attempts = 6): Generator<string> {
  // Slugified here rather than trusted from the caller: this function's contract is
  // that every value it yields satisfies the database's CHECK constraint, and a
  // caller that forgot to slugify first would otherwise get an invalid candidate
  // back and a constraint violation at insert time. slugify is idempotent, so
  // calling it on an already-slugified value costs nothing.
  const base = slugify(input);

  // A reserved base is never offered bare, only suffixed, so someone may still call
  // their workspace "Docs" and get `docs-7f3a`.
  if (!isReservedSlug(base)) yield base;

  for (let i = 1; i < attempts; i += 1) {
    yield `${trimTo(base, MAX_LENGTH - SUFFIX_LENGTH - 1)}-${suffix()}`;
  }
}

const SUFFIX_LENGTH = 4;

/** Always exactly SUFFIX_LENGTH characters: a short one would leave a trailing hyphen. */
function suffix(): string {
  let value = "";
  while (value.length < SUFFIX_LENGTH) {
    value += Math.random().toString(36).slice(2);
  }
  return value.slice(0, SUFFIX_LENGTH);
}

/** Truncates without leaving a hyphen at the cut. */
function trimTo(value: string, length: number): string {
  return value.slice(0, length).replace(/-+$/g, "");
}
