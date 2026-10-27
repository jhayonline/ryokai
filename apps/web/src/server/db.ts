/**
 * The database client, and the only sanctioned way to read tenant data.
 *
 * Every tenant table is under a row-level security policy that compares against
 * session variables which read as NULL when unset. That makes `withScope` the gate:
 * a query run outside it sees no tenant rows at all, so forgetting to scope a request
 * produces an obviously empty result rather than a cross-tenant leak.
 */

import postgres from "postgres";
import { env } from "./env.ts";

export type Sql = postgres.Sql;
export type Tx = postgres.TransactionSql;

let client: Sql | null = null;

function connection(): Sql {
  if (client !== null) return client;

  client = postgres(env().DATABASE_URL, {
    // The application role holds NOBYPASSRLS and owns nothing, so policies apply to
    // every statement it runs. Nothing here should ever connect as the owner.
    max: 10,
    idle_timeout: 30,
    connect_timeout: 10,
    onnotice: () => {},
    transform: postgres.camel,
  });

  return client;
}

export interface Scope {
  /** The workspace this request acts for. */
  readonly workspaceId?: string | undefined;
  /** The authenticated user. */
  readonly userId?: string | undefined;
}

/**
 * Runs a callback inside a transaction carrying the request's tenant scope.
 *
 * Scope is set with `is_local = true` so it lives for the transaction and not for the
 * pooled connection. Session-level scope would leak one request's workspace into the
 * next request that reuses the connection — the exact bug row-level security exists
 * to prevent, reintroduced by the mechanism meant to enforce it.
 */
export async function withScope<T>(scope: Scope, run: (tx: Tx) => Promise<T>): Promise<T> {
  return connection().begin(async (tx) => {
    await tx`SELECT set_config('ryokai.workspace_id', ${scope.workspaceId ?? ""}, true)`;
    await tx`SELECT set_config('ryokai.user_id', ${scope.userId ?? ""}, true)`;
    return run(tx);
  }) as Promise<T>;
}

/**
 * Runs a callback in a transaction whose scope can change part-way through.
 *
 * Signing up needs this: the user does not exist until it is inserted, the workspace
 * cannot be created until a user scope exists, and the membership cannot be created
 * until a workspace scope exists. Three states, one transaction, so a failure at any
 * point leaves no half-built account behind.
 */
export async function scopedTransaction<T>(
  run: (tx: Tx, rescope: (scope: Scope) => Promise<void>) => Promise<T>,
): Promise<T> {
  return connection().begin(async (tx) => {
    const rescope = async (scope: Scope): Promise<void> => {
      await tx`SELECT set_config('ryokai.workspace_id', ${scope.workspaceId ?? ""}, true)`;
      await tx`SELECT set_config('ryokai.user_id', ${scope.userId ?? ""}, true)`;
    };

    await rescope({});
    return run(tx, rescope);
  }) as Promise<T>;
}

/**
 * For the few queries that legitimately precede any tenant scope: finding a user by
 * email at sign-in, redeeming a verification token, rotating a refresh token. Those
 * tables are identity and credentials, not tenant data, and are not under a policy.
 *
 * Reaching for this to read a tenant table will silently return nothing. That is the
 * design, not a limitation.
 */
export function unscoped(): Sql {
  return connection();
}
