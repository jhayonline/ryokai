/**
 * How long ago something happened, in the words someone would use.
 *
 * Exact timestamps belong on a deployment's own page, where you are reconstructing a
 * sequence. In a list you are answering "is this stale", and "2 days ago" answers it
 * without arithmetic.
 */
export function timeAgo(value: Date | string | null, now: Date = new Date()): string {
  if (value === null) return "never";

  const at = value instanceof Date ? value : new Date(value);
  const seconds = Math.round((now.getTime() - at.getTime()) / 1000);

  if (!Number.isFinite(seconds)) return "never";

  // Anything under a minute is "just now". A list that says "46 seconds ago" is
  // reporting a precision nobody asked for and making the reader do the rounding.
  if (seconds < 60) return "just now";

  const steps: ReadonlyArray<readonly [number, string]> = [
    [60, "hour"],
    [24, "day"],
    [7, "week"],
    [4.348, "month"],
    [12, "year"],
  ];

  let amount = seconds;
  let unit = "minute";

  amount /= 60;

  for (const [size, name] of steps) {
    if (amount < size) break;
    amount /= size;
    unit = name;
  }

  const rounded = Math.max(1, Math.round(amount));
  return `${rounded} ${unit}${rounded === 1 ? "" : "s"} ago`;
}
