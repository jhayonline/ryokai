/**
 * Emitters turning the domain contract into TypeScript types, Rust types and a
 * schema reference. Each returns file content as a string; writing and comparing
 * is the orchestrator's job in generate.ts.
 *
 * Wire format: JSON keys are camelCase in both directions. The database uses
 * snake_case, Rust structs use snake_case fields with a serde rename, and
 * TypeScript interfaces use camelCase directly. One wire format, three spellings,
 * all derived here so they cannot drift.
 */

import type { Contract, Entity, EnumDef, FieldType, Scalar } from "../src/spec.ts";

const BANNER = (source: string) =>
  `// Generated from packages/contracts/src/domain.ts. Do not edit by hand.\n` +
  `// Run \`bun run generate\` at the repository root after changing the contract.\n` +
  `// Source: ${source}\n`;

// --- case conversion ---------------------------------------------------------

const camel = (s: string): string => s.replace(/_([a-z0-9])/g, (_, c: string) => c.toUpperCase());

const pascal = (s: string): string => {
  const c = camel(s);
  return c.charAt(0).toUpperCase() + c.slice(1);
};

// --- scalar mapping ----------------------------------------------------------
//
// `bigint` is a string on the wire: a pesewa amount is safe in a JS number today,
// but money must not acquire a precision bug at scale, and a byte counter will
// exceed 2^53. `bytes` is base64 on the wire, so both languages spell it a string
// and whoever needs the raw bytes decodes deliberately.

const TS_SCALAR: Record<Scalar, string> = {
  uuid: "string",
  text: "string",
  boolean: "boolean",
  int: "number",
  bigint: "string",
  timestamp: "string",
  jsonb: "unknown",
  bytes: "string",
};

const RUST_SCALAR: Record<Scalar, string> = {
  uuid: "Uuid",
  text: "String",
  boolean: "bool",
  int: "i32",
  bigint: "i64",
  timestamp: "DateTime<Utc>",
  jsonb: "serde_json::Value",
  bytes: "String",
};

const PG_SCALAR: Record<Scalar, string> = {
  uuid: "uuid",
  text: "text",
  boolean: "boolean",
  int: "integer",
  bigint: "bigint",
  timestamp: "timestamptz",
  jsonb: "jsonb",
  bytes: "bytea",
};

function tsType(t: FieldType): string {
  switch (t.kind) {
    case "scalar":
      return TS_SCALAR[t.scalar];
    case "enum":
      return t.enum;
    case "array":
      return `${tsType(t.of)}[]`;
  }
}

function rustType(t: FieldType): string {
  switch (t.kind) {
    case "scalar":
      return RUST_SCALAR[t.scalar];
    case "enum":
      return t.enum;
    case "array":
      return `Vec<${rustType(t.of)}>`;
  }
}

function pgType(t: FieldType, enums: readonly EnumDef[]): string {
  switch (t.kind) {
    case "scalar":
      return PG_SCALAR[t.scalar];
    case "enum":
      return enums.find((e) => e.name === t.enum)?.pgName ?? t.enum;
    case "array":
      return `${pgType(t.of, enums)}[]`;
  }
}

/** `bigint` needs a serde helper in Rust so an i64 serialises as a JSON string. */
function rustSerdeAttr(t: FieldType, optional: boolean): string | null {
  if (t.kind !== "scalar" || t.scalar !== "bigint") return null;
  return optional
    ? `    #[serde(with = "crate::wire::bigint_option")]`
    : `    #[serde(with = "crate::wire::bigint")]`;
}

function docLines(doc: string | undefined, indent: string, prefix: string): string[] {
  if (doc === undefined) return [];
  return doc.split("\n").map((line) => `${indent}${prefix} ${line}`);
}

// --- TypeScript --------------------------------------------------------------

export function emitTypeScript(contract: Contract): string {
  const out: string[] = [BANNER("src/domain.ts")];

  for (const e of contract.enums) {
    out.push("");
    out.push(...docLines(e.doc, "", "//"));
    const values = e.values.map((v) => `"${v.value}"`).join(", ");
    out.push(`export const ${screaming(e.name)} = [${values}] as const;`);
    out.push(`export type ${e.name} = (typeof ${screaming(e.name)})[number];`);
    const documented = e.values.filter((v) => v.doc !== undefined);
    if (documented.length > 0) {
      out.push(`/**`);
      for (const v of documented) out.push(` * - \`${v.value}\` — ${v.doc}`);
      out.push(` */`);
      out.push(`export const ${screaming(e.name)}_DOC = ${screaming(e.name)};`);
    }
  }

  for (const entity of contract.entities) {
    out.push("");
    out.push("/**");
    out.push(...docLines(entity.doc, " ", "*"));
    out.push(` * @table ${entity.table}`);
    out.push(" */");
    out.push(`export interface ${entity.name} {`);
    for (const f of entity.fields) {
      if (f.doc !== undefined) out.push(`  /** ${f.doc} */`);
      const t = tsType(f.type);
      out.push(`  ${camel(f.name)}: ${f.optional === true ? `${t} | null` : t};`);
    }
    out.push("}");
  }

  out.push("");
  out.push("/** Table name for each entity, so a query never hard-codes one. */");
  out.push("export const TABLES = {");
  for (const entity of contract.entities) out.push(`  ${entity.name}: "${entity.table}",`);
  out.push("} as const;");
  out.push("");

  return out.join("\n");
}

const screaming = (pascalName: string): string =>
  pascalName.replace(/([a-z0-9])([A-Z])/g, "$1_$2").toUpperCase();

// --- Rust --------------------------------------------------------------------

export function emitRust(contract: Contract): string {
  const out: string[] = [];
  out.push(BANNER("packages/contracts/src/domain.ts").replace(/^\/\//gm, "//"));
  out.push("");
  out.push("#![allow(clippy::module_name_repetitions)]");
  out.push("");
  out.push("use chrono::{DateTime, Utc};");
  out.push("use serde::{Deserialize, Serialize};");
  out.push("use uuid::Uuid;");

  for (const e of contract.enums) {
    out.push("");
    out.push(...docLines(e.doc, "", "///"));
    for (const v of e.values) {
      if (v.doc !== undefined) out.push(`/// - \`${v.value}\`: ${v.doc}`);
    }
    out.push(`#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]`);
    out.push(`#[serde(rename_all = "snake_case")]`);
    out.push(`pub enum ${e.name} {`);
    for (const v of e.values) out.push(`    ${pascal(v.value)},`);
    out.push("}");
    out.push("");
    out.push(`impl ${e.name} {`);
    out.push(`    /// The value as Postgres and the wire spell it.`);
    out.push(`    #[must_use]`);
    out.push(`    pub const fn as_str(self) -> &'static str {`);
    out.push(`        match self {`);
    for (const v of e.values) out.push(`            Self::${pascal(v.value)} => "${v.value}",`);
    out.push(`        }`);
    out.push(`    }`);
    out.push("}");
    out.push("");
    out.push(`impl std::fmt::Display for ${e.name} {`);
    out.push(`    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {`);
    out.push(`        f.write_str(self.as_str())`);
    out.push(`    }`);
    out.push("}");
  }

  for (const entity of contract.entities) {
    out.push("");
    out.push(...docLines(entity.doc, "", "///"));
    out.push(`///`);
    out.push(`/// Table: \`${entity.table}\``);
    out.push(`#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]`);
    out.push(`#[serde(rename_all = "camelCase")]`);
    out.push(`pub struct ${entity.name} {`);
    for (const f of entity.fields) {
      if (f.doc !== undefined) out.push(`    /// ${f.doc}`);
      const attr = rustSerdeAttr(f.type, f.optional === true);
      if (attr !== null) out.push(attr);
      const t = rustType(f.type);
      out.push(`    pub ${f.name}: ${f.optional === true ? `Option<${t}>` : t},`);
    }
    out.push("}");
    out.push("");
    out.push(`impl ${entity.name} {`);
    out.push(`    /// The Postgres table backing this entity.`);
    out.push(`    pub const TABLE: &'static str = "${entity.table}";`);
    out.push("}");
  }

  out.push("");
  return out.join("\n");
}

// --- schema reference --------------------------------------------------------

export function emitSchemaDoc(contract: Contract): string {
  const out: string[] = [];
  out.push("<!-- Generated from packages/contracts/src/domain.ts. Do not edit by hand. -->");
  out.push("");
  out.push("# Schema reference");
  out.push("");
  out.push(
    "The column shape every migration in `db/migrations` is expected to produce. Generated from the domain contract, so a migration that disagrees with this file is a migration that disagrees with the API.",
  );

  out.push("");
  out.push("## Enum types");
  for (const e of contract.enums) {
    out.push("");
    out.push(`### \`${e.pgName}\``);
    out.push("");
    out.push(e.doc);
    out.push("");
    out.push("| Value | Meaning |");
    out.push("| --- | --- |");
    for (const v of e.values) out.push(`| \`${v.value}\` | ${v.doc ?? "—"} |`);
  }

  out.push("");
  out.push("## Tables");
  for (const entity of contract.entities) {
    out.push("");
    out.push(`### \`${entity.table}\``);
    out.push("");
    out.push(entity.doc);
    out.push("");
    out.push("| Column | Type | Null | Notes |");
    out.push("| --- | --- | --- | --- |");
    for (const f of entity.fields) {
      const t = pgType(f.type, contract.enums);
      out.push(
        `| \`${f.name}\` | \`${t}\` | ${f.optional === true ? "yes" : "no"} | ${f.doc ?? "—"} |`,
      );
    }
  }

  out.push("");
  return out.join("\n");
}

export const entityNames = (contract: Contract): string[] =>
  contract.entities.map((e: Entity) => e.name);
