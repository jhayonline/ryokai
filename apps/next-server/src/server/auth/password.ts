/**
 * Password hashing.
 *
 * bcrypt at cost 12: passwords are low-entropy and chosen by humans, so the hash has
 * to be deliberately slow. The cost is recorded inside the hash string, so raising it
 * later is a matter of re-hashing on next successful sign-in rather than a migration.
 */

import bcrypt from "bcryptjs";

const COST = 12;

/**
 * A real hash of a value nobody knows, used to spend the same time verifying a
 * password for an address that does not exist as for one that does. Without it, the
 * response time tells an attacker which email addresses are registered.
 */
const DECOY_HASH = "$2b$12$nqmWZmLTtknr5nCA92akUuml3L5hlpDMuatyr3oRv2XuTyTnGQySy";

export async function hashPassword(plaintext: string): Promise<string> {
  return bcrypt.hash(plaintext, COST);
}

export async function verifyPassword(plaintext: string, hash: string): Promise<boolean> {
  return bcrypt.compare(plaintext, hash);
}

/**
 * Call instead of `verifyPassword` when the account was not found, so sign-in takes
 * the same time either way.
 */
export async function burnVerificationTime(plaintext: string): Promise<void> {
  await bcrypt.compare(plaintext, DECOY_HASH);
}

/**
 * Minimum policy: length only.
 *
 * Composition rules (a digit, a symbol, mixed case) push people towards
 * `Password1!`, which is weaker than a long passphrase and more likely to be reused.
 * Length is the requirement that actually correlates with strength.
 */
export const PASSWORD_MIN_LENGTH = 12;
export const PASSWORD_MAX_LENGTH = 200;

export function passwordComplaint(plaintext: string): string | null {
  if (plaintext.length < PASSWORD_MIN_LENGTH) {
    return `Password must be at least ${PASSWORD_MIN_LENGTH} characters.`;
  }
  // bcrypt silently ignores bytes past 72; refusing is better than quietly
  // truncating someone's passphrase and accepting a prefix of it forever.
  if (Buffer.byteLength(plaintext, "utf8") > PASSWORD_MAX_LENGTH) {
    return `Password must be at most ${PASSWORD_MAX_LENGTH} bytes.`;
  }
  return null;
}
