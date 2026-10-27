/**
 * Access tokens and the opaque tokens stored as hashes.
 *
 * HS256, written against node:crypto rather than a JWT library, because the ordering
 * of two steps matters more than the convenience: the signature is verified before
 * the payload is parsed, and no algorithm other than HS256 is accepted. A library
 * that resolves the algorithm from the token's own header is a library that can be
 * told `alg: none`.
 */

import { createHash, createHmac, randomBytes, timingSafeEqual } from "node:crypto";
import { env } from "../env.ts";

const HEADER = { alg: "HS256", typ: "JWT" } as const;

/**
 * Access tokens are short-lived on purpose. Revocation works by refusing to issue a
 * replacement, so the window in which a stolen access token is still useful is this
 * number — not however long the session lives.
 */
export const ACCESS_TOKEN_TTL_SECONDS = 15 * 60;

export interface AccessTokenClaims {
  /** User id. */
  readonly sub: string;
  /** Session id, so revoking a session invalidates its refreshes. */
  readonly sid: string;
  readonly iat: number;
  readonly exp: number;
}

const b64u = {
  encode: (input: Buffer | string): string =>
    (typeof input === "string" ? Buffer.from(input, "utf8") : input).toString("base64url"),
  decode: (input: string): Buffer => Buffer.from(input, "base64url"),
};

function sign(signingInput: string): Buffer {
  return createHmac("sha256", env().TOKEN_SIGNING_KEY).update(signingInput).digest();
}

export function mintAccessToken(userId: string, sessionId: string, now = new Date()): string {
  const issuedAt = Math.floor(now.getTime() / 1000);
  const claims: AccessTokenClaims = {
    sub: userId,
    sid: sessionId,
    iat: issuedAt,
    exp: issuedAt + ACCESS_TOKEN_TTL_SECONDS,
  };

  const signingInput = `${b64u.encode(JSON.stringify(HEADER))}.${b64u.encode(JSON.stringify(claims))}`;
  return `${signingInput}.${b64u.encode(sign(signingInput))}`;
}

/** Returns the claims, or null for any token that is not currently valid. */
export function verifyAccessToken(token: string, now = new Date()): AccessTokenClaims | null {
  const parts = token.split(".");
  if (parts.length !== 3) return null;

  const [encodedHeader, encodedClaims, encodedSignature] = parts as [string, string, string];

  // Signature first. Nothing below this point touches attacker-controlled structure
  // until the bytes have been shown to be ours.
  const expected = sign(`${encodedHeader}.${encodedClaims}`);
  const presented = b64u.decode(encodedSignature);
  if (presented.byteLength !== expected.byteLength) return null;
  if (!timingSafeEqual(presented, expected)) return null;

  let header: unknown;
  let claims: unknown;
  try {
    header = JSON.parse(b64u.decode(encodedHeader).toString("utf8"));
    claims = JSON.parse(b64u.decode(encodedClaims).toString("utf8"));
  } catch {
    return null;
  }

  // A valid signature over a header asking for something else is still a refusal:
  // this service issues exactly one algorithm.
  if (!isRecord(header) || header["alg"] !== "HS256" || header["typ"] !== "JWT") return null;

  if (!isRecord(claims)) return null;
  const { sub, sid, iat, exp } = claims;
  if (typeof sub !== "string" || typeof sid !== "string") return null;
  if (typeof iat !== "number" || typeof exp !== "number") return null;

  const seconds = Math.floor(now.getTime() / 1000);
  if (exp <= seconds) return null;
  // Small tolerance for clock skew between the signer and the verifier.
  if (iat > seconds + 60) return null;

  return { sub, sid, iat, exp };
}

function isRecord(value: unknown): value is Record<string, unknown> {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}

// --- opaque tokens -----------------------------------------------------------

/** Refresh tokens live as long as this unless rotated, revoked or used. */
export const REFRESH_TOKEN_TTL_SECONDS = 30 * 24 * 60 * 60;
export const EMAIL_VERIFICATION_TTL_SECONDS = 24 * 60 * 60;
export const PASSWORD_RESET_TTL_SECONDS = 60 * 60;

export interface OpaqueToken {
  /** Sent to the client exactly once. Never stored. */
  readonly token: string;
  /** Stored instead of the token. */
  readonly hash: Buffer;
}

/**
 * 32 random bytes. Stored as a SHA-256 hash rather than bcrypt: there is no
 * low-entropy secret to slow an attacker down over, and this lookup is on the hot
 * path of every token refresh.
 */
export function newOpaqueToken(): OpaqueToken {
  const token = randomBytes(32).toString("base64url");
  return { token, hash: hashOpaqueToken(token) };
}

export function hashOpaqueToken(token: string): Buffer {
  return createHash("sha256").update(token, "utf8").digest();
}

export function expiresIn(seconds: number, now = new Date()): Date {
  return new Date(now.getTime() + seconds * 1000);
}
