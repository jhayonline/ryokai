/**
 * Managed databases, from the dashboard's side.
 *
 * Everything here writes a row and waits. The web tier holds no cluster credentials
 * and no superuser on anything: asking for a database is an insert, removing one is a
 * status change, and the steward is what makes either true. A dashboard that could
 * create a database directly would be a dashboard whose compromise reached every
 * customer's data.
 *
 * The connection string is deliberately absent from everything this module returns.
 * It arrives in the environment, which is the only place it is any use, and a
 * dashboard that displayed it would turn a credential scoped to one namespace into
 * one that has been read, copied and pasted somewhere else.
 */

import { withScope } from "./db.ts";
import { record } from "./audit.ts";

/** How a status reads to somebody who did not write the state machine. */
const STATUS_PROSE: Record<string, string> = {
  requested: "Waiting to be created",
  provisioning: "Being created",
  available: "Ready",
  restoring: "Being restored",
  failed: "Could not be created",
  deleting: "Being removed",
};

export interface Datastore {
  readonly id: string;
  readonly name: string;
  readonly engine: string;
  readonly status: string;
  readonly explanation: string;
  readonly size: string;
  readonly retentionDays: number;
  readonly failureReason: string | null;
  readonly availableAt: Date | null;
  /** The variable its connection string arrives as, so the dashboard can say so. */
  readonly variable: string;
  /** Oldest moment that can still be restored to, or null when nothing is backed up. */
  readonly earliestRestore: Date | null;
  readonly backupCount: number;
}

/** `MAIN_DATABASE_URL` for a database called `main`. Mirrors the steward's rule. */
function variableName(name: string, engine: string): string {
  return `${name.toUpperCase()}_${engine === "valkey" ? "REDIS_URL" : "DATABASE_URL"}`;
}

export async function listDatastores(
  workspaceId: string,
  userId: string,
  environmentId: string,
): Promise<readonly Datastore[]> {
  const rows = await withScope({ workspaceId, userId }, (tx) =>
    tx<
      {
        id: string;
        name: string;
        engine: string;
        status: string;
        size: string;
        retentionDays: number;
        failureReason: string | null;
        availableAt: Date | null;
        earliestRestore: Date | null;
        backupCount: string;
      }[]
    >`
      SELECT d.id, d.name, d.engine::text AS engine, d.status::text AS status,
             d.size::text AS size, d.retention_days, d.failure_reason, d.available_at,
             -- Recovery is continuous from the oldest base backup still inside its
             -- retention through to now, so the oldest completed one is the boundary
             -- rather than a list of points to pick from.
             (SELECT min(b.completed_at) FROM datastore_backups b
               WHERE b.datastore_id = d.id
                 AND b.completed_at IS NOT NULL
                 AND b.expires_at > now()) AS earliest_restore,
             (SELECT count(*) FROM datastore_backups b
               WHERE b.datastore_id = d.id AND b.completed_at IS NOT NULL) AS backup_count
      FROM datastores d
      WHERE d.environment_id = ${environmentId} AND d.deleted_at IS NULL
      ORDER BY d.created_at
    `,
  );

  return rows.map((row) => ({
    ...row,
    explanation: STATUS_PROSE[row.status] ?? row.status,
    variable: variableName(row.name, row.engine),
    backupCount: Number(row.backupCount),
  }));
}

/**
 * Asks for a database.
 *
 * Inserted as `requested` and nothing else. The row-level security policy will not
 * accept any other status from this tier, which is the guarantee rather than this
 * function's good manners.
 */
export async function createDatastore(
  workspaceId: string,
  userId: string,
  environmentId: string,
  name: string,
  engine: string,
  size: string,
): Promise<{ id: string }> {
  return withScope({ workspaceId, userId }, async (tx) => {
    const [created] = await tx<{ id: string }[]>`
      INSERT INTO datastores (workspace_id, environment_id, engine, name, size)
      VALUES (${workspaceId}, ${environmentId}, ${engine}::datastore_engine,
              ${name}, ${size}::process_size)
      RETURNING id
    `;

    if (created === undefined) throw new Error("The database could not be requested.");

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "datastore.requested",
      subjectType: "Datastore",
      subjectId: created.id,
      after: { name, engine, size },
    });

    return created;
  });
}

/**
 * Asks for a database to go away.
 *
 * Marked `deleting` rather than deleted. The row is the only record that whatever is
 * sitting in object storage under this datastore's prefix belongs to somebody, and
 * the steward clears the database itself before anything here changes again.
 */
export async function removeDatastore(
  workspaceId: string,
  userId: string,
  datastoreId: string,
): Promise<void> {
  await withScope({ workspaceId, userId }, async (tx) => {
    const [found] = await tx<{ name: string; status: string }[]>`
      SELECT name, status::text AS status FROM datastores
      WHERE id = ${datastoreId} AND deleted_at IS NULL
    `;

    if (found === undefined) throw new Error("That database no longer exists.");

    await tx`
      UPDATE datastores SET status = 'deleting', updated_at = now()
      WHERE id = ${datastoreId}
    `;

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "datastore.removed",
      subjectType: "Datastore",
      subjectId: datastoreId,
      before: { name: found.name, status: found.status },
    });
  });
}

export interface Restore {
  readonly id: string;
  readonly sourceName: string;
  readonly targetName: string;
  readonly recoveryTarget: Date;
  readonly startedAt: Date;
  readonly completedAt: Date | null;
  readonly failureReason: string | null;
}

export async function listRestores(
  workspaceId: string,
  userId: string,
  environmentId: string,
): Promise<readonly Restore[]> {
  return withScope({ workspaceId, userId }, (tx) =>
    tx<Restore[]>`
      SELECT r.id,
             source.name AS source_name,
             target.name AS target_name,
             r.recovery_target, r.started_at, r.completed_at, r.failure_reason
      FROM datastore_restores r
      JOIN datastores source ON source.id = r.source_datastore_id
      JOIN datastores target ON target.id = r.target_datastore_id
      WHERE target.environment_id = ${environmentId}
      ORDER BY r.started_at DESC
      LIMIT 20
    `,
  );
}

/**
 * Starts a restore to a moment in the past.
 *
 * Creates the datastore it will land in as part of the same transaction, because a
 * restore with no target is a row that can never be acted on, and a target with no
 * restore is a database the customer did not ask for and will be billed for.
 *
 * It never lands on the source. The database refuses that outright, and the reason is
 * worth repeating: a restore to a misjudged moment is recoverable only while the
 * original is still there.
 */
export async function requestRestore(
  workspaceId: string,
  userId: string,
  datastoreId: string,
  recoveryTarget: Date,
): Promise<{ id: string; targetName: string }> {
  return withScope({ workspaceId, userId }, async (tx) => {
    const [source] = await tx<
      {
        id: string;
        name: string;
        engine: string;
        size: string;
        environmentId: string;
        availableAt: Date | null;
        earliest: Date | null;
      }[]
    >`
      SELECT d.id, d.name, d.engine::text AS engine, d.size::text AS size,
             d.environment_id, d.available_at,
             (SELECT min(b.completed_at) FROM datastore_backups b
               WHERE b.datastore_id = d.id
                 AND b.completed_at IS NOT NULL
                 AND b.expires_at > now()) AS earliest
      FROM datastores d
      WHERE d.id = ${datastoreId} AND d.deleted_at IS NULL AND d.status = 'available'
    `;

    if (source === undefined) {
      throw new Error("That database is not available to restore from.");
    }

    // Checked here rather than left to fail hours later inside the steward. A
    // recovery target outside the archive produces a cluster that never finishes
    // recovering, and the customer waits through all of it to be told no.
    if (source.earliest === null) {
      throw new Error("Nothing has been backed up yet, so there is nowhere to go back to.");
    }

    if (recoveryTarget < source.earliest) {
      throw new Error(
        `The oldest moment that can be restored is ${source.earliest.toISOString()}.`,
      );
    }

    if (recoveryTarget > new Date()) {
      throw new Error("That moment has not happened yet.");
    }

    const targetName = await freeName(tx, source.environmentId, source.name);

    const [target] = await tx<{ id: string }[]>`
      INSERT INTO datastores (workspace_id, environment_id, engine, name, size)
      VALUES (${workspaceId}, ${source.environmentId}, ${source.engine}::datastore_engine,
              ${targetName}, ${source.size}::process_size)
      RETURNING id
    `;

    if (target === undefined) throw new Error("The restore could not be started.");

    const [restore] = await tx<{ id: string }[]>`
      INSERT INTO datastore_restores
        (workspace_id, source_datastore_id, target_datastore_id,
         recovery_target, requested_by_user_id)
      VALUES (${workspaceId}, ${datastoreId}, ${target.id},
              ${recoveryTarget}, ${userId})
      RETURNING id
    `;

    if (restore === undefined) throw new Error("The restore could not be started.");

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "datastore.restored",
      subjectType: "Datastore",
      subjectId: datastoreId,
      after: {
        restoreId: restore.id,
        targetName,
        recoveryTarget: recoveryTarget.toISOString(),
      },
    });

    return { id: restore.id, targetName };
  });
}

/**
 * A name for the restored copy that is not already taken.
 *
 * `main_restored`, then `main_restored_2`, and so on. Somebody restoring twice in one
 * afternoon is somebody having a bad day, and the second attempt failing on a unique
 * index would be the platform adding to it.
 */
async function freeName(
  tx: Parameters<Parameters<typeof withScope>[1]>[0],
  environmentId: string,
  sourceName: string,
): Promise<string> {
  const taken = await tx<{ name: string }[]>`
    SELECT name FROM datastores
    WHERE environment_id = ${environmentId} AND deleted_at IS NULL
  `;

  const names = new Set(taken.map((row) => row.name));

  // The column allows forty characters, so a long source name is trimmed to leave
  // room for the suffix rather than producing a name the insert would reject.
  const stem = `${sourceName.slice(0, 28)}_restored`;

  if (!names.has(stem)) return stem;

  for (let attempt = 2; attempt < 100; attempt += 1) {
    const candidate = `${stem}_${attempt}`;
    if (!names.has(candidate)) return candidate;
  }

  throw new Error("Too many restored copies of that database already exist.");
}
