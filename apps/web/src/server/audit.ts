/**
 * Audit log writes.
 *
 * `record` takes the transaction performing the change, not a connection, and that is
 * the whole point: the entry commits with the change or not at all. An audit log
 * written on a separate connection drifts — entries for changes that rolled back,
 * changes with no entry because the write failed after the commit — and an audit log
 * that is sometimes wrong is worse than none, because it is still believed.
 */

import type { Tx } from "./db.ts";

/** Dotted and past tense, matching the CHECK constraint on the column. */
export type AuditAction =
  | "workspace.created"
  | "workspace.updated"
  | "member.invited"
  | "member.role_changed"
  | "member.removed"
  | "project.created"
  | "project.deleted"
  | "environment.created"
  | "environment.deleted"
  | "deployment.queued"
  | "deployment.cancelled"
  | "github.connected"
  | "github.disconnected"
  | "project.connected"
  | "secret.updated"
  | "secret.revealed"
  | "environment.rolled_back"
  | "environment.reserved"
  | "environment.unreserved"
  | "datastore.requested"
  | "datastore.removed"
  | "datastore.restored"
  | "hostname.claimed"
  | "hostname.released"
  | "hostname.made_primary"
  | "hostname.rechecked"
  | "password.changed"
  | "password.reset"
  | "email.verified"
  | "session.revoked";

export interface AuditEntry {
  readonly workspaceId: string;
  /** Null when the platform itself acted: a scheduled job, a provider webhook. */
  readonly actorUserId?: string | null;
  readonly action: AuditAction;
  readonly subjectType: string;
  readonly subjectId?: string | null;
  readonly before?: unknown;
  readonly after?: unknown;
  readonly request?: RequestContext;
}

export interface RequestContext {
  readonly ipAddress?: string | null;
  readonly userAgent?: string | null;
}

/** Values never written to the audit log, whatever the shape of the object. */
const REDACTED_KEYS = new Set([
  "password",
  "passwordHash",
  "password_hash",
  "token",
  "tokenHash",
  "token_hash",
  "secret",
  "value",
  "apiKey",
  "accessToken",
  "refreshToken",
]);

/**
 * Replaces sensitive values with a marker, recursively.
 *
 * The audit log records that a secret changed, never what it changed to. Redacting
 * here rather than at each call site means a new handler cannot leak a value into the
 * log by forgetting.
 */
export function redact(value: unknown): unknown {
  if (Array.isArray(value)) return value.map(redact);

  if (typeof value === "object" && value !== null) {
    const result: Record<string, unknown> = {};
    for (const [key, nested] of Object.entries(value)) {
      result[key] = REDACTED_KEYS.has(key) ? "[redacted]" : redact(nested);
    }
    return result;
  }

  return value;
}

/**
 * Records a user-level security event in every workspace that user belongs to.
 *
 * A password change or an email verification is not scoped to one workspace, but it
 * is security-relevant to all of them: a maintainer reviewing their workspace's audit
 * log should see that a member's credentials changed. Scope is re-established per
 * entry because the insert policy compares against it.
 */
export async function recordAcrossUserWorkspaces(
  tx: Tx,
  rescope: (scope: { workspaceId?: string; userId?: string }) => Promise<void>,
  userId: string,
  entry: Omit<AuditEntry, "workspaceId" | "actorUserId">,
): Promise<void> {
  // The user scope has to be established before this read: `members` is under a
  // policy that only exposes a user's own memberships, so an unscoped query here
  // finds none and the event is silently never recorded.
  await rescope({ userId });

  const memberships = await tx<{ workspaceId: string }[]>`
    SELECT workspace_id FROM members WHERE user_id = ${userId}
  `;

  for (const { workspaceId } of memberships) {
    await rescope({ workspaceId, userId });
    await record(tx, { ...entry, workspaceId, actorUserId: userId });
  }
}

export async function record(tx: Tx, entry: AuditEntry): Promise<void> {
  await tx`
    INSERT INTO audit_log_entries
      (workspace_id, actor_user_id, action, subject_type, subject_id,
       before, after, ip_address, user_agent)
    VALUES (
      ${entry.workspaceId},
      ${entry.actorUserId ?? null},
      ${entry.action},
      ${entry.subjectType},
      ${entry.subjectId ?? null},
      ${entry.before === undefined ? null : JSON.stringify(redact(entry.before))},
      ${entry.after === undefined ? null : JSON.stringify(redact(entry.after))},
      ${entry.request?.ipAddress ?? null},
      ${entry.request?.userAgent ?? null}
    )
  `;
}
