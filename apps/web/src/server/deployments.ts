/**
 * Deployments, from the dashboard's side.
 *
 * Queueing one is all the API does; the builder claims it, detects, builds and
 * records the artifact. The web tier deliberately cannot do any of that — it holds no
 * cluster credentials and no grant to create an artifact.
 */

import { record } from "./audit.ts";
import { withScope } from "./db.ts";
import { ApiError } from "./http/errors.ts";

export interface DeploymentSummary {
  readonly id: string;
  readonly environmentId: string;
  readonly environmentName: string;
  readonly projectSlug: string;
  readonly status: string;
  readonly trigger: string;
  readonly framework: string;
  readonly builder: string;
  readonly sourceBranch: string;
  readonly sourceCommit: string;
  readonly sourceMessage: string;
  readonly failureReason: string | null;
  readonly queuedAt: Date;
  readonly startedAt: Date | null;
  readonly finishedAt: Date | null;
}

/** Statuses that mean a build is still going. */
const IN_FLIGHT = ["queued", "detecting", "building", "publishing"] as const;

export async function listDeployments(
  workspaceId: string,
  userId: string,
  options: { environmentId?: string; limit?: number } = {},
): Promise<DeploymentSummary[]> {
  const limit = Math.min(Math.max(options.limit ?? 30, 1), 100);

  return withScope({ workspaceId, userId }, (tx) =>
    tx<DeploymentSummary[]>`
      SELECT d.id, d.environment_id, e.name AS environment_name, p.slug AS project_slug,
             d.status::text, d.trigger::text, d.framework::text, d.builder::text,
             d.source_branch, d.source_commit, d.source_message,
             d.failure_reason, d.queued_at, d.started_at, d.finished_at
      FROM deployments d
      JOIN environments e ON e.id = d.environment_id
      JOIN projects     p ON p.id = e.project_id
      WHERE d.workspace_id = ${workspaceId}
        AND (${options.environmentId ?? null}::uuid IS NULL
             OR d.environment_id = ${options.environmentId ?? null}::uuid)
      ORDER BY d.queued_at DESC
      LIMIT ${limit}
    `,
  );
}

export interface LogLine {
  readonly sequence: number;
  readonly stream: string;
  readonly message: string;
  readonly at: Date;
}

/**
 * A page of the build log.
 *
 * `after` is a sequence number rather than a timestamp, so a dashboard polling for
 * new lines cannot miss ones written in the same millisecond — which, during a build,
 * is most of them.
 */
export async function deploymentLog(
  workspaceId: string,
  userId: string,
  deploymentId: string,
  after = -1,
  limit = 500,
): Promise<LogLine[]> {
  return withScope({ workspaceId, userId }, (tx) =>
    tx<LogLine[]>`
      SELECT sequence, stream::text, message, at
      FROM deployment_log_lines
      WHERE deployment_id = ${deploymentId} AND sequence > ${after}
      ORDER BY sequence
      LIMIT ${Math.min(Math.max(limit, 1), 2000)}
    `,
  );
}

export interface QueueResult {
  readonly deploymentId: string;
  readonly superseded: number;
}

/**
 * Queues a deployment for an environment.
 *
 * An in-flight deployment for the same environment is cancelled rather than queued
 * behind: deploying twice in a row means the second commit is the one wanted, and
 * building the first to completion spends money to produce something nobody will use.
 */
export async function queueDeployment(
  workspaceId: string,
  userId: string,
  environmentId: string,
  trigger: "manual" | "api",
): Promise<QueueResult> {
  return withScope({ workspaceId, userId }, async (tx) => {
    const [environment] = await tx<{ branch: string; rootDirectory: string }[]>`
      SELECT branch, root_directory FROM environments
      WHERE id = ${environmentId} AND deleted_at IS NULL
    `;

    if (environment === undefined) throw new ApiError("not_found");

    const superseded = await tx`
      UPDATE deployments
      SET status = 'cancelled',
          failure_reason = NULL,
          finished_at = coalesce(finished_at, now()),
          updated_at = now()
      WHERE environment_id = ${environmentId}
        AND status = ANY (${[...IN_FLIGHT]}::text[]::deployment_status[])
    `;

    const [queued] = await tx<{ id: string }[]>`
      INSERT INTO deployments
        (workspace_id, environment_id, trigger, source_branch, root_directory)
      VALUES (${workspaceId}, ${environmentId}, ${trigger}::deployment_trigger,
              ${environment.branch}, ${environment.rootDirectory})
      RETURNING id
    `;

    if (queued === undefined) throw new Error("deployment insert returned no row");

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "deployment.queued",
      subjectType: "Deployment",
      subjectId: queued.id,
      after: { environmentId, trigger, branch: environment.branch },
    });

    return { deploymentId: queued.id, superseded: superseded.count };
  });
}
