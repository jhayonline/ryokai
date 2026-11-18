/**
 * Session resolution for pages, as opposed to API routes.
 *
 * A route handler answers an unauthenticated request with 401; a page has to send the
 * person somewhere. Same checks, different ending — so this returns null rather than
 * throwing, and the caller redirects.
 */

import { redirect } from "next/navigation";
import { capabilitiesOf, type Capability, can } from "./auth/rbac.ts";
import { sessionIsLive } from "./auth/sessions.ts";
import { verifyAccessToken } from "./auth/tokens.ts";
import { unscoped, withScope } from "./db.ts";
import { readAccessToken } from "./http/cookies.ts";
import type { MemberRole } from "@ryokai/contracts/generated";

export interface PageUser {
  readonly userId: string;
  readonly sessionId: string;
  readonly email: string;
  readonly name: string;
  readonly emailVerified: boolean;
}

export async function currentUser(): Promise<PageUser | null> {
  const token = await readAccessToken();
  if (token === null) return null;

  const claims = verifyAccessToken(token);
  if (claims === null) return null;
  if (!(await sessionIsLive(claims.sid))) return null;

  const [user] = await unscoped()<
    { id: string; email: string; name: string; emailVerifiedAt: Date | null }[]
  >`
    SELECT id, email, name, email_verified_at
    FROM users WHERE id = ${claims.sub} AND deleted_at IS NULL
  `;
  if (user === undefined) return null;

  return {
    userId: user.id,
    sessionId: claims.sid,
    email: user.email,
    name: user.name,
    emailVerified: user.emailVerifiedAt !== null,
  };
}

export async function requireUser(returnTo?: string): Promise<PageUser> {
  const user = await currentUser();
  if (user !== null) return user;

  // Carries the destination so signing in lands where the person was going, rather
  // than dropping them on a dashboard and making them navigate again.
  const target =
    returnTo === undefined ? "/sign-in" : `/sign-in?next=${encodeURIComponent(returnTo)}`;
  redirect(target);
}

export interface PageWorkspace {
  readonly id: string;
  readonly slug: string;
  readonly name: string;
  readonly role: MemberRole;
  readonly capabilities: Capability[];
}

export interface PageContext {
  readonly user: PageUser;
  readonly workspace: PageWorkspace;
}

/**
 * Resolves a workspace the signed-in user is actually a member of.
 *
 * A workspace that exists but is somebody else's is a 404, exactly as one that does
 * not exist — the slug is in URLs people share, and a different answer for the two
 * cases would turn the address bar into a directory of who uses Ryokai.
 */
export async function requireWorkspace(slug: string): Promise<PageContext> {
  const user = await requireUser(`/${slug}`);

  const [row] = await withScope({ userId: user.userId }, (tx) =>
    tx<{ id: string; name: string; role: MemberRole }[]>`
      SELECT w.id, w.name, m.role
      FROM workspaces w
      JOIN members m ON m.workspace_id = w.id
      WHERE w.slug = ${slug}
        AND w.deleted_at IS NULL
        AND m.user_id = ${user.userId}
        AND m.accepted_at IS NOT NULL
    `,
  );

  if (row === undefined) redirect("/dashboard");

  return {
    user,
    workspace: {
      id: row.id,
      slug,
      name: row.name,
      role: row.role,
      capabilities: capabilitiesOf(row.role),
    },
  };
}

export function allows(workspace: PageWorkspace, capability: Capability): boolean {
  return can(workspace.role, capability);
}
