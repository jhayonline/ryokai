/**
 * Tenant isolation.
 *
 * These tests exist because the application scoping its own queries is not a
 * boundary — it is a convention, and conventions are one forgotten WHERE clause away
 * from a cross-tenant data leak. Everything here is asserted through the `ryokai_app`
 * role, which is what the platform actually connects as.
 */

import { afterAll, beforeAll, describe, expect, test } from "bun:test";
import {
  app,
  asWorkspace,
  closeConnections,
  owner,
  removeWorkspace,
  seedWorkspace,
  type SeededWorkspace,
} from "./helpers.ts";

let alpha: SeededWorkspace;
let beta: SeededWorkspace;
let claimedHostname: string;

beforeAll(async () => {
  alpha = await seedWorkspace("alpha");
  beta = await seedWorkspace("beta");
  claimedHostname = `claim-${alpha.workspaceId}.example.com`;
});

afterAll(async () => {
  await removeWorkspace(alpha.workspaceId);
  await removeWorkspace(beta.workspaceId);
  await closeConnections();
});

describe("the application role", () => {
  test("cannot bypass row-level security", async () => {
    const [role] = await owner<{ rolbypassrls: boolean; rolsuper: boolean }[]>`
      SELECT rolbypassrls, rolsuper FROM pg_roles WHERE rolname = 'ryokai_app'
    `;

    expect(role?.rolbypassrls).toBe(false);
    expect(role?.rolsuper).toBe(false);
  });

  test("owns no tables, so no policy exempts it", async () => {
    const owned = await owner<{ tablename: string }[]>`
      SELECT tablename FROM pg_tables
      WHERE schemaname = 'public' AND tableowner = 'ryokai_app'
    `;

    expect(owned).toHaveLength(0);
  });
});

describe("the controller role", () => {
  // The two roles exist to be different. If a future grant blurs them — the
  // application gaining BYPASSRLS, or the controller gaining the ability to destroy a
  // rollback target — this is where it surfaces.
  test("can read across workspaces, which the application role cannot", async () => {
    const [role] = await owner<{ rolbypassrls: boolean; rolsuper: boolean }[]>`
      SELECT rolbypassrls, rolsuper FROM pg_roles WHERE rolname = 'ryokai_conductor'
    `;

    expect(role?.rolbypassrls).toBe(true);
    expect(role?.rolsuper).toBe(false);
  });

  test("cannot delete a revision or an artifact", async () => {
    // A controller that can drop a revision is a controller that can lose the
    // rollback target an incident depends on.
    const grants = await owner<{ table_name: string }[]>`
      SELECT table_name
      FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_conductor'
        AND table_name IN ('revisions', 'artifacts', 'secret_bundles', 'environments')
        AND privilege_type = 'DELETE'
    `;

    expect(grants.map((grant) => grant.table_name)).toEqual([]);
  });

  test("cannot write a customer's revisions or secrets", async () => {
    const writes = await owner<{ table_name: string }[]>`
      SELECT table_name
      FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_conductor'
        AND table_name IN ('revisions', 'artifacts', 'secret_bundles')
        AND privilege_type IN ('INSERT', 'UPDATE')
    `;

    expect(writes.map((write) => write.table_name)).toEqual([]);
  });
});

describe("the build worker role", () => {
  test("creates artifacts but cannot write a revision", async () => {
    const grants = await owner<{ table_name: string }[]>`
      SELECT DISTINCT table_name
      FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_forge'
        AND privilege_type IN ('INSERT', 'UPDATE', 'DELETE')
      ORDER BY table_name
    `;

    const writable = new Set(grants.map((grant) => grant.table_name));
    // Guards the assertions below: an empty set would satisfy every "cannot write"
    // check for the wrong reason.
    expect(writable.size).toBeGreaterThan(0);

    // Its output is an artifact, and an artifact is inert until a revision points at
    // it. A builder that can write a revision can put an unbuilt image in production.
    expect(writable.has("artifacts")).toBe(true);
    expect(writable.has("revisions")).toBe(false);
    expect(writable.has("secret_bundles")).toBe(false);
    expect(writable.has("wallets")).toBe(false);
    expect(writable.has("members")).toBe(false);
  });

  test("holds no DELETE anywhere", async () => {
    const deletes = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_forge' AND privilege_type = 'DELETE'
    `;

    expect(deletes.map((row) => row.table_name)).toEqual([]);
  });

  test("cannot read a customer's secrets", async () => {
    const reads = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_forge'
        AND privilege_type = 'SELECT'
        AND table_name IN ('secret_bundles', 'user_credentials', 'wallets')
    `;

    expect(reads.map((row) => row.table_name)).toEqual([]);
  });
});

describe("the release role", () => {
  test("creates revisions but never changes or removes one", async () => {
    // A revision is immutable, and the rollback target of an incident three months
    // from now depends on it staying that way.
    const grants = await owner<{ privilege_type: string }[]>`
      SELECT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_releaser' AND table_name = 'revisions'
      ORDER BY privilege_type
    `;

    expect(grants.map((grant) => grant.privilege_type)).toEqual(["INSERT", "SELECT"]);
  });

  test("can point an environment at a revision and nothing else", async () => {
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.role_column_grants
      WHERE grantee = 'ryokai_releaser'
        AND table_name = 'environments'
        AND privilege_type = 'UPDATE'
      ORDER BY column_name
    `;

    // Column-scoped on purpose: it cannot rename an environment, move its region or
    // change the branch it deploys.
    expect(columns.map((column) => column.column_name)).toEqual([
      "active_revision_id",
      "status",
      "updated_at",
    ]);
  });

  test("cannot create an artifact or write a secret", async () => {
    const writes = await owner<{ table_name: string }[]>`
      SELECT DISTINCT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_releaser'
        AND privilege_type IN ('INSERT', 'UPDATE', 'DELETE')
        AND table_name IN ('artifacts', 'secret_bundles', 'wallets', 'members')
    `;

    expect(writes.map((write) => write.table_name)).toEqual([]);
  });

  test("holds no DELETE anywhere", async () => {
    const deletes = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_releaser' AND privilege_type = 'DELETE'
    `;

    expect(deletes.map((row) => row.table_name)).toEqual([]);
  });
});

describe("the log service role", () => {
  test("is read-only", async () => {
    // The process most exposed to the public internet, holding long-lived
    // connections. It should not be able to change anything at all.
    const writes = await owner<{ privilege_type: string }[]>`
      SELECT DISTINCT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_relay' AND privilege_type <> 'SELECT'
    `;

    expect(writes.map((write) => write.privilege_type)).toEqual([]);
  });

  test("cannot read secrets, credentials or money", async () => {
    const reads = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_relay'
        AND table_name IN ('secret_bundles', 'user_credentials', 'wallets',
                           'members', 'users', 'audit_log_entries')
    `;

    expect(reads.map((read) => read.table_name)).toEqual([]);
  });
});

describe("the metering role", () => {
  test("can append a tick and never rewrite one", async () => {
    // The property the whole billing path rests on. A metering process that can edit
    // its own history produces numbers nobody can defend in a dispute, so UPDATE and
    // DELETE are withheld rather than merely unused.
    const grants = await owner<{ privilege_type: string }[]>`
      SELECT DISTINCT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_meter' AND table_name = 'usage_ticks'
    `;

    expect(grants.map((grant) => grant.privilege_type).sort()).toEqual(["INSERT", "SELECT"]);
  });

  test("holds no UPDATE or DELETE anywhere", async () => {
    const writes = await owner<{ table_name: string; privilege_type: string }[]>`
      SELECT table_name, privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_meter' AND privilege_type IN ('UPDATE', 'DELETE')
    `;

    expect(writes).toEqual([]);
  });

  test("cannot read secrets, credentials or money", async () => {
    // It counts minutes. None of these is needed to count a minute, and a billing
    // process is a poor place to keep a credential it has no use for.
    const reads = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_meter'
        AND table_name IN ('secret_bundles', 'user_credentials', 'wallets',
                           'github_installations', 'audit_log_entries')
    `;

    expect(reads.map((read) => read.table_name)).toEqual([]);
  });

  test("can reach a process size from a replica", async () => {
    // The chain it has to walk to price a minute. A missing grant anywhere along it
    // means every tick silently falls back to no rate, which looks like an idle
    // platform rather than a broken one.
    const needed = ["replicas", "revisions", "runtime_profiles", "process_specs"];

    const granted = await owner<{ table_name: string }[]>`
      SELECT DISTINCT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_meter' AND privilege_type = 'SELECT'
        AND table_name = ANY (${needed})
    `;

    expect(granted.map((row) => row.table_name).sort()).toEqual([...needed].sort());
  });
});

describe("the application role and usage", () => {
  test("reads ticks but cannot write one", async () => {
    // A customer sees what they used. Nothing that serves a request can write a
    // billing record, so a compromised web tier cannot invent usage or erase it.
    const grants = await owner<{ privilege_type: string }[]>`
      SELECT DISTINCT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_app' AND table_name = 'usage_ticks'
    `;

    expect(grants.map((grant) => grant.privilege_type)).toEqual(["SELECT"]);
  });
});

describe("the treasury role", () => {
  test("appends to the ledger and can never edit it", async () => {
    // The ledger is the authority a balance is reconciled against. An authority its
    // own writer can rewrite is not one.
    const grants = await owner<{ privilege_type: string }[]>`
      SELECT DISTINCT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_treasury' AND table_name = 'ledger_entries'
    `;

    expect(grants.map((grant) => grant.privilege_type).sort()).toEqual(["INSERT", "SELECT"]);
  });

  test("cannot delete anything at all", async () => {
    const deletes = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_treasury' AND privilege_type = 'DELETE'
    `;

    expect(deletes).toEqual([]);
  });

  test("can stop an environment and nothing else about it", async () => {
    // Suspension retains every byte. A treasury that could clear an active revision
    // or soft-delete an environment could turn a missed payment into data loss.
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.column_privileges
      WHERE grantee = 'ryokai_treasury' AND table_name = 'environments'
        AND privilege_type = 'UPDATE'
    `;

    expect(columns.map((column) => column.column_name).sort()).toEqual([
      "status",
      "updated_at",
    ]);
  });

  test("cannot move a wallet's own configuration", async () => {
    // It owns the balance and the cursors. The threshold is the customer's.
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.column_privileges
      WHERE grantee = 'ryokai_treasury' AND table_name = 'wallets'
        AND privilege_type = 'UPDATE'
    `;

    const granted = columns.map((column) => column.column_name);
    expect(granted).not.toContain("low_balance_threshold_pesewas");
    expect(granted).not.toContain("currency");
    expect(granted).toContain("balance_pesewas");
  });

  test("can read a payment and cannot invent one", async () => {
    // Creating a pending attempt belongs to the web tier, downstream of a person.
    // The treasury only settles what a verified webhook confirmed — but it does have
    // to be able to see it, which the first version of this grant forgot.
    const table = await owner<{ privilege_type: string }[]>`
      SELECT DISTINCT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_treasury' AND table_name = 'top_ups'
    `;

    expect(table.map((grant) => grant.privilege_type)).toEqual(["SELECT"]);

    // The UPDATE is column-scoped, so it appears here rather than above.
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.column_privileges
      WHERE grantee = 'ryokai_treasury' AND table_name = 'top_ups'
        AND privilege_type = 'UPDATE'
    `;

    expect(columns.map((column) => column.column_name)).toContain("status");
    expect(columns.map((column) => column.column_name)).not.toContain("amount_pesewas");
  });

  test("cannot read secrets or credentials", async () => {
    const reads = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_treasury'
        AND table_name IN ('secret_bundles', 'user_credentials', 'github_installations')
    `;

    expect(reads.map((read) => read.table_name)).toEqual([]);
  });
});

describe("the application role and money", () => {
  test("reads the ledger and cannot write it", async () => {
    // A compromised web tier must not be able to mint a balance.
    const grants = await owner<{ privilege_type: string }[]>`
      SELECT DISTINCT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_app' AND table_name = 'ledger_entries'
    `;

    expect(grants.map((grant) => grant.privilege_type)).toEqual(["SELECT"]);
  });

  test("can change the alert threshold and not the balance", async () => {
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.column_privileges
      WHERE grantee = 'ryokai_app' AND table_name = 'wallets'
        AND privilege_type = 'UPDATE'
    `;

    expect(columns.map((column) => column.column_name).sort()).toEqual([
      "low_balance_threshold_pesewas",
      "updated_at",
    ]);
  });

  test("can start a payment and cannot settle one", async () => {
    // Status is the provider's word, relayed through a verified webhook. A web tier
    // that could set it to succeeded would be a free-money endpoint.
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.column_privileges
      WHERE grantee = 'ryokai_app' AND table_name = 'top_ups'
        AND privilege_type = 'UPDATE'
    `;

    const granted = columns.map((column) => column.column_name);
    expect(granted).not.toContain("status");
    expect(granted).not.toContain("amount_pesewas");
    expect(granted).not.toContain("settled_at");
  });
});

describe("every tenant table", () => {
  test("has row-level security enabled and at least one policy", async () => {
    // Every table added by a later migration belongs here too. A tenant table with
    // row-level security switched off is indistinguishable from one with it on until
    // somebody reads another workspace's rows.
    const tables = [
      "workspaces",
      "members",
      "wallets",
      "projects",
      "git_sources",
      "environments",
      "audit_log_entries",
      "artifacts",
      "runtime_profiles",
      "process_specs",
      "secret_bundles",
      "revisions",
      "replicas",
      "github_installations",
      "deployments",
      "deployment_log_lines",
      "usage_ticks",
      "top_ups",
      "ledger_entries",
      "budget_rules",
    ];

    const state = await owner<{ relname: string; relrowsecurity: boolean; policies: number }[]>`
      SELECT c.relname,
             c.relrowsecurity,
             (SELECT count(*) FROM pg_policy p WHERE p.polrelid = c.oid)::int AS policies
      FROM pg_class c
      JOIN pg_namespace n ON n.oid = c.relnamespace
      WHERE n.nspname = 'public' AND c.relname = ANY (${tables})
    `;

    expect(state).toHaveLength(tables.length);
    for (const row of state) {
      expect(row.relrowsecurity).toBe(true);
      expect(row.policies).toBeGreaterThan(0);
    }
  });
});

describe("an unscoped request", () => {
  test("reads no projects at all", async () => {
    const rows = await asWorkspace({}, (tx) => tx`SELECT id FROM projects`);
    expect(rows).toHaveLength(0);
  });

  test("reads no environments, wallets or audit entries", async () => {
    const [projects, environments, wallets, audit] = await asWorkspace({}, async (tx) => [
      await tx`SELECT id FROM projects`,
      await tx`SELECT id FROM environments`,
      await tx`SELECT id FROM wallets`,
      await tx`SELECT id FROM audit_log_entries`,
    ]);

    expect(projects).toHaveLength(0);
    expect(environments).toHaveLength(0);
    expect(wallets).toHaveLength(0);
    expect(audit).toHaveLength(0);
  });
});

describe("a request scoped to one workspace", () => {
  test("sees only its own projects", async () => {
    const rows = await asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx<{ id: string; workspace_id: string }[]>`SELECT id, workspace_id FROM projects`,
    );

    expect(rows).toHaveLength(1);
    expect(rows[0]?.id).toBe(alpha.projectId);
  });

  test("cannot read another workspace's project even by its exact id", async () => {
    const rows = await asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`SELECT id FROM projects WHERE id = ${beta.projectId}`,
    );

    expect(rows).toHaveLength(0);
  });

  test("cannot read another workspace's environment, wallet or audit log", async () => {
    const [environments, wallets, audit] = await asWorkspace(
      { workspaceId: alpha.workspaceId },
      async (tx) => [
        await tx`SELECT id FROM environments WHERE id = ${beta.environmentId}`,
        await tx`SELECT id FROM wallets WHERE workspace_id = ${beta.workspaceId}`,
        await tx`SELECT id FROM audit_log_entries WHERE workspace_id = ${beta.workspaceId}`,
      ],
    );

    expect(environments).toHaveLength(0);
    expect(wallets).toHaveLength(0);
    expect(audit).toHaveLength(0);
  });

  test("cannot write a row belonging to another workspace", async () => {
    const attempt = asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`
        INSERT INTO projects (workspace_id, name, slug)
        VALUES (${beta.workspaceId}, 'Smuggled', 'smuggled')
      `,
    );

    await expect(attempt).rejects.toThrow(/row-level security/i);
  });

  test("cannot update another workspace's row", async () => {
    const result = await asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`UPDATE projects SET name = 'Renamed' WHERE id = ${beta.projectId}`,
    );

    expect(result.count).toBe(0);

    const [untouched] = await owner<{ name: string }[]>`
      SELECT name FROM projects WHERE id = ${beta.projectId}
    `;
    expect(untouched?.name).not.toBe("Renamed");
  });

  test("cannot delete another workspace's row", async () => {
    const result = await asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`DELETE FROM projects WHERE id = ${beta.projectId}`,
    );

    expect(result.count).toBe(0);

    const stillThere = await owner`SELECT id FROM projects WHERE id = ${beta.projectId}`;
    expect(stillThere).toHaveLength(1);
  });
});

describe("a user without a workspace scope", () => {
  test("can list the workspaces they belong to, and only those", async () => {
    const rows = await asWorkspace({ userId: alpha.userId }, (tx) =>
      tx<{ id: string }[]>`SELECT id FROM workspaces`,
    );

    expect(rows).toHaveLength(1);
    expect(rows[0]?.id).toBe(alpha.workspaceId);
  });

  test("can list their own memberships, and only those", async () => {
    const rows = await asWorkspace({ userId: alpha.userId }, (tx) =>
      tx<{ workspace_id: string }[]>`SELECT workspace_id FROM members`,
    );

    expect(rows).toHaveLength(1);
    expect(rows[0]?.workspace_id).toBe(alpha.workspaceId);
  });

  test("cannot see another user's memberships", async () => {
    const rows = await asWorkspace({ userId: alpha.userId }, (tx) =>
      tx`SELECT id FROM members WHERE user_id = ${beta.userId}`,
    );

    expect(rows).toHaveLength(0);
  });
});

describe("the audit log", () => {
  test("accepts appends within scope", async () => {
    const rows = await asWorkspace({ workspaceId: alpha.workspaceId }, async (tx) => {
      await tx`
        INSERT INTO audit_log_entries (workspace_id, actor_user_id, action, subject_type, subject_id)
        VALUES (${alpha.workspaceId}, ${alpha.userId}, 'project.created', 'Project', ${alpha.projectId})
      `;
      return tx<{ action: string }[]>`SELECT action FROM audit_log_entries`;
    });

    expect(rows).toHaveLength(1);
    expect(rows[0]?.action).toBe("project.created");
  });

  test("refuses an update, even in scope", async () => {
    const attempt = asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`UPDATE audit_log_entries SET action = 'project.deleted' WHERE workspace_id = ${alpha.workspaceId}`,
    );

    await expect(attempt).rejects.toThrow(/permission denied/i);
  });

  test("refuses a delete, even in scope", async () => {
    const attempt = asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`DELETE FROM audit_log_entries WHERE workspace_id = ${alpha.workspaceId}`,
    );

    await expect(attempt).rejects.toThrow(/permission denied/i);
  });
});

describe("the warden role", () => {
  test("can change an environment's sleep and nothing else about it", async () => {
    // The warden decides what sleeps. It must not be able to repoint an environment
    // at a different revision or soft-delete one: a component that observes and
    // records should not be able to change what is running.
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.column_privileges
      WHERE grantee = 'ryokai_warden' AND table_name = 'environments'
        AND privilege_type = 'UPDATE'
    `;

    expect(columns.map((column) => column.column_name).sort()).toEqual([
      "sleep_blocker",
      "status",
      "updated_at",
    ]);
  });

  test("records sleeps and never erases one", async () => {
    // Sleep windows are the evidence behind every published cold-start figure. A
    // writer that could delete them could delete the slow ones.
    const grants = await owner<{ privilege_type: string }[]>`
      SELECT DISTINCT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_warden' AND table_name = 'sleep_windows'
    `;

    expect(grants.map((grant) => grant.privilege_type).sort()).toEqual([
      "INSERT",
      "SELECT",
      "UPDATE",
    ]);
  });

  test("deletes only the published figures, which belong to nobody", async () => {
    // It replaces that table wholesale every pass. Everywhere else a delete would be
    // a customer losing something.
    const deletes = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_warden' AND privilege_type = 'DELETE'
    `;

    expect(deletes.map((row) => row.table_name)).toEqual(["wake_latency_stats"]);
  });

  test("cannot read secrets, credentials or money", async () => {
    // It needs pods, process specs and its own windows. Nothing it does involves a
    // customer's environment variables or their balance.
    const reachable = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_warden'
        AND table_name IN ('secret_bundles', 'wallets', 'ledger_entries',
                           'credentials', 'top_ups')
    `;

    expect(reachable).toEqual([]);
  });

  test("publishes figures that carry no tenant", async () => {
    // The one table read outside row-level security. It is safe to publish precisely
    // because there is nothing in it belonging to anybody, and a workspace column
    // appearing here later would make that quietly untrue.
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.columns
      WHERE table_name = 'wake_latency_stats'
    `;

    const names = columns.map((column) => column.column_name);
    expect(names).not.toContain("workspace_id");
    expect(names).not.toContain("environment_id");
  });
});

describe("the steward role", () => {
  test("cannot create or remove a datastore", async () => {
    // It provisions databases customers asked for. One nobody asked for should not be
    // able to appear, and a row should not be able to vanish while the data it names
    // is still sitting in object storage.
    //
    // Asserted against table-level grants on purpose: its UPDATE is column-level and
    // shows up in `column_privileges` instead, so an empty result for everything but
    // SELECT here says it holds no blanket write at all.
    const grants = await owner<{ privilege_type: string }[]>`
      SELECT DISTINCT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_steward' AND table_name = 'datastores'
    `;

    expect(grants.map((grant) => grant.privilege_type).sort()).toEqual(["SELECT"]);
  });

  test("cannot rename a datastore", async () => {
    // The name is the variable an application reads its connection string from, so a
    // steward that could change it could quietly disconnect a running application.
    // Nor the size or the retention: those are what the customer bought.
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.column_privileges
      WHERE grantee = 'ryokai_steward' AND table_name = 'datastores'
        AND privilege_type = 'UPDATE'
    `;

    const names = columns.map((column) => column.column_name);

    expect(names).not.toContain("name");
    expect(names).not.toContain("size");
    expect(names).not.toContain("retention_days");
    expect(names).toContain("status");
    expect(names).toContain("cluster_name");
  });

  test("deletes only expired backups", async () => {
    // The one place it may delete. Everywhere else a delete is a customer losing
    // something, and the datastore row in particular is the only record that what is
    // sitting in object storage belongs to somebody.
    const deletes = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_steward' AND privilege_type = 'DELETE'
    `;

    expect(deletes.map((row) => row.table_name)).toEqual(["datastore_backups"]);
  });

  test("cannot read secrets, credentials or money", async () => {
    // It holds superuser on the cluster storing every customer's data, which is
    // exactly why it holds almost nothing here.
    const reachable = await owner<{ table_name: string }[]>`
      SELECT table_name FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_steward'
        AND table_name IN ('secret_bundles', 'wallets', 'ledger_entries',
                           'credentials', 'top_ups', 'usage_ticks')
    `;

    expect(reachable).toEqual([]);
  });
});

describe("the application role and datastores", () => {
  test("can ask for one and cannot declare it ready", async () => {
    // `available` is what makes the controller inject a connection string. A web tier
    // that could write it could point an environment at a database that was never
    // created, and the first symptom would be an application that will not start.
    const requested = asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`
        INSERT INTO datastores (workspace_id, environment_id, engine, name)
        VALUES (${alpha.workspaceId}, ${alpha.environmentId}, 'postgres', 'probe')
        RETURNING id
      `,
    );

    await expect(requested).resolves.toHaveLength(1);

    const declared = asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`UPDATE datastores SET status = 'available' WHERE name = 'probe'`,
    );

    await expect(declared).rejects.toThrow(/row-level security/i);
  });

  test("cannot say where a database lives", async () => {
    // A cluster name the dashboard can write is a cluster the dashboard can point at,
    // and the one it would point at is somebody else's.
    const attempt = asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`UPDATE datastores SET cluster_name = 'elsewhere' WHERE name = 'probe'`,
    );

    await expect(attempt).rejects.toThrow(/permission denied/i);
  });

  test("cannot write its own backup records", async () => {
    // A customer reads their backups. A customer who could write one could claim a
    // restore point that does not exist, and find out at the worst moment.
    const attempt = asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`
        INSERT INTO datastore_backups
          (workspace_id, datastore_id, kind, object_key, expires_at)
        SELECT ${alpha.workspaceId}, id, 'manual', 'invented', now() + interval '1 day'
        FROM datastores WHERE name = 'probe'
      `,
    );

    await expect(attempt).rejects.toThrow(/permission denied/i);
  });

  test("cannot see another workspace's datastores", async () => {
    const seen = await asWorkspace({ workspaceId: beta.workspaceId }, (tx) =>
      tx`SELECT id FROM datastores WHERE name = 'probe'`,
    );

    expect(seen).toEqual([]);
  });
});

describe("the application role and custom domains", () => {
  test("can claim a name and cannot declare it proved", async () => {
    // Verification is something the platform observes about the world. A dashboard
    // that could assert it could make the controller serve a name nobody proved they
    // own, which is a hostname takeover rather than a bug.
    const claimed = asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`
        INSERT INTO hostnames (workspace_id, environment_id, hostname, verification_token)
        VALUES (${alpha.workspaceId}, ${alpha.environmentId}, ${claimedHostname}, 'tok')
        RETURNING id
      `,
    );

    await expect(claimed).resolves.toHaveLength(1);

    const declared = asWorkspace({ workspaceId: alpha.workspaceId }, (tx) =>
      tx`UPDATE hostnames SET verification = 'verified' WHERE hostname = ${claimedHostname}`,
    );

    await expect(declared).rejects.toThrow(/row-level security/i);
  });

  test("cannot claim a name another workspace holds", async () => {
    // The unique index is global, not per workspace. Two environments cannot serve
    // one name, and the first to prove ownership keeps it.
    const attempt = asWorkspace({ workspaceId: beta.workspaceId }, (tx) =>
      tx`
        INSERT INTO hostnames (workspace_id, environment_id, hostname, verification_token)
        VALUES (${beta.workspaceId}, ${beta.environmentId}, ${claimedHostname}, 'tok2')
      `,
    );

    await expect(attempt).rejects.toThrow(/duplicate key|unique/i);
  });

  test("cannot see another workspace's claims", async () => {
    const seen = await asWorkspace({ workspaceId: beta.workspaceId }, (tx) =>
      tx`SELECT id FROM hostnames WHERE hostname = ${claimedHostname}`,
    );

    expect(seen).toEqual([]);
  });

  test("a certificate can never precede proof", async () => {
    // Checked as the owner, because this one is a constraint rather than a policy:
    // it holds for every role including the ones that bypass row-level security.
    const attempt = (async () => owner`
      UPDATE hostnames SET certificate = 'issued' WHERE hostname = ${claimedHostname}
    `)();

    await expect(attempt).rejects.toThrow(/certificate_follows_verification/i);
  });
});

describe("the controller role and custom domains", () => {
  test("records what it observed and nothing the customer chose", async () => {
    // It may say whether the record was there, when it last looked and how the
    // certificate is getting on. It may not write the hostname, the token or which
    // name is canonical — a controller that could would be able to point somebody's
    // domain somewhere they never asked for.
    const columns = await owner<{ column_name: string }[]>`
      SELECT column_name FROM information_schema.column_privileges
      WHERE grantee = 'ryokai_conductor' AND table_name = 'hostnames'
        AND privilege_type = 'UPDATE'
    `;

    const names = columns.map((column) => column.column_name).sort();

    expect(names).toEqual([
      "certificate",
      "failure_reason",
      "last_checked_at",
      "updated_at",
      "verification",
      "verified_at",
    ]);
  });

  test("cannot create or remove a claim", async () => {
    // A domain nobody claimed should not be able to appear, and a claim should not
    // vanish because a reconcile pass went wrong — that row is what holds the name
    // against every other workspace.
    const grants = await owner<{ privilege_type: string }[]>`
      SELECT DISTINCT privilege_type FROM information_schema.role_table_grants
      WHERE grantee = 'ryokai_conductor' AND table_name = 'hostnames'
    `;

    expect(grants.map((grant) => grant.privilege_type).sort()).toEqual(["SELECT"]);
  });
});

describe("scope leakage", () => {
  test("does not survive the transaction that set it", async () => {
    await asWorkspace({ workspaceId: alpha.workspaceId }, (tx) => tx`SELECT 1`);

    // A pooled connection is reused. If scope were set at session level rather than
    // transaction level, this next unscoped read would inherit the previous one's
    // workspace — one request quietly serving another's data.
    const rows = await app`SELECT current_workspace_id() AS scope`;
    expect(rows[0]?.["scope"]).toBeNull();
  });
});
