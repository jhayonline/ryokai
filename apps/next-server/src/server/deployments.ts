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

export interface ProjectSummary {
  readonly id: string;
  readonly slug: string;
  readonly name: string;
  readonly repositoryFullName: string | null;
  readonly environmentId: string | null;
  readonly environmentName: string | null;
  readonly branch: string | null;
  readonly latestStatus: string | null;
  readonly latestFramework: string | null;
  readonly latestQueuedAt: Date | null;
  /** The production hostname, once the controller has routed one. */
  readonly hostname: string | null;
  /** The commit line of the most recent attempt, for the project list. */
  readonly latestMessage: string | null;
  readonly latestCommit: string | null;
  readonly latestFinishedAt: Date | null;
}

/**
 * The project list, with each one's production environment and latest deployment.
 *
 * One query rather than a list followed by a request per project: the dashboard's
 * first screen should not get slower as somebody adds projects.
 */
export async function listProjects(
  workspaceId: string,
  userId: string,
): Promise<ProjectSummary[]> {
  return withScope({ workspaceId, userId }, (tx) =>
    tx<ProjectSummary[]>`
      SELECT p.id, p.slug, p.name,
             gs.repository_full_name,
             e.id   AS environment_id,
             e.name AS environment_name,
             e.branch,
             nullif(e.hostname, '') AS hostname,
             latest.status::text    AS latest_status,
             latest.framework::text AS latest_framework,
             latest.queued_at       AS latest_queued_at,
             nullif(latest.source_message, '') AS latest_message,
             nullif(latest.source_commit, '')  AS latest_commit,
             latest.finished_at     AS latest_finished_at
      FROM projects p
      LEFT JOIN git_sources gs ON gs.project_id = p.id
      LEFT JOIN environments e
             ON e.project_id = p.id AND e.kind = 'production' AND e.deleted_at IS NULL
      LEFT JOIN LATERAL (
        SELECT d.status, d.framework, d.queued_at, d.finished_at,
               d.source_message, d.source_commit
        FROM deployments d
        WHERE d.environment_id = e.id
        ORDER BY d.queued_at DESC
        LIMIT 1
      ) AS latest ON true
      WHERE p.workspace_id = ${workspaceId} AND p.deleted_at IS NULL
      ORDER BY p.created_at DESC
    `,
  );
}

export interface DeploymentDetail extends DeploymentSummary {
  readonly rootDirectory: string;
  readonly artifactDigest: string | null;
  readonly repositoryFullName: string | null;
}

export async function deployment(
  workspaceId: string,
  userId: string,
  deploymentId: string,
): Promise<DeploymentDetail | null> {
  const [found] = await withScope({ workspaceId, userId }, (tx) =>
    tx<DeploymentDetail[]>`
      SELECT d.id, d.environment_id, e.name AS environment_name, p.slug AS project_slug,
             d.status::text, d.trigger::text, d.framework::text, d.builder::text,
             d.source_branch, d.source_commit, d.source_message, d.root_directory,
             d.failure_reason, d.queued_at, d.started_at, d.finished_at,
             a.image_digest AS artifact_digest,
             gs.repository_full_name
      FROM deployments d
      JOIN environments e ON e.id = d.environment_id
      JOIN projects     p ON p.id = e.project_id
      LEFT JOIN git_sources gs ON gs.project_id = p.id
      LEFT JOIN artifacts   a  ON a.id = d.artifact_id
      WHERE d.id = ${deploymentId} AND d.workspace_id = ${workspaceId}
    `,
  );

  return found ?? null;
}

export interface RevisionSummary {
  readonly id: string;
  readonly version: number;
  readonly createdAt: Date;
  readonly imageDigest: string;
  readonly sourceCommit: string;
  readonly active: boolean;
}

/** An environment's revisions, newest first, for choosing one to go back to. */
export async function listRevisions(
  workspaceId: string,
  userId: string,
  environmentId: string,
  limit = 20,
): Promise<RevisionSummary[]> {
  return withScope({ workspaceId, userId }, (tx) =>
    tx<RevisionSummary[]>`
      SELECT r.id, r.version, r.created_at,
             a.image_digest,
             coalesce(d.source_commit, '') AS source_commit,
             (e.active_revision_id = r.id) AS active
      FROM revisions r
      JOIN environments e ON e.id = r.environment_id
      JOIN artifacts    a ON a.id = r.artifact_id
      LEFT JOIN LATERAL (
        SELECT source_commit FROM deployments
        WHERE revision_id = r.id ORDER BY queued_at LIMIT 1
      ) AS d ON true
      WHERE r.environment_id = ${environmentId}
      ORDER BY r.version DESC
      LIMIT ${Math.min(Math.max(limit, 1), 100)}
    `,
  );
}

/**
 * Points an environment back at an earlier revision.
 *
 * No build runs: the revision already names an image, a configuration and a shape, so
 * going back to it is a single write. That is the whole reason revisions are immutable
 * and kept — a rollback during an incident must not depend on a builder being
 * available, or on a repository still containing the commit.
 *
 * A deployment row is created for it so the rollback appears in the history beside the
 * deploys, and the release step confirms it the same way it confirms any other.
 */
export async function rollBackTo(
  workspaceId: string,
  userId: string,
  environmentId: string,
  revisionId: string,
): Promise<{ deploymentId: string; version: number }> {
  return withScope({ workspaceId, userId }, async (tx) => {
    const [revision] = await tx<
      { version: number; artifactId: string; runtimeProfileId: string }[]
    >`
      SELECT version, artifact_id, runtime_profile_id
      FROM revisions
      WHERE id = ${revisionId} AND environment_id = ${environmentId}
    `;

    // Scoped to this environment, so a revision id from somewhere else cannot be
    // promoted into it even by someone who knows the id.
    if (revision === undefined) throw new ApiError("not_found");

    const [environment] = await tx<{ branch: string; activeRevisionId: string | null }[]>`
      SELECT branch, active_revision_id FROM environments
      WHERE id = ${environmentId} AND deleted_at IS NULL
    `;
    if (environment === undefined) throw new ApiError("not_found");

    if (environment.activeRevisionId === revisionId) {
      throw new ApiError("conflict", { message: "That revision is already serving." });
    }

    // Anything mid-flight is cancelled: it was heading somewhere the person has just
    // decided against.
    await tx`
      UPDATE deployments
      SET status = 'cancelled', finished_at = coalesce(finished_at, now()), updated_at = now()
      WHERE environment_id = ${environmentId}
        AND status = ANY (${[...IN_FLIGHT]}::text[]::deployment_status[])
    `;

    const [deployment] = await tx<{ id: string }[]>`
      INSERT INTO deployments
        (workspace_id, environment_id, trigger, status, source_branch,
         artifact_id, runtime_profile_id, revision_id, started_at)
      VALUES (${workspaceId}, ${environmentId}, 'rollback', 'releasing',
              ${environment.branch}, ${revision.artifactId}, ${revision.runtimeProfileId},
              ${revisionId}, now())
      RETURNING id
    `;
    if (deployment === undefined) throw new Error("deployment insert returned no row");

    await tx`
      UPDATE environments
      SET active_revision_id = ${revisionId}, status = 'deploying', updated_at = now()
      WHERE id = ${environmentId}
    `;

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "environment.rolled_back",
      subjectType: "Environment",
      subjectId: environmentId,
      before: { revisionId: environment.activeRevisionId },
      after: { revisionId, version: revision.version },
    });

    return { deploymentId: deployment.id, version: revision.version };
  });
}

export interface ProjectDetail {
  readonly projectId: string;
  readonly projectSlug: string;
  readonly projectName: string;
  readonly repositoryFullName: string | null;
  readonly environmentId: string;
  readonly environmentName: string;
  readonly branch: string;
  readonly rootDirectory: string;
  readonly region: string;
  readonly hostname: string;
  readonly environmentStatus: string;
  readonly activeRevisionVersion: number | null;
}

export async function projectDetail(
  workspaceId: string,
  userId: string,
  projectSlug: string,
): Promise<ProjectDetail | null> {
  const [found] = await withScope({ workspaceId, userId }, (tx) =>
    tx<ProjectDetail[]>`
      SELECT p.id   AS project_id,
             p.slug AS project_slug,
             p.name AS project_name,
             gs.repository_full_name,
             e.id   AS environment_id,
             e.name AS environment_name,
             e.branch, e.root_directory, e.region, e.hostname,
             e.status::text AS environment_status,
             (SELECT version FROM revisions WHERE id = e.active_revision_id)
               AS active_revision_version
      FROM projects p
      LEFT JOIN git_sources gs ON gs.project_id = p.id
      JOIN environments e
        ON e.project_id = p.id AND e.kind = 'production' AND e.deleted_at IS NULL
      WHERE p.workspace_id = ${workspaceId}
        AND p.slug = ${projectSlug}
        AND p.deleted_at IS NULL
    `,
  );

  return found ?? null;
}
