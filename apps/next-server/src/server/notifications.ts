/**
 * Draining the outbox the treasury writes to.
 *
 * The treasury decides what needs saying and runs with no mail credentials and no
 * egress to a provider; this tier has both. Keeping the decision and the delivery
 * apart is worth a table — and it means a notice that was decided but never sent is a
 * row somebody can look at rather than a log line about an exception.
 */

import postgres from "postgres";
import { deliver, type Mail } from "./mail.ts";
import { cedis } from "@/lib/money.ts";

/**
 * Its own connection, under its own role.
 *
 * The drain reads notices across every workspace, which row-level security correctly
 * stops the request-handling role from doing. Reusing that role would have meant
 * widening a restriction that is worth more than the convenience — so the sender gets
 * a narrow role instead, able to read a notice and record its outcome and nothing
 * else at all.
 */
let client: ReturnType<typeof postgres> | null = null;

function postman(): ReturnType<typeof postgres> {
  if (client !== null) return client;

  const url = process.env["RYOKAI_POSTMAN_DATABASE_URL"];
  if (url === undefined || url === "") {
    throw new Error("RYOKAI_POSTMAN_DATABASE_URL is not set, so nothing can be sent.");
  }

  client = postgres(url, { transform: postgres.camel, onnotice: () => {} });
  return client;
}

const MICRO = 1_000_000n;

interface Pending {
  readonly id: string;
  readonly workspaceId: string;
  readonly kind: string;
  readonly channel: "email" | "sms";
  readonly payload: Record<string, unknown>;
  readonly workspaceName: string;
  readonly workspaceSlug: string;
  readonly recipients: string[];
}

function pesewas(value: unknown): bigint {
  if (typeof value === "number" && Number.isInteger(value)) return BigInt(value);
  if (typeof value === "string" && /^-?\d+$/.test(value)) return BigInt(value);
  return 0n;
}

/**
 * The words for one notice.
 *
 * Errors do not apologise and are never vague about what happened; an interruption
 * says what is still there before it says what stopped. The storage line appears in
 * the low-balance message deliberately: a customer who read "idle costs nothing" and
 * then ran dry needs to have been told why, before it happened.
 */
function compose(notice: Pending, to: string): Mail | null {
  const origin = process.env["APP_ORIGIN"] ?? "";
  const billing = `${origin}/${notice.workspaceSlug}/billing`;
  const balance = cedis(pesewas(notice.payload["balancePesewas"]) * MICRO);

  switch (notice.kind) {
    case "wallet.low_balance": {
      const days = notice.payload["daysRemaining"];
      const projection =
        typeof days === "number" && Number.isFinite(days)
          ? `At the current rate that is about ${Math.max(1, Math.round(days))} more days.`
          : "";

      return {
        to,
        subject: `${notice.workspaceName}: balance is running low`,
        body: [
          `Your Ryokai balance is ${balance}. ${projection}`.trim(),
          "",
          "Storage keeps charging even while an application is asleep, so this will",
          "keep falling whether or not anybody uses it.",
          "",
          `Top up: ${billing}`,
        ].join("\n"),
      };
    }

    case "wallet.exhausted":
      return {
        to,
        subject: `${notice.workspaceName}: compute stopped`,
        body: [
          "Your disks, databases, environment variables and images are all still",
          "here. Nothing has been deleted, and nothing will be for thirty days.",
          "",
          `The balance reached ${balance}, so compute was stopped. Adding money`,
          "starts everything again.",
          "",
          `Top up: ${billing}`,
        ].join("\n"),
      };

    case "budget.limit_reached":
      return {
        to,
        subject: `${notice.workspaceName}: spending limit reached`,
        body: [
          "You asked us to stop compute at your spending limit, so we have.",
          "",
          "Your disks, databases, environment variables and images are all still",
          "here. Raising the limit starts everything again.",
          "",
          `Change it: ${billing}`,
        ].join("\n"),
      };

    default:
      return null;
  }
}

/**
 * Sends what is waiting, and records what happened to each one.
 *
 * SMS is recorded as failed with a plain reason rather than silently skipped. A
 * channel that quietly does nothing is worse than one that is visibly not configured
 * yet — in this market the text message is the one that gets read.
 */
export async function drainNotifications(limit = 50): Promise<{
  sent: number;
  failed: number;
}> {
  const pending = await postman()<Pending[]>`
    SELECT n.id, n.workspace_id, n.kind, n.channel::text AS channel, n.payload,
           w.name AS workspace_name, w.slug AS workspace_slug,
           array_remove(array_agg(u.email), NULL) AS recipients
    FROM notifications n
    JOIN workspaces w ON w.id = n.workspace_id
    LEFT JOIN members m ON m.workspace_id = n.workspace_id
                       AND m.role = 'owner'
                       AND m.accepted_at IS NOT NULL
    LEFT JOIN users u ON u.id = m.user_id AND u.deleted_at IS NULL
    WHERE n.sent_at IS NULL AND n.failed_at IS NULL
    GROUP BY n.id, n.workspace_id, n.kind, n.channel, n.payload, w.name, w.slug
    ORDER BY n.created_at
    LIMIT ${limit}
  `;

  let sent = 0;
  let failed = 0;

  for (const notice of pending) {
    if (notice.channel === "sms") {
      await fail(notice.id, "No SMS provider is configured on this deployment.");
      failed += 1;
      continue;
    }

    const recipient = notice.recipients[0];

    if (recipient === undefined) {
      await fail(notice.id, "The workspace has no owner with an email address.");
      failed += 1;
      continue;
    }

    const mail = compose(notice, recipient);

    if (mail === null) {
      await fail(notice.id, `No wording exists for ${notice.kind}.`);
      failed += 1;
      continue;
    }

    try {
      await deliver(mail);
      await postman()`UPDATE notifications SET sent_at = now() WHERE id = ${notice.id}`;
      sent += 1;
    } catch (error) {
      await fail(notice.id, error instanceof Error ? error.message : "Delivery failed.");
      failed += 1;
    }
  }

  return { sent, failed };
}

async function fail(id: string, reason: string): Promise<void> {
  await postman()`
    UPDATE notifications
    SET failed_at = now(), failure_reason = ${reason}
    WHERE id = ${id}
  `;
}
