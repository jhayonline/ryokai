/**
 * The error type service modules throw, kept separate from the route guards.
 *
 * `guard.ts` reaches for `next/headers` and the session tables, so a service module
 * importing ApiError from there would drag request-scoped machinery into its import
 * graph — and into any test that loads it.
 */

import type { ErrorCode, FailureOptions } from "./responses.ts";

export class ApiError extends Error {
  constructor(
    readonly code: ErrorCode,
    readonly options: FailureOptions = {},
  ) {
    super(options.message ?? code);
    this.name = "ApiError";
  }
}
