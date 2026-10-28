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

/**
 * One published rate.
 *
 * Rates live in the contract rather than in a database table for the reason section 7
 * gives: a tick carries the rate applied at the time of accrual, so history survives
 * a reprice. That makes the current rate a property of the deployed code, and putting
 * it here means the meter that accrues it and the dashboard that projects a cedi
 * figure from it cannot disagree — a mismatch there is a product that lies about
 * money.
 *
 * Amounts are **micropesewas**, a millionth of a pesewa. Not a flourish: a nano
 * process costs 0.069 pesewas per minute, so an integer-pesewa rate at minute
 * resolution would round every tick to zero and meter nothing. The wallet and the
 * ledger stay in integer pesewas; the rounding happens once, when accrued usage is
 * settled into a debit.
 */
export interface Price {
  /** A `BillableResource` value. */
  readonly resource: string;
  /**
   * The resource shape this rate applies to — a `ProcessSize` value for compute.
   * Absent when the resource has a single rate.
   */
  readonly shape?: string;
  /** What one unit is, as the meter counts it: a minute, a GB-minute, a GB. */
  readonly unit: string;
  /**
   * How the rate is quoted to a person.
   *
   * Not the same thing as `unit`, and conflating them produces nonsense: compute is
   * counted per minute and quoted per month, while a build minute is counted and
   * quoted per minute because nobody buys a month of building. Quoting storage in
   * GB-minutes gives a figure with four leading zeros.
   *
   * A value containing `month` means the quoted figure is the accrual rate times the
   * minutes in a 30-day month.
   */
  readonly quotedPer: string;
  readonly micropesewas: number;
  /**
   * False when the rate is published but nothing accrues it yet.
   *
   * Stated per rate rather than left to a reader to work out, so a dashboard can show
   * a price list without implying the line is being counted.
   */
  readonly metered: boolean;
  readonly doc?: string;
}

export interface Contract {
  readonly enums: readonly EnumDef[];
  readonly entities: readonly Entity[];
  readonly prices: readonly Price[];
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
