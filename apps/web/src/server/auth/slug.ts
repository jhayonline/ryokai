/**
 * Slugs for workspaces and projects.
 *
 * A slug appears in hostnames, so the rules are DNS's rather than ours: lowercase,
 * alphanumeric and hyphens, no leading or trailing hyphen, 40 characters at most.
 * The database enforces the same shape, so a slug that escapes this function is
 * rejected rather than deployed.
 */

const MAX_LENGTH = 40;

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
export function* slugCandidates(base: string, attempts = 6): Generator<string> {
  yield base;

  for (let i = 1; i < attempts; i += 1) {
    const suffix = Math.random().toString(36).slice(2, 6);
    yield `${base.slice(0, MAX_LENGTH - suffix.length - 1)}-${suffix}`;
  }
}
