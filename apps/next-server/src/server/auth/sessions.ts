/**
 * Sessions and refresh token rotation.
 *
 * Every refresh issues a replacement and consumes the token presented. A consumed
 * token presented a second time means two parties hold it, which means it leaked — so
 * the whole session is revoked rather than the single request merely refused. The
 * replacement chain is kept so the theft is visible afterwards instead of being
 * inferred from a support ticket.
 *
 * These tables are credentials, not tenant data, and carry no row-level security
 * policy: a refresh arrives before any workspace has been chosen.
 */

import { unscoped } from "../db.ts";
import {
  expiresIn,
  hashOpaqueToken,
  mintAccessToken,
  newOpaqueToken,
  REFRESH_TOKEN_TTL_SECONDS,
} from "./tokens.ts";

export type RevocationReason =
  | "signed_out"
  | "password_changed"
  | "membership_removed"
  | "refresh_token_reuse"
  | "administrative";

export interface IssuedTokens {
  readonly sessionId: string;
  readonly accessToken: string;
  readonly refreshToken: string;
  readonly refreshTokenExpiresAt: Date;
}

export interface SessionContext {
  readonly ipAddress?: string | null;
  readonly userAgent?: string | null;
}

export async function createSession(
  userId: string,
  context: SessionContext = {},
): Promise<IssuedTokens> {
  const refresh = newOpaqueToken();
  const expiresAt = expiresIn(REFRESH_TOKEN_TTL_SECONDS);

  return unscoped().begin(async (tx) => {
    const [session] = await tx<{ id: string }[]>`
      INSERT INTO sessions (user_id, user_agent, ip_address)
      VALUES (${userId}, ${context.userAgent ?? null}, ${context.ipAddress ?? null})
      RETURNING id
    `;
    if (session === undefined) throw new Error("session insert returned no row");

    await tx`
      INSERT INTO refresh_tokens (session_id, token_hash, expires_at)
      VALUES (${session.id}, ${refresh.hash}, ${expiresAt})
    `;

    return {
      sessionId: session.id,
      accessToken: mintAccessToken(userId, session.id),
      refreshToken: refresh.token,
      refreshTokenExpiresAt: expiresAt,
    };
  }) as Promise<IssuedTokens>;
}

export type RotationResult =
  | { readonly outcome: "rotated"; readonly tokens: IssuedTokens }
  /** The token is unknown, expired, or its session is already revoked. */
  | { readonly outcome: "rejected" }
  /** The token had already been used. The session has now been revoked. */
  | { readonly outcome: "reuse_detected"; readonly sessionId: string; readonly userId: string };

export async function rotateRefreshToken(presented: string): Promise<RotationResult> {
  const presentedHash = hashOpaqueToken(presented);

  return unscoped().begin(async (tx) => {
    // FOR UPDATE on the token row: two refreshes racing with the same token must not
    // both succeed, which would issue two live tokens from one and make the reuse
    // detection below meaningless.
    const [row] = await tx<
      {
        id: string;
        sessionId: string;
        userId: string;
        consumedAt: Date | null;
        expiresAt: Date;
        sessionRevokedAt: Date | null;
      }[]
    >`
      SELECT rt.id,
             rt.session_id,
             s.user_id,
             rt.consumed_at,
             rt.expires_at,
             s.revoked_at AS session_revoked_at
      FROM refresh_tokens rt
      JOIN sessions s ON s.id = rt.session_id
      WHERE rt.token_hash = ${presentedHash}
      FOR UPDATE OF rt
    `;

    if (row === undefined) return { outcome: "rejected" } as const;

    if (row.consumedAt !== null) {
      // Revoke the entire session, not just this token. The legitimate holder's
      // current token is descended from this one, so letting it live would leave the
      // thief's access in place alongside it.
      await tx`
        UPDATE sessions
        SET revoked_at = now(), revoked_reason = 'refresh_token_reuse'
        WHERE id = ${row.sessionId} AND revoked_at IS NULL
      `;
      return {
        outcome: "reuse_detected",
        sessionId: row.sessionId,
        userId: row.userId,
      } as const;
    }

    if (row.sessionRevokedAt !== null) return { outcome: "rejected" } as const;
    if (row.expiresAt.getTime() <= Date.now()) return { outcome: "rejected" } as const;

    const replacement = newOpaqueToken();
    const expiresAt = expiresIn(REFRESH_TOKEN_TTL_SECONDS);

    const [issued] = await tx<{ id: string }[]>`
      INSERT INTO refresh_tokens (session_id, token_hash, expires_at)
      VALUES (${row.sessionId}, ${replacement.hash}, ${expiresAt})
      RETURNING id
    `;
    if (issued === undefined) throw new Error("refresh token insert returned no row");

    await tx`
      UPDATE refresh_tokens
      SET consumed_at = now(), replaced_by_id = ${issued.id}
      WHERE id = ${row.id}
    `;
    await tx`UPDATE sessions SET last_used_at = now() WHERE id = ${row.sessionId}`;

    return {
      outcome: "rotated",
      tokens: {
        sessionId: row.sessionId,
        accessToken: mintAccessToken(row.userId, row.sessionId),
        refreshToken: replacement.token,
        refreshTokenExpiresAt: expiresAt,
      },
    } as const;
  }) as Promise<RotationResult>;
}

export async function revokeSession(sessionId: string, reason: RevocationReason): Promise<void> {
  await unscoped()`
    UPDATE sessions
    SET revoked_at = now(), revoked_reason = ${reason}
    WHERE id = ${sessionId} AND revoked_at IS NULL
  `;
}

/** Used when a password changes: every other device must sign in again. */
export async function revokeAllSessions(
  userId: string,
  reason: RevocationReason,
  except?: string,
): Promise<number> {
  const result = await unscoped()`
    UPDATE sessions
    SET revoked_at = now(), revoked_reason = ${reason}
    WHERE user_id = ${userId}
      AND revoked_at IS NULL
      AND (${except ?? null}::uuid IS NULL OR id <> ${except ?? null}::uuid)
  `;
  return result.count;
}

/** True when the session behind an access token is still live. */
export async function sessionIsLive(sessionId: string): Promise<boolean> {
  const [row] = await unscoped()<{ id: string }[]>`
    SELECT id FROM sessions WHERE id = ${sessionId} AND revoked_at IS NULL
  `;
  return row !== undefined;
}
