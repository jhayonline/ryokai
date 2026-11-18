/**
 * Custom domains, from the dashboard's side.
 *
 * Claiming a name is an insert and nothing more. The platform proves ownership by
 * looking for a record, and the controller turns a proved name into an Ingress rule
 * and a certificate — neither of which this tier can do or should be able to.
 *
 * What it owes the customer is the records to add, exactly as they go in, and an
 * honest account of where the claim has got to. Both are harder than they look and
 * both are where every platform's custom-domain support loses people.
 */

import { randomBytes } from "node:crypto";
import { withScope } from "./db.ts";
import { record } from "./audit.ts";
import { counterpart, isApex, recordsFor, registrarNotes, tidy, type DnsRecord } from "@/lib/dns.ts";

/**
 * Where the platform tells customers to point their domains.
 *
 * Read from the environment because it is infrastructure, not a constant: the
 * addresses change when the cluster moves, and a customer whose A records point at
 * last year's load balancer has a site that is down for reasons nobody in the
 * dashboard can see.
 */
export function target(): { cname: string; addresses: readonly string[] } {
  return {
    cname: process.env["RYOKAI_INGRESS_CNAME"] ?? "ingress.ryokai.app",
    addresses: (process.env["RYOKAI_INGRESS_ADDRESSES"] ?? "127.0.0.1")
      .split(",")
      .map((address) => address.trim())
      .filter((address) => address !== ""),
  };
}

export interface Hostname {
  readonly id: string;
  readonly hostname: string;
  readonly verification: string;
  readonly certificate: string;
  readonly primary: boolean;
  readonly verifiedAt: Date | null;
  readonly lastCheckedAt: Date | null;
  readonly failureReason: string | null;
  readonly isApex: boolean;
  /** Exactly what to put in the registrar's panel. */
  readonly records: readonly DnsRecord[];
  readonly notes: readonly { registrar: string; note: string }[];
  /** The `www` of an apex, or the apex of a `www`, if it is not already claimed. */
  readonly suggestion: string | null;
}

export async function listHostnames(
  workspaceId: string,
  userId: string,
  environmentId: string,
): Promise<readonly Hostname[]> {
  const rows = await withScope({ workspaceId, userId }, (tx) =>
    tx<
      {
        id: string;
        hostname: string;
        verificationToken: string;
        verification: string;
        certificate: string;
        primary: boolean;
        verifiedAt: Date | null;
        lastCheckedAt: Date | null;
        failureReason: string | null;
      }[]
    >`
      SELECT id, hostname, verification_token, verification::text AS verification,
             certificate::text AS certificate, "primary", verified_at,
             last_checked_at, failure_reason
      FROM hostnames
      WHERE environment_id = ${environmentId} AND deleted_at IS NULL
      ORDER BY "primary" DESC, hostname
    `,
  );

  const claimed = new Set(rows.map((row) => row.hostname));
  const to = target();

  return rows.map((row) => {
    const partner = counterpart(row.hostname);

    return {
      id: row.id,
      hostname: row.hostname,
      verification: row.verification,
      certificate: row.certificate,
      primary: row.primary,
      verifiedAt: row.verifiedAt,
      lastCheckedAt: row.lastCheckedAt,
      failureReason: row.failureReason,
      isApex: isApex(row.hostname),
      records: recordsFor(row.hostname, row.verificationToken, to),
      notes: registrarNotes(row.hostname),
      // Only when it is not already here. Suggesting something the customer has
      // already done reads as the platform not paying attention.
      suggestion: partner !== null && !claimed.has(partner) ? partner : null,
    };
  });
}

/**
 * Claims a domain for an environment.
 *
 * The token is generated here, once, and never regenerated. A customer who adds the
 * record slowly — and a registrar that takes a day — must not find the value has
 * changed underneath them, which is why there is no "regenerate" anywhere in this
 * module.
 */
export async function claimHostname(
  workspaceId: string,
  userId: string,
  environmentId: string,
  input: string,
): Promise<{ id: string; hostname: string }> {
  const hostname = tidy(input);

  if (hostname === "") {
    throw new Error("Enter a domain, such as shop.example.com.");
  }

  // Refused rather than silently accepted. A customer who claims the platform's own
  // domain would be claiming a name the wildcard certificate already covers and the
  // ingress already routes, and the result would be two rules for one name.
  const base = process.env["RYOKAI_BASE_DOMAIN"] ?? "ryokai.app";

  if (hostname === base || hostname.endsWith(`.${base}`)) {
    throw new Error(`${base} domains are issued by Ryokai and cannot be claimed.`);
  }

  return withScope({ workspaceId, userId }, async (tx) => {
    // 160 bits, base64url, prefixed so somebody reading their own zone file in a
    // year's time can tell what put it there.
    const token = `ryokai-verify-${randomBytes(20).toString("base64url")}`;

    const [created] = await tx<{ id: string }[]>`
      INSERT INTO hostnames (workspace_id, environment_id, hostname, verification_token)
      VALUES (${workspaceId}, ${environmentId}, ${hostname}, ${token})
      RETURNING id
    `;

    if (created === undefined) throw new Error("The domain could not be claimed.");

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "hostname.claimed",
      subjectType: "Hostname",
      subjectId: created.id,
      after: { hostname },
    });

    return { id: created.id, hostname };
  });
}

/**
 * Gives up a claim.
 *
 * Soft-deleted, which releases the name for anybody — including this customer, who
 * may be re-adding it because they mistyped the first one.
 */
export async function releaseHostname(
  workspaceId: string,
  userId: string,
  hostnameId: string,
): Promise<void> {
  await withScope({ workspaceId, userId }, async (tx) => {
    const [found] = await tx<{ hostname: string }[]>`
      SELECT hostname FROM hostnames WHERE id = ${hostnameId} AND deleted_at IS NULL
    `;

    if (found === undefined) throw new Error("That domain is no longer claimed.");

    await tx`
      UPDATE hostnames
      SET deleted_at = now(), "primary" = false, updated_at = now()
      WHERE id = ${hostnameId}
    `;

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "hostname.released",
      subjectType: "Hostname",
      subjectId: hostnameId,
      before: { hostname: found.hostname },
    });
  });
}

/**
 * Asks the platform to look again.
 *
 * Costs nothing and changes nothing but the status, because the token is the same one
 * it always was. Without this a customer who mistyped the record has to remove the
 * domain and add it back — which issues a new token, invalidating the record they
 * just corrected, and sends them round the loop a second time.
 */
export async function recheckHostname(
  workspaceId: string,
  userId: string,
  hostnameId: string,
): Promise<void> {
  await withScope({ workspaceId, userId }, async (tx) => {
    const [updated] = await tx<{ hostname: string }[]>`
      UPDATE hostnames
      SET verification = 'pending',
          failure_reason = NULL,
          last_checked_at = NULL,
          -- The give-up clock runs from here, so looking again means looking for
          -- another three days rather than giving up on the next pass.
          created_at = now(),
          updated_at = now()
      WHERE id = ${hostnameId}
        AND deleted_at IS NULL
        AND verification = 'failed'
      RETURNING hostname
    `;

    if (updated === undefined) {
      throw new Error("That domain is not waiting to be checked again.");
    }

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "hostname.rechecked",
      subjectType: "Hostname",
      subjectId: hostnameId,
      after: { hostname: updated.hostname },
    });
  });
}

/**
 * Chooses which name the application should treat as canonical.
 *
 * One per environment. Without it an application served on both an apex and a `www`
 * is two sites to a search engine and two cookie origins to a browser, and the
 * customer finds out from their analytics rather than from us.
 *
 * Only a verified name can be canonical: pointing visitors at a name the platform
 * will not serve is worse than having no canonical name at all.
 */
export async function makePrimary(
  workspaceId: string,
  userId: string,
  hostnameId: string,
): Promise<void> {
  await withScope({ workspaceId, userId }, async (tx) => {
    const [found] = await tx<{ hostname: string; environmentId: string; verification: string }[]>`
      SELECT hostname, environment_id, verification::text AS verification
      FROM hostnames WHERE id = ${hostnameId} AND deleted_at IS NULL
    `;

    if (found === undefined) throw new Error("That domain is no longer claimed.");

    if (found.verification !== "verified") {
      throw new Error("A domain has to be verified before it can be the canonical one.");
    }

    // Cleared first, because the unique index allows one per environment and an
    // update that set the new one before clearing the old would collide with itself.
    await tx`
      UPDATE hostnames SET "primary" = false, updated_at = now()
      WHERE environment_id = ${found.environmentId} AND "primary" AND deleted_at IS NULL
    `;

    await tx`
      UPDATE hostnames SET "primary" = true, updated_at = now() WHERE id = ${hostnameId}
    `;

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "hostname.made_primary",
      subjectType: "Hostname",
      subjectId: hostnameId,
      after: { hostname: found.hostname },
    });
  });
}
