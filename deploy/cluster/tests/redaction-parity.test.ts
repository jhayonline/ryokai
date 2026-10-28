/**
 * Redaction exists twice, and these assert the two agree.
 *
 * A build log is redacted in Rust, by workers/shared/src/redact.rs. A running
 * application's log is redacted in the pipeline, by the VRL in
 * deploy/cluster/manifests/71-logs.yaml. Both have to mask the same shapes: a
 * credential that is masked on its way to the deployments table and printed verbatim
 * into object storage is still a leaked credential, and the second path is the one
 * nobody is watching.
 *
 * Vector is itself Rust and uses the same regex crate, so the pattern text is
 * portable verbatim. That makes the agreement checkable rather than a convention —
 * which is the whole reason the patterns are named constants in one file.
 */

import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

const ROOT = resolve(import.meta.dir, "../../..");
const RUST = resolve(ROOT, "workers/shared/src/redact.rs");
const MANIFEST = resolve(ROOT, "deploy/cluster/manifests/71-logs.yaml");

const rust = readFileSync(RUST, "utf8");
const manifest = readFileSync(MANIFEST, "utf8");

/** The `patterns` module's constants, by name. */
function canonicalPatterns(): Map<string, string> {
  const start = rust.indexOf("pub mod patterns {");
  expect(start).toBeGreaterThan(-1);
  const block = rust.slice(start, rust.indexOf("\n}", start));

  const found = new Map<string, string>();
  for (const match of block.matchAll(/pub const (\w+): &str =\s*r"((?:[^"\\]|\\.)*)"/g)) {
    found.set(match[1]!, match[2]!);
  }
  return found;
}

describe("redaction patterns", () => {
  const patterns = canonicalPatterns();

  test("the canonical module is where they are defined", () => {
    // A guard on the extraction itself. Without it, a regex that stopped matching the
    // file would make every assertion below pass over an empty set.
    expect([...patterns.keys()].sort()).toEqual([
      "AUTH_HEADER",
      "BASE64_BLOCK",
      "NAMED_SECRET",
      "PEM_HEADER",
      "PREFIXED_TOKENS",
      "URL_CREDENTIALS",
    ]);
  });

  test("every one of them appears verbatim in the log pipeline", () => {
    for (const [name, pattern] of patterns) {
      // Asserted on a boolean rather than with `toContain`, so a failure reads as the
      // name of the pattern that drifted instead of printing the entire manifest.
      expect(manifest.includes(pattern), `${name} has drifted from ${RUST}`).toBe(true);
    }
  });

  test("the patterns carry no bare quote, so either host can embed them", () => {
    // Both quote characters are written as hex escapes for exactly this reason. A
    // literal quote would have to be escaped differently in Rust and in VRL, and the
    // two copies would stop being comparable by text.
    for (const [name, pattern] of patterns) {
      expect(pattern, `${name} contains a bare quote`).not.toMatch(/["']/);
    }
  });

  test("the pipeline drops a line it could not process", () => {
    // A line that failed to redact is a line that was not redacted. Forwarding it
    // unexamined is the one outcome the pipeline exists to prevent, so this is not a
    // tuning knob.
    expect(manifest).toContain("drop_on_error: true");
    expect(manifest).toContain("drop_on_abort: true");
  });

  test("the archive is partitioned by environment before date", () => {
    // Retrieving one environment's logs has to be a prefix listing: that is the
    // boundary an access grant is drawn on. Date first would make it a scan.
    expect(manifest).toContain("key_prefix: \"environment={{ environmentId }}/date=%F/\"");
  });
});
