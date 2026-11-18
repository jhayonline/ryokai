/**
 * Workspace and team operations.
 *
 * The rules enforced here are the ones that cannot be expressed as a database
 * constraint because they span rows: a workspace always keeps an owner, and nobody
 * can grant authority they do not hold.
 */

import type { MemberRole } from "@ryokai/contracts/generated";
import { record } from "./audit.ts";
import { scopedTransaction, withScope, type Tx } from "./db.ts";
import { ApiError } from "./http/errors.ts";
import { atLeast } from "./auth/rbac.ts";
import { expiresIn, newOpaqueToken, PASSWORD_RESET_TTL_SECONDS } from "./auth/tokens.ts";
import { normaliseEmail } from "./auth/accounts.ts";

export interface WorkspaceSummary {
  readonly id: string;
  readonly slug: string;
  readonly name: string;
  readonly role: MemberRole;
}

/** Every workspace the user has accepted a membership of. */
export async function workspacesFor(userId: string): Promise<WorkspaceSummary[]> {
  return withScope({ userId }, async (tx) => {
    return tx<WorkspaceSummary[]>`
      SELECT w.id, w.slug, w.name, m.role
      FROM workspaces w
      JOIN members m ON m.workspace_id = w.id
      WHERE m.user_id = ${userId}
        AND m.accepted_at IS NOT NULL
        AND w.deleted_at IS NULL
      ORDER BY w.created_at
    `;
  });
}

export interface MemberView {
  readonly id: string;
  readonly userId: string;
  readonly email: string;
  readonly name: string;
  readonly role: MemberRole;
  readonly acceptedAt: Date | null;
  readonly createdAt: Date;
}

export async function membersOf(workspaceId: string, userId: string): Promise<MemberView[]> {
  return withScope({ workspaceId, userId }, async (tx) => {
    return tx<MemberView[]>`
      SELECT m.id, m.user_id, u.email, u.name, m.role, m.accepted_at, m.created_at
      FROM members m
      JOIN users u ON u.id = m.user_id
      WHERE m.workspace_id = ${workspaceId}
      ORDER BY m.role DESC, m.created_at
    `;
  });
}

export async function renameWorkspace(
  workspaceId: string,
  actorUserId: string,
  name: string,
): Promise<{ id: string; name: string; slug: string }> {
  return withScope({ workspaceId, userId: actorUserId }, async (tx) => {
    const [before] = await tx<{ name: string }[]>`
      SELECT name FROM workspaces WHERE id = ${workspaceId}
    `;
    if (before === undefined) throw new ApiError("not_found");

    const [updated] = await tx<{ id: string; name: string; slug: string }[]>`
      UPDATE workspaces SET name = ${name} WHERE id = ${workspaceId}
      RETURNING id, name, slug
    `;
    if (updated === undefined) throw new ApiError("not_found");

    // The slug is deliberately not regenerated. It appears in hostnames and in the
    // customer's own DNS records, so renaming a workspace must not silently move
    // every URL it owns.
    await record(tx, {
      workspaceId,
      actorUserId,
      action: "workspace.updated",
      subjectType: "Workspace",
      subjectId: workspaceId,
      before: { name: before.name },
      after: { name: updated.name },
    });

    return updated;
  });
}

// --- invitations -------------------------------------------------------------

export interface InviteResult {
  readonly memberId: string;
  readonly userId: string;
  readonly email: string;
  readonly isNewAccount: boolean;
  /** Present for a new account: the link that lets them set a password. */
  readonly setupToken: string | null;
}

/**
 * Invites someone to a workspace.
 *
 * An invitee with no Ryokai account gets a shell user with no credentials, which
 * cannot sign in: `accepted_at` stays null until they set a password through the
 * emailed link, and every authorisation path requires an accepted membership. So an
 * invitation that is never accepted grants nothing, and a mistyped address creates
 * an inert row rather than access for a stranger.
 */
export async function inviteMember(
  workspace: { id: string; slug: string },
  actor: { userId: string; role: MemberRole },
  invitee: { email: string; role: MemberRole },
): Promise<InviteResult> {
  const email = normaliseEmail(invitee.email);

  // Nobody grants authority they do not hold. Without this a maintainer could mint an
  // owner and inherit billing control through them.
  if (!atLeast(actor.role, invitee.role)) {
    throw new ApiError("forbidden", {
      message: `You cannot grant the ${invitee.role} role.`,
      details: { role: `Your own role is ${actor.role}.` },
    });
  }

  return scopedTransaction(async (tx, rescope) => {
    await rescope({ userId: actor.userId, workspaceId: workspace.id });

    const existing = await findUserByEmail(tx, email);
    const isNewAccount = existing === null;

    const user = existing ?? (await createShellUser(tx, email));

    const [already] = await tx<{ id: string }[]>`
      SELECT id FROM members
      WHERE workspace_id = ${workspace.id} AND user_id = ${user.id}
    `;
    if (already !== undefined) {
      throw new ApiError("conflict", { message: "That person is already in this workspace." });
    }

    // An existing account is accepted immediately: they can already sign in, and the
    // workspace simply appears in their list. A shell account has to prove control of
    // the address first.
    const [member] = await tx<{ id: string }[]>`
      INSERT INTO members (workspace_id, user_id, role, invited_by_user_id, accepted_at)
      VALUES (
        ${workspace.id}, ${user.id}, ${invitee.role}, ${actor.userId},
        ${isNewAccount ? null : new Date()}
      )
      RETURNING id
    `;
    if (member === undefined) throw new Error("member insert returned no row");

    let setupToken: string | null = null;
    if (isNewAccount) {
      const token = newOpaqueToken();
      setupToken = token.token;
      await tx`
        INSERT INTO password_reset_tokens (user_id, token_hash, expires_at)
        VALUES (${user.id}, ${token.hash}, ${expiresIn(PASSWORD_RESET_TTL_SECONDS)})
      `;
    }

    await record(tx, {
      workspaceId: workspace.id,
      actorUserId: actor.userId,
      action: "member.invited",
      subjectType: "Member",
      subjectId: member.id,
      after: { email, role: invitee.role, isNewAccount },
    });

    return { memberId: member.id, userId: user.id, email, isNewAccount, setupToken };
  });
}

async function findUserByEmail(tx: Tx, email: string): Promise<{ id: string } | null> {
  const [user] = await tx<{ id: string }[]>`
    SELECT id FROM users WHERE email = ${email} AND deleted_at IS NULL
  `;
  return user ?? null;
}

async function createShellUser(tx: Tx, email: string): Promise<{ id: string }> {
  // The name is a placeholder until they set up their account; the local part of the
  // address is better than an empty string in a member list.
  const placeholder = email.split("@")[0] ?? email;

  const [user] = await tx<{ id: string }[]>`
    INSERT INTO users (email, name) VALUES (${email}, ${placeholder}) RETURNING id
  `;
  if (user === undefined) throw new Error("shell user insert returned no row");
  return user;
}

/**
 * Marks every pending membership accepted once a user proves control of their email.
 *
 * Called after a password reset, which is also how an invited shell account first
 * sets a password. Scope is re-established per workspace because `members` is under a
 * policy that compares against it.
 */
export async function acceptPendingMemberships(
  tx: Tx,
  rescope: (scope: { workspaceId?: string; userId?: string }) => Promise<void>,
  userId: string,
): Promise<number> {
  await rescope({ userId });

  const pending = await tx<{ workspaceId: string }[]>`
    SELECT workspace_id FROM members WHERE user_id = ${userId} AND accepted_at IS NULL
  `;

  for (const { workspaceId } of pending) {
    await rescope({ workspaceId, userId });
    await tx`
      UPDATE members SET accepted_at = now()
      WHERE workspace_id = ${workspaceId} AND user_id = ${userId} AND accepted_at IS NULL
    `;
  }

  return pending.length;
}

// --- role changes and removal ------------------------------------------------

export async function changeMemberRole(
  workspace: { id: string },
  actor: { userId: string; role: MemberRole },
  memberId: string,
  role: MemberRole,
): Promise<void> {
  if (!atLeast(actor.role, role)) {
    throw new ApiError("forbidden", { message: `You cannot grant the ${role} role.` });
  }

  await withScope({ workspaceId: workspace.id, userId: actor.userId }, async (tx) => {
    const target = await loadMember(tx, workspace.id, memberId);

    if (target.userId === actor.userId) {
      // Self-service role changes are either an escalation or a way to lock yourself
      // out of your own workspace. Another member with the authority does it.
      throw new ApiError("forbidden", { message: "You cannot change your own role." });
    }

    // Demoting someone above you would let a maintainer remove an owner's authority.
    if (!atLeast(actor.role, target.role)) {
      throw new ApiError("forbidden", {
        message: `You cannot change a ${target.role}'s role.`,
      });
    }

    if (target.role === role) return;

    if (target.role === "owner") await assertAnotherOwnerRemains(tx, workspace.id, target.userId);

    await tx`UPDATE members SET role = ${role} WHERE id = ${memberId}`;

    await record(tx, {
      workspaceId: workspace.id,
      actorUserId: actor.userId,
      action: "member.role_changed",
      subjectType: "Member",
      subjectId: memberId,
      before: { role: target.role },
      after: { role },
    });
  });
}

export async function removeMember(
  workspace: { id: string },
  actor: { userId: string; role: MemberRole },
  memberId: string,
): Promise<{ removedUserId: string }> {
  return withScope({ workspaceId: workspace.id, userId: actor.userId }, async (tx) => {
    const target = await loadMember(tx, workspace.id, memberId);
    const isSelf = target.userId === actor.userId;

    // Leaving is always allowed; removing someone requires authority over them.
    if (!isSelf && !atLeast(actor.role, target.role)) {
      throw new ApiError("forbidden", { message: `You cannot remove a ${target.role}.` });
    }

    if (target.role === "owner") await assertAnotherOwnerRemains(tx, workspace.id, target.userId);

    await tx`DELETE FROM members WHERE id = ${memberId}`;

    await record(tx, {
      workspaceId: workspace.id,
      actorUserId: actor.userId,
      action: "member.removed",
      subjectType: "Member",
      subjectId: memberId,
      before: { userId: target.userId, role: target.role },
    });

    return { removedUserId: target.userId };
  });
}

async function loadMember(
  tx: Tx,
  workspaceId: string,
  memberId: string,
): Promise<{ id: string; userId: string; role: MemberRole }> {
  const [member] = await tx<{ id: string; userId: string; role: MemberRole }[]>`
    SELECT id, user_id, role FROM members
    WHERE id = ${memberId} AND workspace_id = ${workspaceId}
  `;
  if (member === undefined) throw new ApiError("not_found");
  return member;
}

/**
 * The invariant no constraint expresses: a workspace never loses its last owner.
 *
 * Without it a workspace can reach a state where nobody can manage billing or delete
 * it, which is only fixable by hand in the database — and the person asking for that
 * fix is already unhappy.
 */
async function assertAnotherOwnerRemains(
  tx: Tx,
  workspaceId: string,
  excludingUserId: string,
): Promise<void> {
  const [row] = await tx<{ owners: number }[]>`
    SELECT count(*)::int AS owners FROM members
    WHERE workspace_id = ${workspaceId}
      AND role = 'owner'
      AND accepted_at IS NOT NULL
      AND user_id <> ${excludingUserId}
  `;

  if ((row?.owners ?? 0) === 0) {
    throw new ApiError("conflict", {
      message: "A workspace must keep at least one owner. Promote someone else first.",
    });
  }
}

export interface AuditLogRow {
  readonly id: string;
  readonly action: string;
  readonly subjectType: string;
  readonly subjectId: string | null;
  readonly before: unknown;
  readonly after: unknown;
  readonly createdAt: Date;
  readonly actorEmail: string | null;
  readonly actorName: string | null;
}

export async function auditLogFor(
  workspaceId: string,
  userId: string,
  limit = 100,
): Promise<AuditLogRow[]> {
  return withScope({ workspaceId, userId }, async (tx) => {
    return tx<AuditLogRow[]>`
      SELECT a.id, a.action, a.subject_type, a.subject_id, a.before, a.after,
             a.created_at, u.email AS actor_email, u.name AS actor_name
      FROM audit_log_entries a
      LEFT JOIN users u ON u.id = a.actor_user_id
      WHERE a.workspace_id = ${workspaceId}
      ORDER BY a.created_at DESC
      LIMIT ${Math.min(Math.max(limit, 1), 200)}
    `;
  });
}

/**
 * Looks up a workspace as a given user.
 *
 * The user is a required argument rather than an optional one: `workspaces` is under
 * a policy, so a lookup without a scope silently finds nothing. Making the caller
 * pass it means that cannot be forgotten.
 */
export async function workspaceBySlug(
  slug: string,
  userId: string,
): Promise<{ id: string; slug: string; name: string } | null> {
  const [workspace] = await withScope({ userId }, (tx) =>
    tx<{ id: string; slug: string; name: string }[]>`
      SELECT id, slug, name FROM workspaces WHERE slug = ${slug} AND deleted_at IS NULL
    `,
  );
  return workspace ?? null;
}
