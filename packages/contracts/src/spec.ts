/**
 * The vocabulary used to describe Ryokai's domain.
 *
 * This file defines the shape of a contract; `domain.ts` is the contract itself.
 * Nothing here has runtime dependencies, so the generators can be run with a bare
 * TypeScript runtime and no install step.
 */

/** A primitive carried across the API boundary. */
export type Scalar =
  | "uuid"
  | "text"
  | "boolean"
  | "int"
  | "bigint"
  | "timestamp"
  | "jsonb"
  | "bytes";

export type FieldType =
  | { readonly kind: "scalar"; readonly scalar: Scalar }
  | { readonly kind: "enum"; readonly enum: string }
  | { readonly kind: "array"; readonly of: FieldType };

export interface Field {
  /** snake_case, matching the database column. */
  readonly name: string;
  readonly type: FieldType;
  /** Nullable in the database and `null` on the wire. */
  readonly optional?: boolean;
  readonly doc?: string;
}

export interface Entity {
  /** PascalCase. */
  readonly name: string;
  /** snake_case, plural, matching the database table. */
  readonly table: string;
  readonly doc: string;
  readonly fields: readonly Field[];
}

export interface EnumValue {
  /** snake_case, stored verbatim in Postgres and sent verbatim on the wire. */
  readonly value: string;
  readonly doc?: string;
}

export interface EnumDef {
  /** PascalCase. */
  readonly name: string;
  /** snake_case, the Postgres type name. */
  readonly pgName: string;
  readonly doc: string;
  readonly values: readonly EnumValue[];
}

export interface Contract {
  readonly enums: readonly EnumDef[];
  readonly entities: readonly Entity[];
}

// --- field helpers -----------------------------------------------------------
//
// Terse by design: a contract is read far more often than it is written, and the
// signal is in the field names and the doc comments, not in the ceremony.

const scalar = (s: Scalar): FieldType => ({ kind: "scalar", scalar: s });

export const uuid = (name: string, doc?: string): Field => field(name, scalar("uuid"), doc);
export const text = (name: string, doc?: string): Field => field(name, scalar("text"), doc);
export const bool = (name: string, doc?: string): Field => field(name, scalar("boolean"), doc);
export const int = (name: string, doc?: string): Field => field(name, scalar("int"), doc);
export const bigint = (name: string, doc?: string): Field => field(name, scalar("bigint"), doc);
export const timestamp = (name: string, doc?: string): Field => field(name, scalar("timestamp"), doc);
export const jsonb = (name: string, doc?: string): Field => field(name, scalar("jsonb"), doc);
export const bytes = (name: string, doc?: string): Field => field(name, scalar("bytes"), doc);

export const enumRef = (name: string, enumName: string, doc?: string): Field =>
  field(name, { kind: "enum", enum: enumName }, doc);

export const arrayOf = (name: string, of: FieldType, doc?: string): Field =>
  field(name, { kind: "array", of }, doc);

/** Marks a field nullable. Wrap any of the helpers above. */
export const nullable = (f: Field): Field => ({ ...f, optional: true });

function field(name: string, type: FieldType, doc?: string): Field {
  return doc === undefined ? { name, type } : { name, type, doc };
}

/**
 * The three timestamps nearly every entity carries. Spelled out as a helper so a
 * table that deliberately lacks one (an append-only record is never updated) reads
 * as a decision rather than an omission.
 */
export const timestamps = (): readonly Field[] => [
  timestamp("created_at"),
  timestamp("updated_at"),
];

export const softDelete = (): Field =>
  nullable(timestamp("deleted_at", "Set when soft-deleted; excluded from every default query."));
