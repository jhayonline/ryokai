import { describe, expect, test } from "bun:test";

// Mirrors the guard in sign-in-form.tsx. Kept here as an executable statement of the
// rule, since an open redirect on a sign-in page is how a convincing phishing copy
// gets its traffic.
function safeDestination(next: string | null): string {
  if (next === null) return "/dashboard";
  if (!next.startsWith("/") || next.startsWith("//")) return "/dashboard";
  return next;
}

describe("the post-sign-in destination", () => {
  test("follows a relative path", () => {
    expect(safeDestination("/yaa-co/team")).toBe("/yaa-co/team");
  });

  test("falls back when absent", () => {
    expect(safeDestination(null)).toBe("/dashboard");
  });

  test("refuses to leave the origin", () => {
    expect(safeDestination("https://evil.test/ryokai")).toBe("/dashboard");
    expect(safeDestination("//evil.test")).toBe("/dashboard");
    expect(safeDestination("http://localhost:3000/ok")).toBe("/dashboard");
    expect(safeDestination("javascript:alert(1)")).toBe("/dashboard");
    expect(safeDestination("yaa-co")).toBe("/dashboard");
  });
});
