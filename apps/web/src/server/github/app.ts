/**
 * GitHub App authentication.
 *
 * Three credentials, three lifetimes, and the distinction matters. The app's private
 * key never leaves this process. It signs a JWT good for ten minutes, which is only
 * ever used to ask GitHub for an installation token. That token is good for an hour,
 * is scoped to one installation, and is the only thing that touches a repository.
 *
 * A GitHub App rather than an OAuth token because the difference is the customer's:
 * access is per-repository and they control it, it survives the person who connected
 * it leaving the workspace, and nothing long-lived is stored anywhere.
 */

import { createSign } from "node:crypto";
import { githubConfig } from "../env.ts";

const GITHUB_API = "https://api.github.com";

/** GitHub rejects an app JWT older than ten minutes; nine leaves room for clock skew. */
const APP_JWT_TTL_SECONDS = 9 * 60;

/** Installation tokens last an hour. Renewed early so one is never used as it expires. */
const TOKEN_RENEW_BEFORE_MS = 5 * 60 * 1000;

const b64u = (input: Buffer | string): string =>
  (typeof input === "string" ? Buffer.from(input, "utf8") : input).toString("base64url");

/**
 * A short-lived JWT identifying the app itself.
 *
 * RS256 over node:crypto rather than a library, for the same reason the access tokens
 * are: the algorithm is fixed here and cannot be negotiated by anything we receive.
 */
export function appJwt(now = new Date()): string {
  const { appId, privateKey } = githubConfig();
  const issuedAt = Math.floor(now.getTime() / 1000);

  const header = b64u(JSON.stringify({ alg: "RS256", typ: "JWT" }));
  const claims = b64u(
    JSON.stringify({
      // Backdated by a minute: GitHub rejects a token whose iat is in its future, and
      // a second of clock skew between here and them is ordinary.
      iat: issuedAt - 60,
      exp: issuedAt + APP_JWT_TTL_SECONDS,
      iss: appId,
    }),
  );

  const signature = createSign("RSA-SHA256").update(`${header}.${claims}`).sign(privateKey);

  return `${header}.${claims}.${b64u(signature)}`;
}

interface CachedToken {
  readonly token: string;
  readonly expiresAt: number;
}

/**
 * Cached in memory, per process.
 *
 * Minting one costs a round trip to GitHub and they are rate-limited, so a dashboard
 * page that lists repositories should not mint a token per request. The cache is
 * per-process and lost on restart, which is correct: a token is not worth persisting,
 * and one that outlived the process would outlive its usefulness.
 */
const tokens = new Map<string, CachedToken>();

export async function installationToken(installationId: string): Promise<string> {
  const cached = tokens.get(installationId);
  if (cached !== undefined && cached.expiresAt - TOKEN_RENEW_BEFORE_MS > Date.now()) {
    return cached.token;
  }

  const response = await fetch(
    `${GITHUB_API}/app/installations/${encodeURIComponent(installationId)}/access_tokens`,
    {
      method: "POST",
      headers: {
        Authorization: `Bearer ${appJwt()}`,
        Accept: "application/vnd.github+json",
        "X-GitHub-Api-Version": "2022-11-28",
      },
    },
  );

  if (!response.ok) {
    // The body can contain the app id and other detail that belongs in our logs
    // rather than in an error a customer sees.
    const detail = await response.text().catch(() => "");
    console.error(`[github] token mint failed (${response.status}): ${detail.slice(0, 300)}`);

    if (response.status === 404) {
      throw new GithubError(
        "installation_missing",
        "That GitHub installation no longer exists. Reconnect it from your settings.",
      );
    }
    throw new GithubError("github_unavailable", "GitHub could not be reached. Try again shortly.");
  }

  const body = (await response.json()) as { token: string; expires_at: string };
  const expiresAt = new Date(body.expires_at).getTime();

  tokens.set(installationId, { token: body.token, expiresAt });

  return body.token;
}

/** Forgets a cached token, for when GitHub tells us an installation changed. */
export function forgetInstallation(installationId: string): void {
  tokens.delete(installationId);
}

export class GithubError extends Error {
  constructor(
    readonly code: "installation_missing" | "github_unavailable" | "not_found",
    message: string,
  ) {
    super(message);
    this.name = "GithubError";
  }
}

/**
 * A clone URL carrying a short-lived token.
 *
 * Returned by itself and never logged: the builder passes it to git as an argument,
 * and anything that prints it prints a credential. It expires within the hour either
 * way, which is the point of using one.
 */
export async function cloneUrl(installationId: string, fullName: string): Promise<string> {
  const token = await installationToken(installationId);
  return `https://x-access-token:${token}@github.com/${fullName}.git`;
}

export { GITHUB_API };
