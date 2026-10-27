/**
 * Environment configuration, validated once at startup.
 *
 * A missing signing key or database URL should stop the process immediately with a
 * message naming the variable, not surface as a confusing failure on the first
 * request that happens to need it.
 */

interface Env {
  readonly DATABASE_URL: string;
  readonly REDIS_URL: string;
  readonly TOKEN_SIGNING_KEY: Buffer;
  readonly APP_ORIGIN: string;
}

function required(name: string): string {
  const value = process.env[name];
  if (value === undefined || value.trim() === "") {
    throw new Error(`${name} is not set. Copy .env.example to .env and fill it in.`);
  }
  return value;
}

let cachedSigningKey: Buffer | null = null;

/**
 * The token signing key on its own.
 *
 * Separate from `env()` because token minting needs this and nothing else. Routing it
 * through the whole-config accessor would make a missing REDIS_URL break JWT
 * verification, and would make a unit test of the token code require a database URL
 * it never uses.
 */
export function signingKey(): Buffer {
  if (cachedSigningKey !== null) return cachedSigningKey;

  const raw = required("TOKEN_SIGNING_KEY");
  const key = Buffer.from(raw, "base64");

  // 32 bytes is the output size of SHA-256, so a shorter key weakens HMAC-SHA256
  // without any warning from the primitive itself.
  if (key.byteLength < 32) {
    throw new Error(
      `TOKEN_SIGNING_KEY must decode to at least 32 bytes, got ${key.byteLength}. ` +
        `Generate one with: head -c 32 /dev/urandom | base64 -w0`,
    );
  }

  cachedSigningKey = key;
  return key;
}

let cached: Env | null = null;

export function env(): Env {
  if (cached !== null) return cached;

  cached = {
    DATABASE_URL: required("DATABASE_URL"),
    REDIS_URL: required("REDIS_URL"),
    TOKEN_SIGNING_KEY: signingKey(),
    APP_ORIGIN: required("APP_ORIGIN").replace(/\/$/, ""),
  };

  return cached;
}
