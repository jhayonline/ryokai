#!/usr/bin/env bun
/**
 * Sends what the treasury decided to say.
 *
 *   bun run scripts/send-notifications.ts
 *
 * Meant for a schedule — every minute is plenty. Deliberately a command rather than
 * an HTTP route: nothing about this needs to be reachable from the internet, and an
 * endpoint that drains an outbox is an endpoint somebody will eventually call.
 */

import { drainNotifications } from "../apps/next-server/src/server/notifications.ts";

const { sent, failed } = await drainNotifications();

if (sent > 0 || failed > 0) {
  console.log(`sent ${sent}, failed ${failed}`);
}

process.exit(failed > 0 && sent === 0 ? 1 : 0);
