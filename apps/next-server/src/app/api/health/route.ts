/**
 * Liveness only: answers whether this process is up, and deliberately does not
 * check Postgres or Valkey.
 *
 * A liveness probe that fails when a dependency is down gets the pod killed and
 * restarted, which fixes nothing and removes the capacity that would have served
 * the requests that do not need that dependency. Readiness is a separate concern
 * and will have its own endpoint.
 */

export const dynamic = "force-dynamic";

export function GET(): Response {
  return Response.json({ status: "ok" });
}
