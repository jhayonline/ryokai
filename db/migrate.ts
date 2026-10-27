#!/usr/bin/env bun
/**
 * Forward-only migration runner.
 *
 *   bun run db:migrate            apply everything pending
 *   bun run db:migrate --status   show what is applied and what is not
 *
 * Forward-only means an applied migration is never edited. The runner stores a
 * checksum of every file it applies and refuses to continue if one changes, because
 * a quietly edited migration produces two databases with the same version number and
 * different schemas — which is discovered in production, never in review.
 *
 * Migrations run as the owning role (DATABASE_URL_OWNER), which may create types,
 * tables and policies. The application's own role deliberately cannot.
 */

import { createHash } from "node:crypto";
import { readdir, readFile } from "node:fs/promises";
import { resolve } from "node:path";
import postgres from "postgres";

const MIGRATIONS_DIR = resolve(import.meta.dir, "migrations");
const FILENAME = /^(\d{4})_([a-z0-9_]+)\.sql$/;

const connectionString = process.env["DATABASE_URL_OWNER"] ?? process.env["DATABASE_URL"];
if (connectionString === undefined || connectionString === "") {
  console.error("DATABASE_URL_OWNER is not set. Copy .env.example to .env.");
  process.exit(1);
}

interface Migration {
  version: string;
  name: string;
  sql: string;
  checksum: string;
}

async function load(): Promise<Migration[]> {
  const entries = (await readdir(MIGRATIONS_DIR)).filter((f) => f.endsWith(".sql")).sort();
  const migrations: Migration[] = [];

  for (const entry of entries) {
    const match = FILENAME.exec(entry);
    if (match === null) {
      throw new Error(`Migration filename must be NNNN_lower_snake_case.sql, got: ${entry}`);
    }
    const [, version, name] = match as unknown as [string, string, string];
    const sql = await readFile(resolve(MIGRATIONS_DIR, entry), "utf8");
    migrations.push({
      version,
      name,
      sql,
      checksum: createHash("sha256").update(sql).digest("hex").slice(0, 16),
    });
  }

  return migrations;
}

const sql = postgres(connectionString, { onnotice: () => {} });

try {
  await sql`
    CREATE TABLE IF NOT EXISTS schema_migrations (
      version     text        PRIMARY KEY,
      name        text        NOT NULL,
      checksum    text        NOT NULL,
      applied_at  timestamptz NOT NULL DEFAULT now(),
      duration_ms integer     NOT NULL
    )
  `;

  const migrations = await load();
  const applied = await sql<{ version: string; name: string; checksum: string }[]>`
    SELECT version, name, checksum FROM schema_migrations
  `;
  const appliedByVersion = new Map(applied.map((row) => [row.version, row]));

  // Never trust a version number alone.
  for (const migration of migrations) {
    const record = appliedByVersion.get(migration.version);
    if (record !== undefined && record.checksum !== migration.checksum) {
      console.error(
        `Migration ${migration.version}_${migration.name} has changed since it was applied.\n` +
          `  applied checksum: ${record.checksum}\n` +
          `  current checksum: ${migration.checksum}\n` +
          `Migrations are forward-only: add a new one instead of editing this.`,
      );
      process.exit(1);
    }
  }

  if (process.argv.includes("--status")) {
    for (const migration of migrations) {
      const state = appliedByVersion.has(migration.version) ? "applied" : "pending";
      console.log(`  ${state.padEnd(8)} ${migration.version}_${migration.name}`);
    }
    const orphans = applied.filter(
      (row) => !migrations.some((m) => m.version === row.version),
    );
    for (const row of orphans) {
      console.log(`  MISSING  ${row.version}_${row.name} (applied, but the file is gone)`);
    }
    process.exit(0);
  }

  const pending = migrations.filter((m) => !appliedByVersion.has(m.version));
  if (pending.length === 0) {
    console.log("  nothing to apply");
    process.exit(0);
  }

  for (const migration of pending) {
    const label = `${migration.version}_${migration.name}`;
    const started = performance.now();

    // One transaction per migration: a failure leaves the database on the last
    // version that fully applied, never halfway through one.
    await sql.begin(async (tx) => {
      await tx.unsafe(migration.sql);
      await tx`
        INSERT INTO schema_migrations (version, name, checksum, duration_ms)
        VALUES (${migration.version}, ${migration.name}, ${migration.checksum},
                ${Math.round(performance.now() - started)})
      `;
    });

    console.log(`  applied  ${label}  (${Math.round(performance.now() - started)}ms)`);
  }
} finally {
  await sql.end();
}
