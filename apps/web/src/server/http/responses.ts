/**
 * One response shape for every error the API returns.
 *
 * `code` is stable and machine-readable; `message` is for a human and may change.
 * A dashboard that switches on `message` breaks the next time someone improves the
 * wording, so the code is what clients are expected to use.
 */

export type ErrorCode =
  | "validation_failed"
  | "invalid_credentials"
  | "email_taken"
  | "unauthenticated"
  | "forbidden"
  | "not_found"
  | "conflict"
  | "rate_limited"
  | "email_unverified"
  | "invalid_token"
  | "internal_error";

const STATUS: Record<ErrorCode, number> = {
  validation_failed: 422,
  invalid_credentials: 401,
  email_taken: 409,
  unauthenticated: 401,
  forbidden: 403,
  not_found: 404,
  conflict: 409,
  rate_limited: 429,
  email_unverified: 403,
  invalid_token: 400,
  internal_error: 500,
};

export function ok<T>(body: T, init?: ResponseInit): Response {
  return Response.json(body as object, { status: 200, ...init });
}

export function created<T>(body: T, init?: ResponseInit): Response {
  return Response.json(body as object, { status: 201, ...init });
}

export function noContent(init?: ResponseInit): Response {
  return new Response(null, { status: 204, ...init });
}

export interface FailureOptions {
  readonly message?: string;
  /** Field-level problems, keyed by field name. */
  readonly details?: Record<string, string>;
  readonly headers?: HeadersInit;
}

const DEFAULT_MESSAGE: Record<ErrorCode, string> = {
  validation_failed: "Some of the values sent were not valid.",
  invalid_credentials: "That email and password do not match an account.",
  email_taken: "An account with that email already exists.",
  unauthenticated: "Sign in to continue.",
  forbidden: "Your role does not allow this.",
  not_found: "Not found.",
  conflict: "That change conflicts with the current state.",
  rate_limited: "Too many attempts. Try again shortly.",
  email_unverified: "Verify your email address to continue.",
  invalid_token: "That link is invalid or has expired.",
  internal_error: "Something went wrong on our side.",
};

export function failure(code: ErrorCode, options: FailureOptions = {}): Response {
  return Response.json(
    {
      error: {
        code,
        message: options.message ?? DEFAULT_MESSAGE[code],
        ...(options.details === undefined ? {} : { details: options.details }),
      },
    },
    { status: STATUS[code], ...(options.headers === undefined ? {} : { headers: options.headers }) },
  );
}

/** 429 with the Retry-After the limiter calculated. */
export function rateLimited(retryAfterSeconds: number): Response {
  return failure("rate_limited", {
    headers: { "Retry-After": String(Math.max(1, Math.ceil(retryAfterSeconds))) },
  });
}
