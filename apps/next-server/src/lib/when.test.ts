import { describe, expect, test } from "bun:test";
import { timeAgo } from "./when.ts";

describe("timeAgo", () => {
  const now = new Date("2026-10-28T12:00:00Z");
  const ago = (seconds: number) => new Date(now.getTime() - seconds * 1000);

  test("says what a person would say", () => {
    expect(timeAgo(ago(10), now)).toBe("just now");
    expect(timeAgo(ago(90), now)).toBe("2 minutes ago");
    expect(timeAgo(ago(3600), now)).toBe("1 hour ago");
    expect(timeAgo(ago(86_400 * 2), now)).toBe("2 days ago");
    expect(timeAgo(ago(86_400 * 40), now)).toBe("1 month ago");
  });

  test("never reports seconds", () => {
    // "46 seconds ago" is a precision nobody asked for in a list, and it makes the
    // reader do the rounding the display should have done.
    expect(timeAgo(ago(46), now)).toBe("just now");
    expect(timeAgo(ago(59), now)).toBe("just now");
    expect(timeAgo(ago(61), now)).toBe("1 minute ago");
  });

  test("has an answer for something that never happened", () => {
    expect(timeAgo(null, now)).toBe("never");
  });
});
