/**
 * Environment variables: encrypting them, and the few ways they come back out.
 *
 * The byte layout is `nonce(12) || ciphertext || tag(16)`, matching what the
 * controller decrypts. GCM rather than a bare cipher so a tampered bundle is rejected
 * instead of decrypting into something plausible.
 *
 * Bundles are versioned and never edited. A revision names the exact version it
 * shipped with, which is what lets a rollback restore the configuration that was in
 * place as well as the code.
 */

import { createCipheriv, createDecipheriv, randomBytes } from "node:crypto";
import { record } from "./audit.ts";
import { withScope } from "./db.ts";
import { secretKey } from "./env.ts";
import { ApiError } from "./http/errors.ts";

const NONCE_LENGTH = 12;
const TAG_LENGTH = 16;

export function seal(values: Record<string, string>): Buffer {
  const nonce = randomBytes(NONCE_LENGTH);
  const cipher = createCipheriv("aes-256-gcm", secretKey(), nonce);

  const ciphertext = Buffer.concat([
    cipher.update(JSON.stringify(values), "utf8"),
    cipher.final(),
  ]);

  return Buffer.concat([nonce, ciphertext, cipher.getAuthTag()]);
}

export function open(sealed: Buffer): Record<string, string> {
  if (sealed.byteLength < NONCE_LENGTH + TAG_LENGTH) {
    throw new ApiError("internal_error", { message: "That secret bundle is unreadable." });
  }

  const nonce = sealed.subarray(0, NONCE_LENGTH);
  const tag = sealed.subarray(sealed.byteLength - TAG_LENGTH);
  const ciphertext = sealed.subarray(NONCE_LENGTH, sealed.byteLength - TAG_LENGTH);

  const decipher = createDecipheriv("aes-256-gcm", secretKey(), nonce);
  decipher.setAuthTag(tag);

  try {
    const plaintext = Buffer.concat([decipher.update(ciphertext), decipher.final()]);
    return JSON.parse(plaintext.toString("utf8")) as Record<string, string>;
  } catch {
    // Deliberately vague: a failure means the wrong key or tampered bytes, and
    // neither is improved by saying which.
    throw new ApiError("internal_error", { message: "That secret bundle could not be read." });
  }
}

/** Names only, and the version they belong to. */
export interface SecretListing {
  readonly version: number;
  readonly keys: string[];
  readonly updatedAt: Date | null;
}

/**
 * The names of an environment's variables, without their values.
 *
 * What an observer sees. Knowing that `DATABASE_URL` is set is part of understanding
 * a deployment; knowing what it is, is not.
 */
export async function listKeys(
  workspaceId: string,
  userId: string,
  environmentId: string,
): Promise<SecretListing> {
  const [bundle] = await withScope({ workspaceId, userId }, (tx) =>
    tx<{ version: number; encryptedValues: Buffer; createdAt: Date }[]>`
      SELECT version, encrypted_values, created_at
      FROM secret_bundles
      WHERE environment_id = ${environmentId}
      ORDER BY version DESC
      LIMIT 1
    `,
  );

  if (bundle === undefined) return { version: 0, keys: [], updatedAt: null };

  return {
    version: bundle.version,
    keys: Object.keys(open(bundle.encryptedValues)).sort(),
    updatedAt: bundle.createdAt,
  };
}

/**
 * One value, by name.
 *
 * One at a time rather than the whole set, so reading a secret is a deliberate act
 * that leaves a single audit entry naming which one.
 */
export async function readValue(
  workspaceId: string,
  userId: string,
  environmentId: string,
  key: string,
): Promise<string | null> {
  return withScope({ workspaceId, userId }, async (tx) => {
    const [bundle] = await tx<{ encryptedValues: Buffer }[]>`
      SELECT encrypted_values FROM secret_bundles
      WHERE environment_id = ${environmentId}
      ORDER BY version DESC
      LIMIT 1
    `;

    if (bundle === undefined) return null;

    const values = open(bundle.encryptedValues);
    const value = values[key];
    if (value === undefined) return null;

    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "secret.revealed",
      subjectType: "SecretBundle",
      subjectId: environmentId,
      // The name, never the value. The audit log records that a secret was read.
      after: { key },
    });

    return value;
  });
}

/** Environment variable names Ryokai sets itself, which a customer must not shadow. */
const RESERVED = new Set(["PORT", "RYOKAI_ENVIRONMENT", "RYOKAI_REVISION"]);

export function complaintAbout(key: string): string | null {
  if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(key)) {
    return "Use letters, numbers and underscores, starting with a letter or underscore.";
  }
  if (RESERVED.has(key)) {
    // Shadowing PORT would make the app listen somewhere the Service does not point,
    // and the symptom is a deploy that builds, starts and never becomes ready.
    return `${key} is set by Ryokai and cannot be overridden.`;
  }
  return null;
}

export interface SaveResult {
  readonly version: number;
  readonly keyCount: number;
}

/**
 * Replaces the whole set, as a new version.
 *
 * Whole-set rather than per-key edits because a revision points at one bundle: a
 * partial update would have to invent which previous version it was based on, and two
 * people editing different keys would silently lose one of the changes.
 *
 * The new values do not reach anything running until the next deploy or restart — the
 * caller says so.
 */
export async function replaceAll(
  workspaceId: string,
  userId: string,
  environmentId: string,
  values: Record<string, string>,
): Promise<SaveResult> {
  const sealed = seal(values);

  return withScope({ workspaceId, userId }, async (tx) => {
    const [environment] = await tx<{ id: string }[]>`
      SELECT id FROM environments WHERE id = ${environmentId} AND deleted_at IS NULL
    `;
    if (environment === undefined) throw new ApiError("not_found");

    const [previous] = await tx<{ version: number; encryptedValues: Buffer }[]>`
      SELECT version, encrypted_values FROM secret_bundles
      WHERE environment_id = ${environmentId}
      ORDER BY version DESC
      LIMIT 1
    `;

    const version = (previous?.version ?? 0) + 1;

    await tx`
      INSERT INTO secret_bundles
        (workspace_id, environment_id, version, encrypted_values, key_count)
      VALUES (${workspaceId}, ${environmentId}, ${version}, ${sealed},
              ${Object.keys(values).length})
    `;

    // Names only, on both sides. The audit log records which variables changed and
    // never what they changed to.
    const before = previous === undefined ? [] : Object.keys(open(previous.encryptedValues));
    await record(tx, {
      workspaceId,
      actorUserId: userId,
      action: "secret.updated",
      subjectType: "SecretBundle",
      subjectId: environmentId,
      before: { version: previous?.version ?? 0, keys: before.sort() },
      after: { version, keys: Object.keys(values).sort() },
    });

    return { version, keyCount: Object.keys(values).length };
  });
}
