#!/usr/bin/env bun
/**
 * Regenerates every artifact derived from the domain contract.
 *
 *   bun run generate          write the files
 *   bun run generate --check  fail if what is on disk differs
 *
 * The --check mode is what CI runs: it makes "someone edited a generated file" and
 * "someone changed the contract without regenerating" the same, loud failure.
 */

import { mkdir, readFile, writeFile } from "node:fs/promises";
import { dirname, relative, resolve } from "node:path";
import { contract } from "../src/domain.ts";
import { emitRust, emitSchemaDoc, emitTypeScript } from "./emitters.ts";

const ROOT = resolve(import.meta.dir, "../../..");

/**
 * Generated Rust is piped through rustfmt before it is written.
 *
 * Without this, `cargo fmt` rewrites the file and `generate:check` then reports
 * drift — two correct tools disagreeing forever. Formatting at the point of
 * generation means the committed file satisfies both.
 */
async function rustfmt(source: string): Promise<string> {
  const proc = Bun.spawn(["rustfmt", "--emit", "stdout", "--edition", "2024", "--quiet"], {
    stdin: new TextEncoder().encode(source),
    stdout: "pipe",
    stderr: "pipe",
  });

  const [formatted, stderr, exitCode] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ]);

  if (exitCode !== 0) {
    throw new Error(`rustfmt failed (exit ${exitCode}):\n${stderr}`);
  }

  return formatted;
}

const OUTPUTS = [
  { path: "packages/contracts/src/generated/domain.ts", content: emitTypeScript(contract) },
  { path: "workers/shared/src/generated/domain.rs", content: await rustfmt(emitRust(contract)) },
  { path: "db/SCHEMA.md", content: emitSchemaDoc(contract) },
] as const;

const check = process.argv.includes("--check");
let drifted = 0;

for (const output of OUTPUTS) {
  const absolute = resolve(ROOT, output.path);

  if (check) {
    const existing = await readFile(absolute, "utf8").catch(() => null);
    if (existing === output.content) {
      console.log(`  ok       ${output.path}`);
    } else {
      console.error(`  DRIFTED  ${output.path}${existing === null ? " (missing)" : ""}`);
      drifted += 1;
    }
    continue;
  }

  await mkdir(dirname(absolute), { recursive: true });
  await writeFile(absolute, output.content, "utf8");
  console.log(`  wrote    ${relative(ROOT, absolute)}`);
}

if (check && drifted > 0) {
  console.error(
    `\n${drifted} generated file(s) out of sync with the contract.\n` +
      `Run \`bun run generate\` and commit the result.`,
  );
  process.exit(1);
}
