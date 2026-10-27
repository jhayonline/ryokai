import { describe, expect, test } from "bun:test";
import { isReservedSlug, slugCandidates, slugify } from "./slug.ts";

describe("slugify", () => {
  test("lowercases and hyphenates", () => {
    expect(slugify("Ama's Studio")).toBe("ama-s-studio");
    expect(slugify("  Kofi   &   Co.  ")).toBe("kofi-co");
  });

  test("strips accents rather than dropping the letter", () => {
    expect(slugify("Café Déjà")).toBe("cafe-deja");
  });

  test("never starts or ends with a hyphen", () => {
    expect(slugify("--edge--")).toBe("edge");
    expect(slugify("!!!")).toBe("workspace");
  });

  test("falls back for a name with nothing slugifiable in it", () => {
    expect(slugify("🎧🎧🎧")).toBe("workspace");
    expect(slugify("日本語")).toBe("workspace");
  });

  test("stays inside the length the database accepts", () => {
    const slug = slugify("a".repeat(120));
    expect(slug.length).toBeLessThanOrEqual(40);
    expect(slug).toMatch(/^[a-z0-9]([a-z0-9-]*[a-z0-9])?$/);
  });
});

describe("candidates", () => {
  test("offer the plain slug first", () => {
    const [first] = [...slugCandidates("ama-studio")];
    expect(first).toBe("ama-studio");
  });

  test("suffix the rest, without revealing who holds the name", () => {
    const candidates = [...slugCandidates("ama-studio")];
    expect(candidates).toHaveLength(6);
    // Not ama-studio-2: a sequential suffix tells the next person the plain name is
    // taken, and by implication that someone else has it.
    expect(candidates[1]).toMatch(/^ama-studio-[a-z0-9]{4}$/);
    expect(candidates[1]).not.toBe("ama-studio-2");
  });

  test("every candidate satisfies the database constraint", () => {
    for (const candidate of slugCandidates("x".repeat(60))) {
      expect(candidate.length).toBeLessThanOrEqual(40);
      expect(candidate).toMatch(/^[a-z0-9]([a-z0-9-]*[a-z0-9])?$/);
    }
  });

  // A workspace lives at /<slug>, so a bare reserved slug would be unreachable.
  test("never offer a reserved name bare", () => {
    const candidates = [...slugCandidates("dashboard")];
    expect(candidates).not.toContain("dashboard");
    expect(candidates).toHaveLength(5);
    expect(candidates[0]).toMatch(/^dashboard-[a-z0-9]{4}$/);
  });

  test("know which names are reserved", () => {
    expect(isReservedSlug("api")).toBe(true);
    expect(isReservedSlug("settings")).toBe(true);
    expect(isReservedSlug("ama-studio")).toBe(false);
  });
});
