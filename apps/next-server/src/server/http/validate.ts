/**
 * Request body validation.
 *
 * Collects every problem before failing, so a sign-up form with three bad fields
 * reports three, not the first one and then the next on resubmission. Hand-written
 * rather than schema-library-driven because the whole surface is a handful of string
 * and enum fields, and the error shape is ours.
 */

import { ApiError } from "./errors.ts";

export class Fields {
  private readonly problems: Record<string, string> = {};

  constructor(private readonly body: Record<string, unknown>) {}

  string(
    key: string,
    rules: { min?: number; max?: number; pattern?: RegExp; patternMessage?: string } = {},
  ): string {
    const raw = this.body[key];

    if (typeof raw !== "string") {
      this.problems[key] = "This field is required.";
      return "";
    }

    const value = raw.trim();
    const { min = 1, max = 1000 } = rules;

    if (value.length < min) {
      this.problems[key] =
        min === 1 ? "This field is required." : `Must be at least ${min} characters.`;
      return value;
    }
    if (value.length > max) {
      this.problems[key] = `Must be at most ${max} characters.`;
      return value;
    }
    if (rules.pattern !== undefined && !rules.pattern.test(value)) {
      this.problems[key] = rules.patternMessage ?? "This value is not in the expected format.";
    }

    return value;
  }

  /** Untrimmed and unbounded here: a password's length is checked by its own policy. */
  secret(key: string): string {
    const raw = this.body[key];
    if (typeof raw !== "string" || raw === "") {
      this.problems[key] = "This field is required.";
      return "";
    }
    return raw;
  }

  email(key: string): string {
    const value = this.string(key, { max: 254 }).toLowerCase();

    // Deliberately permissive. The authority on whether an address exists is the
    // verification email, not a regular expression, and strict patterns reject valid
    // addresses more often than they catch typos.
    if (this.problems[key] === undefined && !/^[^@\s]+@[^@\s]+\.[^@\s]+$/.test(value)) {
      this.problems[key] = "Enter a valid email address.";
    }

    return value;
  }

  oneOf<T extends string>(key: string, allowed: readonly T[]): T {
    const raw = this.body[key];
    if (typeof raw !== "string" || !allowed.includes(raw as T)) {
      this.problems[key] = `Must be one of: ${allowed.join(", ")}.`;
      return allowed[0] as T;
    }
    return raw as T;
  }

  /** Records a problem found by a rule this class does not express. */
  reject(key: string, message: string): void {
    this.problems[key] = message;
  }

  /** Throws a single 422 carrying every problem found. */
  finish(): void {
    if (Object.keys(this.problems).length > 0) {
      throw new ApiError("validation_failed", { details: this.problems });
    }
  }
}
