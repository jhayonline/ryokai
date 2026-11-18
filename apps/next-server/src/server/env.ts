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

let cachedSecretKey: Buffer | null = null;

/**
 * The key environment variables are encrypted with.
 *
 * The same key the controller decrypts with, which is the only place a whole bundle is
 * ever turned back into plaintext. Separate from `env()` so a deployment without it
 * still serves every page that does not touch secrets, and fails loudly on the ones
 * that do.
 */
export function secretKey(): Buffer {
  if (cachedSecretKey !== null) return cachedSecretKey;

  const raw = required("RYOKAI_SECRET_KEY");
  const key = Buffer.from(raw, "base64");

  // Checked rather than padded or hashed to length. A short key weakens every secret
  // the platform holds, and quietly stretching one hides that for good.
  if (key.byteLength !== 32) {
    throw new Error(
      `RYOKAI_SECRET_KEY must decode to exactly 32 bytes, got ${key.byteLength}. ` +
        `Generate one with: head -c 32 /dev/urandom | base64 -w0`,
    );
  }

  cachedSecretKey = key;
  return key;
}

export interface GithubConfig {
  readonly appId: string;
  /** PEM. Signs the app JWT and nothing else. */
  readonly privateKey: string;
  readonly webhookSecret: string;
  /** The app's slug on GitHub, used to build the installation link. */
  readonly appSlug: string;
}

let cachedGithub: GithubConfig | null = null;

/**
 * GitHub App credentials, separate from `env()` for the same reason the signing key
 * is: a deployment without GitHub configured should still serve the dashboard, and a
 * missing webhook secret should break the GitHub routes rather than every page.
 */
export function githubConfig(): GithubConfig {
  if (cachedGithub !== null) return cachedGithub;

  // Base64 so a PEM survives being an environment variable: the newlines in one are
  // routinely mangled by shells, orchestrators and secret stores alike.
  const encoded = required("GITHUB_APP_PRIVATE_KEY");
  const privateKey = Buffer.from(encoded, "base64").toString("utf8");

  if (!privateKey.includes("PRIVATE KEY")) {
    throw new Error(
      "GITHUB_APP_PRIVATE_KEY must be a base64-encoded PEM. Encode it with: base64 -w0 key.pem",
    );
  }

  cachedGithub = {
    appId: required("GITHUB_APP_ID"),
    privateKey,
    webhookSecret: required("GITHUB_WEBHOOK_SECRET"),
    appSlug: required("GITHUB_APP_SLUG"),
  };

  return cachedGithub;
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
