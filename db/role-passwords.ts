#!/usr/bin/env bun
/**
 * Sets the login password for every role the migrations create.
 *
 *   RYOKAI_ROLE_PASSWORD=ryokai bun run db:roles
 *
 * Separate from the migrations on purpose. The schema describes what a role may do;
 * what it authenticates with is a property of one deployment, and baking one into a
 * migration means every database built from this repository shares a password that is
 * in the repository. A managed Postgres also refuses to store a weak one, so the
 * schema could not be applied there at all.
 *
 * Run it after `db:migrate` on a fresh database. Development and CI pass `ryokai`
 * deliberately; anywhere reachable from outside passes something from a secret store,
 * and until it does, none of the roles can authenticate at all.
 *
 * Idempotent: ALTER ROLE ... PASSWORD sets rather than appends, so running it twice is
 * the same as running it once.
 */

import postgres from "postgres";

/** Every role created by db/migrations. Checked against the database before writing. */
const ROLES = [
  "ryokai_app",
  "ryokai_conductor",
  "ryokai_forge",
  "ryokai_releaser",
  "ryokai_relay",
  "ryokai_meter",
  "ryokai_treasury",
  "ryokai_postman",
  "ryokai_warden",
  "ryokai_steward",
] as const;

const connectionString = process.env["DATABASE_URL_OWNER"] ?? process.env["DATABASE_URL"];
if (connectionString === undefined || connectionString === "") {
  console.error("DATABASE_URL_OWNER is not set. Copy .env.example to .env.");
  process.exit(1);
}

const password = process.env["RYOKAI_ROLE_PASSWORD"];
if (password === undefined || password === "") {
  console.error(
    "RYOKAI_ROLE_PASSWORD is not set. For local development:\n" +
      "  RYOKAI_ROLE_PASSWORD=ryokai bun run db:roles",
  );
  process.exit(1);
}

const sql = postgres(connectionString, { onnotice: () => {}, max: 1 });

try {
  const present = await sql<{ rolname: string }[]>`
    SELECT rolname FROM pg_roles WHERE rolname IN ${sql([...ROLES])}
  `;
  const found = new Set(present.map((row) => row.rolname));

  // A role in the list but missing from the database means the migrations have not
  // been applied. Said plainly here, because the alternative is a worker failing to
  // authenticate much later with nothing to connect it back to this step.
  const missing = ROLES.filter((role) => !found.has(role));
  if (missing.length > 0) {
    console.error(`These roles do not exist yet: ${missing.join(", ")}`);
    console.error("Run `bun run db:migrate` first.");
    process.exit(1);
  }

  // ALTER ROLE takes no bind parameters — no DDL statement does — so the password is
  // written into the statement text. Doubling single quotes is the whole of the
  // escaping a quoted literal needs, and the role names are the fixed list above
  // rather than anything that arrived from outside.
  const literal = `'${password.replaceAll("'", "''")}'`;

  for (const role of ROLES) {
    await sql.unsafe(`ALTER ROLE ${role} PASSWORD ${literal}`);
  }

  console.log(`set the password on ${ROLES.length} roles`);
} finally {
  await sql.end();
}
