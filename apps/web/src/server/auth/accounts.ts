/**
 * Account creation and sign-in.
 *
 * Signing up builds a complete, usable tenant in one transaction: the user, their
 * credentials, a workspace, an owner membership and a wallet. Partially built
 * accounts are the kind of state that is discovered weeks later by a support ticket,
 * so there is deliberately no path that produces one.
 */

import { randomUUID } from "node:crypto";
import { record } from "../audit.ts";
import { scopedTransaction, unscoped, type Tx } from "../db.ts";
import { burnVerificationTime, hashPassword, verifyPassword } from "./password.ts";
import { slugCandidates, slugify } from "./slug.ts";
import { EMAIL_VERIFICATION_TTL_SECONDS, expiresIn, newOpaqueToken } from "./tokens.ts";

const UNIQUE_VIOLATION = "23505";

export function normaliseEmail(email: string): string {
  return email.trim().toLowerCase();
}

export interface SignUpInput {
  readonly email: string;
  readonly name: string;
  readonly password: string;
  readonly workspaceName: string;
  readonly request?: { ipAddress?: string | null; userAgent?: string | null };
}

export type SignUpResult =
  | {
      readonly outcome: "created";
      readonly userId: string;
      readonly workspaceId: string;
      readonly workspaceSlug: string;
      /** Sent by email. Held once, never stored in plaintext. */
      readonly verificationToken: string;
    }
  /**
   * Returned rather than silently succeeding. Hiding it would avoid confirming that
   * an address is registered, at the cost of a sign-up form that appears to work and
   * produces no account — which generates more support load than the disclosure is
   * worth, and the sign-in form reveals the same thing to anyone determined.
   */
  | { readonly outcome: "email_taken" };

export async function signUp(input: SignUpInput): Promise<SignUpResult> {
  const email = normaliseEmail(input.email);
  const passwordHash = await hashPassword(input.password);
  const verification = newOpaqueToken();

  return scopedTransaction(async (tx, rescope) => {
    const user = await insertUser(tx, email, input.name.trim());
    if (user === null) return { outcome: "email_taken" } as const;

    await tx`
      INSERT INTO user_credentials (user_id, password_hash)
      VALUES (${user.id}, ${passwordHash})
    `;

    // The id is generated here, not by the database, so scope can be established
    // before the row exists. Under row-level security an INSERT ... RETURNING needs
    // the new row to be visible through a SELECT policy as well, and a workspace
    // created outside its own scope is visible through none of them.
    const workspaceId = randomUUID();
    await rescope({ userId: user.id, workspaceId });

    const workspace = await insertWorkspace(tx, workspaceId, input.workspaceName.trim());

    await tx`
      INSERT INTO members (workspace_id, user_id, role, accepted_at)
      VALUES (${workspace.id}, ${user.id}, 'owner', now())
    `;
    await tx`INSERT INTO wallets (workspace_id) VALUES (${workspace.id})`;

    await tx`
      INSERT INTO email_verification_tokens (user_id, token_hash, expires_at)
      VALUES (${user.id}, ${verification.hash}, ${expiresIn(EMAIL_VERIFICATION_TTL_SECONDS)})
    `;

    await record(tx, {
      workspaceId: workspace.id,
      actorUserId: user.id,
      action: "workspace.created",
      subjectType: "Workspace",
      subjectId: workspace.id,
      after: { name: workspace.name, slug: workspace.slug },
      ...(input.request === undefined ? {} : { request: input.request }),
    });

    return {
      outcome: "created",
      userId: user.id,
      workspaceId: workspace.id,
      workspaceSlug: workspace.slug,
      verificationToken: verification.token,
    } as const;
  });
}

async function insertUser(
  tx: Tx,
  email: string,
  name: string,
): Promise<{ id: string } | null> {
  // The unique index on email covers live users only — a previously deleted address
  // becomes available again — so it is a partial index and cannot be named as an
  // ON CONFLICT target. Checking before inserting would race, which leaves catching
  // the violation.
  //
  // Inside a savepoint, because in Postgres a failed statement aborts the entire
  // transaction: catching the error in application code does not make the
  // transaction usable again, and every statement after it would fail with
  // "current transaction is aborted". The savepoint rolls back the failed insert
  // alone and leaves the rest of the sign-up transaction intact.
  try {
    return await tx.savepoint(async (sp) => {
      const [user] = await sp<{ id: string }[]>`
        INSERT INTO users (email, name) VALUES (${email}, ${name}) RETURNING id
      `;
      if (user === undefined) throw new Error("user insert returned no row");
      return user;
    });
  } catch (error) {
    if (isUniqueViolation(error)) return null;
    throw error;
  }
}

async function insertWorkspace(
  tx: Tx,
  id: string,
  name: string,
): Promise<{ id: string; name: string; slug: string }> {
  const base = slugify(name);

  for (const candidate of slugCandidates(base)) {
    const [workspace] = await tx<{ id: string; name: string; slug: string }[]>`
      INSERT INTO workspaces (id, name, slug) VALUES (${id}, ${name}, ${candidate})
      ON CONFLICT (slug) DO NOTHING
      RETURNING id, name, slug
    `;
    if (workspace !== undefined) return workspace;
  }

  throw new Error(`could not find an available slug for "${name}"`);
}

function isUniqueViolation(error: unknown): boolean {
  return (
    typeof error === "object" &&
    error !== null &&
    (error as { code?: string }).code === UNIQUE_VIOLATION
  );
}

export interface SignInResult {
  readonly userId: string;
  readonly name: string;
  readonly emailVerified: boolean;
}

/**
 * Verifies a password. Returns null for both an unknown address and a wrong
 * password, having spent comparable time either way.
 */
export async function verifyCredentials(
  email: string,
  password: string,
): Promise<SignInResult | null> {
  const [row] = await unscoped()<
    { id: string; name: string; emailVerifiedAt: Date | null; passwordHash: string }[]
  >`
    SELECT u.id, u.name, u.email_verified_at, c.password_hash
    FROM users u
    JOIN user_credentials c ON c.user_id = u.id
    WHERE u.email = ${normaliseEmail(email)} AND u.deleted_at IS NULL
  `;

  if (row === undefined) {
    // Without this, the response time distinguishes a registered address from an
    // unregistered one, which turns the sign-in form into an account enumerator.
    await burnVerificationTime(password);
    return null;
  }

  if (!(await verifyPassword(password, row.passwordHash))) return null;

  return {
    userId: row.id,
    name: row.name,
    emailVerified: row.emailVerifiedAt !== null,
  };
}
