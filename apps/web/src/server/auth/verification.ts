/**
 * Email verification and password reset.
 *
 * Both are single-use tokens stored as hashes, in separate tables, so one cannot be
 * redeemed at the other's endpoint. Neither flow reveals whether an address is
 * registered: the caller is expected to return the same response either way, which is
 * why `requestPasswordReset` returns null rather than throwing.
 */

import { recordAcrossUserWorkspaces } from "../audit.ts";
import { scopedTransaction, unscoped } from "../db.ts";
import { hashPassword } from "./password.ts";
import { revokeAllSessions } from "./sessions.ts";
import {
  EMAIL_VERIFICATION_TTL_SECONDS,
  expiresIn,
  hashOpaqueToken,
  newOpaqueToken,
  PASSWORD_RESET_TTL_SECONDS,
} from "./tokens.ts";
import { normaliseEmail } from "./accounts.ts";
import { acceptPendingMemberships } from "../workspaces.ts";

export interface RequestContext {
  readonly ipAddress?: string | null;
  readonly userAgent?: string | null;
}

// --- email verification ------------------------------------------------------

/** Issues a fresh token, invalidating any outstanding one for that user. */
export async function issueEmailVerification(userId: string): Promise<string | null> {
  const token = newOpaqueToken();

  return unscoped().begin(async (tx) => {
    const [user] = await tx<{ emailVerifiedAt: Date | null }[]>`
      SELECT email_verified_at FROM users WHERE id = ${userId} AND deleted_at IS NULL
    `;
    if (user === undefined || user.emailVerifiedAt !== null) return null;

    // Superseding the previous token means a forwarded old email stops working, which
    // is what someone who just asked for a new one expects.
    await tx`
      UPDATE email_verification_tokens SET consumed_at = now()
      WHERE user_id = ${userId} AND consumed_at IS NULL
    `;
    await tx`
      INSERT INTO email_verification_tokens (user_id, token_hash, expires_at)
      VALUES (${userId}, ${token.hash}, ${expiresIn(EMAIL_VERIFICATION_TTL_SECONDS)})
    `;

    return token.token;
  }) as Promise<string | null>;
}

export type VerifyEmailResult =
  | { readonly outcome: "verified"; readonly userId: string }
  | { readonly outcome: "already_verified"; readonly userId: string }
  | { readonly outcome: "invalid" };

export async function verifyEmail(presented: string): Promise<VerifyEmailResult> {
  const presentedHash = hashOpaqueToken(presented);

  return scopedTransaction(async (tx, rescope) => {
    const [row] = await tx<
      { id: string; userId: string; consumedAt: Date | null; expiresAt: Date; verifiedAt: Date | null }[]
    >`
      SELECT t.id, t.user_id, t.consumed_at, t.expires_at, u.email_verified_at AS verified_at
      FROM email_verification_tokens t
      JOIN users u ON u.id = t.user_id
      WHERE t.token_hash = ${presentedHash} AND u.deleted_at IS NULL
      FOR UPDATE OF t
    `;

    if (row === undefined) return { outcome: "invalid" } as const;
    if (row.verifiedAt !== null) return { outcome: "already_verified", userId: row.userId } as const;
    if (row.consumedAt !== null) return { outcome: "invalid" } as const;
    if (row.expiresAt.getTime() <= Date.now()) return { outcome: "invalid" } as const;

    await tx`UPDATE email_verification_tokens SET consumed_at = now() WHERE id = ${row.id}`;
    await tx`UPDATE users SET email_verified_at = now() WHERE id = ${row.userId}`;

    await recordAcrossUserWorkspaces(tx, rescope, row.userId, {
      action: "email.verified",
      subjectType: "User",
      subjectId: row.userId,
    });

    return { outcome: "verified", userId: row.userId } as const;
  });
}

// --- password reset ----------------------------------------------------------

/**
 * Returns a token for a known address, or null for an unknown one.
 *
 * The caller must respond identically in both cases. Returning null rather than
 * throwing makes that the easy thing to do.
 */
export async function requestPasswordReset(email: string): Promise<{
  readonly token: string;
  readonly userId: string;
  readonly name: string;
} | null> {
  const token = newOpaqueToken();

  return unscoped().begin(async (tx) => {
    const [user] = await tx<{ id: string; name: string }[]>`
      SELECT id, name FROM users
      WHERE email = ${normaliseEmail(email)} AND deleted_at IS NULL
    `;
    if (user === undefined) return null;

    await tx`
      UPDATE password_reset_tokens SET consumed_at = now()
      WHERE user_id = ${user.id} AND consumed_at IS NULL
    `;
    await tx`
      INSERT INTO password_reset_tokens (user_id, token_hash, expires_at)
      VALUES (${user.id}, ${token.hash}, ${expiresIn(PASSWORD_RESET_TTL_SECONDS)})
    `;

    return { token: token.token, userId: user.id, name: user.name };
  }) as Promise<{ token: string; userId: string; name: string } | null>;
}

export type ResetPasswordResult =
  | {
      readonly outcome: "reset";
      readonly userId: string;
      readonly sessionsRevoked: number;
      /** Invitations this reset completed: see `acceptPendingMemberships`. */
      readonly membershipsAccepted: number;
    }
  | { readonly outcome: "invalid" };

export async function resetPassword(
  presented: string,
  newPassword: string,
  context: RequestContext = {},
): Promise<ResetPasswordResult> {
  const presentedHash = hashOpaqueToken(presented);
  const passwordHash = await hashPassword(newPassword);

  const outcome = await scopedTransaction(async (tx, rescope) => {
    const [row] = await tx<
      { id: string; userId: string; consumedAt: Date | null; expiresAt: Date }[]
    >`
      SELECT t.id, t.user_id, t.consumed_at, t.expires_at
      FROM password_reset_tokens t
      JOIN users u ON u.id = t.user_id
      WHERE t.token_hash = ${presentedHash} AND u.deleted_at IS NULL
      FOR UPDATE OF t
    `;

    if (row === undefined) return { outcome: "invalid" } as const;
    if (row.consumedAt !== null) return { outcome: "invalid" } as const;
    if (row.expiresAt.getTime() <= Date.now()) return { outcome: "invalid" } as const;

    await tx`
      UPDATE password_reset_tokens
      SET consumed_at = now(), redeemed_ip = ${context.ipAddress ?? null}
      WHERE id = ${row.id}
    `;
    await tx`
      UPDATE user_credentials
      SET password_hash = ${passwordHash}, password_changed_at = now()
      WHERE user_id = ${row.userId}
    `;

    // A reset is also the remedy for a compromised account, so every outstanding
    // reset token is spent, not just the one redeemed.
    await tx`
      UPDATE password_reset_tokens SET consumed_at = now()
      WHERE user_id = ${row.userId} AND consumed_at IS NULL
    `;

    // Setting a password through an emailed link proves control of the address, which
    // is exactly what an invitation is waiting for. An invited shell account has no
    // other way in, so this is the step that turns the invitation into access.
    const membershipsAccepted = await acceptPendingMemberships(tx, rescope, row.userId);

    await recordAcrossUserWorkspaces(tx, rescope, row.userId, {
      action: "password.reset",
      subjectType: "User",
      subjectId: row.userId,
      ...(context.ipAddress === undefined && context.userAgent === undefined
        ? {}
        : { request: context }),
    });

    return { outcome: "reset", userId: row.userId, membershipsAccepted } as const;
  });

  if (outcome.outcome === "invalid") return outcome;

  // Outside the transaction: whoever had access before the reset must lose it, and
  // that is true whether or not the session revocation and the password write land
  // atomically. Doing it after means a failure here leaves the new password in place
  // with stale sessions, which is recoverable; doing it inside would roll the
  // password change back on a transient failure, which is not what the user asked
  // for.
  const sessionsRevoked = await revokeAllSessions(outcome.userId, "password_changed");

  return {
    outcome: "reset",
    userId: outcome.userId,
    sessionsRevoked,
    membershipsAccepted: outcome.membershipsAccepted,
  };
}
