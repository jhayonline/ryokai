/**
 * Test fixtures for the database layer.
 *
 * Two connections, deliberately: `owner` seeds and cleans up, `app` is the role the
 * platform actually runs as. Every assertion about isolation is made through `app`,
 * because Postgres exempts a table's owner from its own policies — proving a policy
 * works while connected as the owner proves nothing at all.
 */

import postgres from "postgres";

const OWNER_URL =
  process.env["DATABASE_URL_OWNER"] ?? "postgresql://ryokai:ryokai@127.0.0.1:55432/ryokai";
const APP_URL =
  process.env["DATABASE_URL"] ?? "postgresql://ryokai_app:ryokai@127.0.0.1:55432/ryokai";

// Raw column names, not camelCased. These tests assert against catalogue views whose
// columns are named by Postgres, and silently renaming them would make an assertion
// read a field that is always undefined — which passes whenever the assertion is
// "this is empty".
export const owner = postgres(OWNER_URL, { onnotice: () => {} });
export const app = postgres(APP_URL, { onnotice: () => {} });

export interface SeededWorkspace {
  workspaceId: string;
  userId: string;
  projectId: string;
  environmentId: string;
}

let counter = 0;

/** Creates an isolated workspace with one user, one project and one environment. */
export async function seedWorkspace(label: string): Promise<SeededWorkspace> {
  counter += 1;
  const suffix = `${label}-${process.pid}-${counter}`;

  const [workspace] = await owner<{ id: string }[]>`
    INSERT INTO workspaces (name, slug) VALUES (${`WS ${suffix}`}, ${`ws-${suffix}`})
    RETURNING id
  `;
  const [user] = await owner<{ id: string }[]>`
    INSERT INTO users (email, name)
    VALUES (${`${suffix}@example.test`}, ${`User ${suffix}`})
    RETURNING id
  `;
  if (workspace === undefined || user === undefined) throw new Error("seed failed");

  await owner`
    INSERT INTO members (workspace_id, user_id, role, accepted_at)
    VALUES (${workspace.id}, ${user.id}, 'owner', now())
  `;
  await owner`
    INSERT INTO wallets (workspace_id) VALUES (${workspace.id})
  `;
  const [project] = await owner<{ id: string }[]>`
    INSERT INTO projects (workspace_id, name, slug)
    VALUES (${workspace.id}, ${`Project ${suffix}`}, ${`proj-${suffix}`})
    RETURNING id
  `;
  if (project === undefined) throw new Error("seed failed");

  const [environment] = await owner<{ id: string }[]>`
    INSERT INTO environments (project_id, workspace_id, name, kind, branch, region)
    VALUES (${project.id}, ${workspace.id}, 'production', 'production', 'main', 'accra-1')
    RETURNING id
  `;
  if (environment === undefined) throw new Error("seed failed");

  return {
    workspaceId: workspace.id,
    userId: user.id,
    projectId: project.id,
    environmentId: environment.id,
  };
}

export async function removeWorkspace(workspaceId: string): Promise<void> {
  // ON DELETE CASCADE handles members, wallets, projects and environments.
  const users = await owner<{ user_id: string }[]>`
    SELECT user_id FROM members WHERE workspace_id = ${workspaceId}
  `;
  await owner`DELETE FROM workspaces WHERE id = ${workspaceId}`;
  for (const { user_id } of users) {
    await owner`DELETE FROM users WHERE id = ${user_id}`;
  }
}

/**
 * Runs a callback with the session scope the API would establish for a request.
 *
 * Scope is set with `is_local = true`, so it lives for the transaction and not for
 * the pooled connection. A scope that outlived its transaction would leak one
 * request's workspace into the next request to reuse that connection.
 */
export async function asWorkspace<T>(
  scope: { workspaceId?: string | null; userId?: string | null },
  run: (tx: postgres.TransactionSql) => Promise<T>,
): Promise<T> {
  return app.begin(async (tx) => {
    await tx`SELECT set_config('ryokai.workspace_id', ${scope.workspaceId ?? ""}, true)`;
    await tx`SELECT set_config('ryokai.user_id', ${scope.userId ?? ""}, true)`;
    return run(tx);
  }) as Promise<T>;
}

export async function closeConnections(): Promise<void> {
  await Promise.all([owner.end(), app.end()]);
}
