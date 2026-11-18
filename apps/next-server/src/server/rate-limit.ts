/**
 * Request rate limiting, in Valkey.
 *
 * Deliberately not in process memory. An in-memory limiter resets whenever the
 * process restarts and counts separately in every replica, so "five attempts per
 * fifteen minutes" silently becomes five per replica per restart — which is not a
 * limit, it is a suggestion.
 */

import Redis from "ioredis";
import { env } from "./env.ts";

let client: Redis | null = null;

function connection(): Redis {
  if (client !== null) return client;

  client = new Redis(env().REDIS_URL, {
    // Commands issued before the connection is ready are queued, not failed: the
    // first request after a cold start would otherwise be refused by a limiter that
    // had not finished connecting. A genuine outage still rejects, after
    // maxRetriesPerRequest, which is what the fail-open/fail-closed choice below
    // responds to.
    maxRetriesPerRequest: 2,
    enableOfflineQueue: true,
    connectTimeout: 3000,
  });

  // An unhandled 'error' event on an ioredis client takes the process down.
  client.on("error", (error: Error) => {
    console.error("[rate-limit] valkey error:", error.message);
  });

  return client;
}

/**
 * Atomic increment-and-expire.
 *
 * As two commands this has a race: between INCR and EXPIRE the key can be left
 * without a TTL by a crash or a slow network, and a key with no TTL blocks that
 * identifier forever. One script, one round trip, no window.
 */
const CONSUME = `
  local current = redis.call('INCR', KEYS[1])
  if current == 1 then
    redis.call('EXPIRE', KEYS[1], ARGV[1])
  end
  return { current, redis.call('TTL', KEYS[1]) }
`;

export interface Policy {
  /** Attempts permitted inside the window. */
  readonly limit: number;
  readonly windowSeconds: number;
  /**
   * What to do when Valkey cannot be reached.
   *
   * `deny` for anything abuse-prone and low-volume: losing the limiter must not
   * silently open a credential-stuffing path. Valkey is already a hard dependency of
   * the control plane, so an outage is not a reason to weaken sign-in.
   */
  readonly onUnavailable: "allow" | "deny";
}

export const POLICIES = {
  signIn: { limit: 8, windowSeconds: 15 * 60, onUnavailable: "deny" },
  signUp: { limit: 5, windowSeconds: 60 * 60, onUnavailable: "deny" },
  passwordReset: { limit: 4, windowSeconds: 60 * 60, onUnavailable: "deny" },
  emailVerification: { limit: 5, windowSeconds: 60 * 60, onUnavailable: "deny" },
  tokenRefresh: { limit: 120, windowSeconds: 60 * 60, onUnavailable: "allow" },
  mutation: { limit: 300, windowSeconds: 60, onUnavailable: "allow" },
} as const satisfies Record<string, Policy>;

export interface Decision {
  readonly allowed: boolean;
  readonly remaining: number;
  readonly retryAfterSeconds: number;
}

/**
 * Counts one attempt against `identity` under `policy`.
 *
 * `identity` should be as specific as the abuse it guards against: an email address
 * for sign-in (so one person's attempts cannot lock out a shared office address), an
 * IP for sign-up.
 */
export async function consume(
  name: keyof typeof POLICIES,
  identity: string,
  policy: Policy = POLICIES[name],
): Promise<Decision> {
  const key = `ryokai:ratelimit:${name}:${identity}`;

  try {
    const result = (await connection().eval(
      CONSUME,
      1,
      key,
      String(policy.windowSeconds),
    )) as [number, number];

    const [count, ttl] = result;
    const retryAfterSeconds = ttl > 0 ? ttl : policy.windowSeconds;

    return {
      allowed: count <= policy.limit,
      remaining: Math.max(0, policy.limit - count),
      retryAfterSeconds,
    };
  } catch (error) {
    console.error(
      `[rate-limit] ${name} unavailable, failing ${policy.onUnavailable}:`,
      error instanceof Error ? error.message : error,
    );

    return policy.onUnavailable === "allow"
      ? { allowed: true, remaining: policy.limit, retryAfterSeconds: 0 }
      : { allowed: false, remaining: 0, retryAfterSeconds: policy.windowSeconds };
  }
}

/** Clears a counter after a legitimate success, so one bad guess costs nothing later. */
export async function reset(name: keyof typeof POLICIES, identity: string): Promise<void> {
  try {
    await connection().del(`ryokai:ratelimit:${name}:${identity}`);
  } catch {
    // A counter that outlives its usefulness expires on its own.
  }
}
