/**
 * Connecting a workspace to GitHub, and creating a project from a repository.
 */

import { createHmac, timingSafeEqual } from "node:crypto";
import { record } from "../audit.ts";
import { scopedTransaction, withScope } from "../db.ts";
import { env, githubConfig } from "../env.ts";
import { ApiError } from "../http/errors.ts";
import { slugCandidates } from "../auth/slug.ts";
import { headCommit, repositories, type GithubRepository } from "./api.ts";
import { forgetInstallation } from "./app.ts";

/**
 * Signs the workspace into the installation link's `state`.
 *
 * GitHub hands `state` back on the redirect, and without a signature anyone could
 * send a victim a link that attaches their own installation to someone else's
 * workspace. Signed with the platform's token key, so no extra secret to manage.
 */
function signState(workspaceId: string): string {
  const mac = createHmac("sha256", env().TOKEN_SIGNING_KEY)
    .update(`github-install:${workspaceId}`)
    .digest("base64url");

  return `${workspaceId}.${mac}`;
}

export function workspaceFromState(state: string): string | null {
  const separator = state.lastIndexOf(".");
  if (separator < 1) return null;

  const workspaceId = state.slice(0, separator);
  const presented = Buffer.from(state.slice(separator + 1), "base64url");
  const expected = Buffer.from(signState(workspaceId).slice(separator + 1), "base64url");

  if (presented.byteLength !== expected.byteLength) return null;
  return timingSafeEqual(presented, expected) ? workspaceId : null;
}

export function installUrl(workspaceId: string): string {
  const { appSlug } = githubConfig();
  const state = encodeURIComponent(signState(workspaceId));

  return `https://github.com/apps/${appSlug}/installations/new?state=${state}`;
}

export interface Installation {
  readonly id: string;
  readonly installationId: string;
  readonly accountLogin: string;
  readonly accountType: string;
  readonly suspendedAt: Date | null;
}

export async function installations(
  workspaceId: string,
  userId: string,
): Promise<Installation[]> {
  return withScope({ workspaceId, userId }, (tx) =>
    tx<Installation[]>`
      SELECT id, installation_id, account_login, account_type, suspended_at
      FROM github_installations
      WHERE workspace_id = ${workspaceId} AND removed_at IS NULL
      ORDER BY created_at
    `,
  );
}

/**
 * Records an installation after GitHub redirects back.
 *
 * Idempotent: GitHub sends the user here and also sends a webhook, and whichever
 * arrives first should be enough.
 */
export async function recordInstallation(
  workspaceId: string,
  userId: string,
  installationId: string,
  account: { login: string; type: string },
): Promise<void> {
  forgetInstallation(installationId);

  await withScope({ workspaceId, userId }, async (tx) => {
    await tx`
      INSERT INTO github_installations
        (workspace_id, installation_id, account_login, account_type, connected_by_user_id)
      VALUES (${workspaceId}, ${installationId}, ${account.login}, ${account.type}, ${userId})
      ON CONFLICT (workspace_id, installation_id) DO UPDATE SET
        account_login = excluded.account_login,
        account_type  = excluded.account_type,
        removed_at    = NULL,
        suspended_at  = NULL,
        updated_at    = now()
    `;

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "github.connected",
      subjectType: "GithubInstallation",
      after: { installationId, account: account.login },
    });
  });
}

/** Every repository the workspace's installations can see. */
export async function availableRepositories(
  workspaceId: string,
  userId: string,
): Promise<(GithubRepository & { installationId: string })[]> {
  const connected = await installations(workspaceId, userId);

  const found: (GithubRepository & { installationId: string })[] = [];
  for (const installation of connected) {
    if (installation.suspendedAt !== null) continue;

    for (const repository of await repositories(installation.installationId)) {
      found.push({ ...repository, installationId: installation.installationId });
    }
  }

  return found;
}

export interface ConnectedProject {
  readonly projectId: string;
  readonly projectSlug: string;
  readonly environmentId: string;
  readonly deploymentId: string;
}

/**
 * Creates a project, its production environment, and the first deployment.
 *
 * All three in one transaction. A project with no environment is not usable and a
 * half-connected repository is the kind of state somebody has to be talked through
 * deleting, so there is no path that produces one.
 */
export async function connectRepository(
  workspaceId: string,
  userId: string,
  input: {
    installationId: string;
    repositoryId: string;
    fullName: string;
    branch: string;
    rootDirectory: string;
    region: string;
  },
): Promise<ConnectedProject> {
  const name = input.fullName.split("/").pop() ?? input.fullName;

  // Read before the transaction: it is a network call to GitHub, and holding a
  // database transaction open across one is how a slow third party becomes a pile of
  // idle transactions.
  const head = await headCommit(input.installationId, input.fullName, input.branch).catch(
    () => ({ sha: "", message: "" }),
  );

  return scopedTransaction(async (tx, rescope) => {
    await rescope({ userId, workspaceId });

    const projectId = crypto.randomUUID();
    let projectSlug = "";

    for (const candidate of slugCandidates(name)) {
      const [created] = await tx<{ slug: string }[]>`
        INSERT INTO projects (id, workspace_id, name, slug)
        VALUES (${projectId}, ${workspaceId}, ${name}, ${candidate})
        ON CONFLICT (workspace_id, slug) WHERE deleted_at IS NULL DO NOTHING
        RETURNING slug
      `;
      if (created !== undefined) {
        projectSlug = created.slug;
        break;
      }
    }

    if (projectSlug === "") {
      throw new ApiError("conflict", { message: `Could not find a free name for ${name}.` });
    }

    await tx`
      INSERT INTO git_sources
        (project_id, workspace_id, provider, installation_id, repository_id,
         repository_full_name, default_branch)
      VALUES (${projectId}, ${workspaceId}, 'github', ${input.installationId},
              ${input.repositoryId}, ${input.fullName}, ${input.branch})
    `;

    const [environment] = await tx<{ id: string }[]>`
      INSERT INTO environments
        (project_id, workspace_id, name, kind, branch, root_directory, region)
      VALUES (${projectId}, ${workspaceId}, 'production', 'production',
              ${input.branch}, ${input.rootDirectory}, ${input.region})
      RETURNING id
    `;
    if (environment === undefined) throw new Error("environment insert returned no row");

    const [deployment] = await tx<{ id: string }[]>`
      INSERT INTO deployments
        (workspace_id, environment_id, trigger, source_branch, source_commit,
         source_message, root_directory)
      VALUES (${workspaceId}, ${environment.id}, 'manual', ${input.branch},
              ${head.sha}, ${head.message}, ${input.rootDirectory})
      RETURNING id
    `;
    if (deployment === undefined) throw new Error("deployment insert returned no row");

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "project.connected",
      subjectType: "Project",
      subjectId: projectId,
      after: { repository: input.fullName, branch: input.branch },
    });

    return {
      projectId,
      projectSlug,
      environmentId: environment.id,
      deploymentId: deployment.id,
    };
  });
}
