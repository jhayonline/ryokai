/**
 * Session cookies.
 *
 * Both tokens are httpOnly. Keeping the access token in JavaScript-reachable storage
 * is the single most common way a dashboard XSS becomes an account takeover, and
 * server components can read a cookie but not a variable in the browser — so cookies
 * are both the safer and the simpler choice here.
 */

import { cookies } from "next/headers";
import { ACCESS_TOKEN_TTL_SECONDS, REFRESH_TOKEN_TTL_SECONDS } from "../auth/tokens.ts";

export const ACCESS_COOKIE = "ryokai_access";
export const REFRESH_COOKIE = "ryokai_refresh";

const REFRESH_PATH = "/api/auth";

const secure = process.env.NODE_ENV === "production";

export async function setSessionCookies(tokens: {
  accessToken: string;
  refreshToken: string;
}): Promise<void> {
  const jar = await cookies();

  jar.set(ACCESS_COOKIE, tokens.accessToken, {
    httpOnly: true,
    secure,
    // Lax, not Strict: Strict would drop the cookie when a developer follows a link
    // to the dashboard from an email or a chat, which is most first visits.
    sameSite: "lax",
    path: "/",
    maxAge: ACCESS_TOKEN_TTL_SECONDS,
  });

  jar.set(REFRESH_COOKIE, tokens.refreshToken, {
    httpOnly: true,
    secure,
    // Strict, and scoped to the auth path: the refresh token is only ever sent to
    // the endpoint that rotates it, so it is not attached to ordinary requests and
    // not available to a cross-site navigation.
    sameSite: "strict",
    path: REFRESH_PATH,
    maxAge: REFRESH_TOKEN_TTL_SECONDS,
  });
}

export async function clearSessionCookies(): Promise<void> {
  const jar = await cookies();
  jar.set(ACCESS_COOKIE, "", { httpOnly: true, secure, path: "/", maxAge: 0 });
  jar.set(REFRESH_COOKIE, "", { httpOnly: true, secure, path: REFRESH_PATH, maxAge: 0 });
}

export async function readAccessToken(): Promise<string | null> {
  return (await cookies()).get(ACCESS_COOKIE)?.value ?? null;
}

export async function readRefreshToken(): Promise<string | null> {
  return (await cookies()).get(REFRESH_COOKIE)?.value ?? null;
}
