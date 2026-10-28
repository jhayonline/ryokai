/**
 * Writing something that may already be there, without being able to look.
 *
 * `ON CONFLICT DO NOTHING` reads the arbiter index, so Postgres requires SELECT on
 * the table — which the application role deliberately does not have on either webhook
 * table. Granting it to make the clause work would let a bug in a request handler
 * enumerate every customer's deliveries, on the two endpoints most exposed to the
 * internet.
 *
 * So the insert is attempted and the unique violation is treated as the success it
 * is. Providers retry, including on our own failures; a redelivery that lands as
 * "already recorded" is the behaviour wanted, and it costs one caught error.
 */

/** Postgres's unique_violation. */
const UNIQUE_VIOLATION = "23505";

export async function insertIgnoringDuplicate(write: () => Promise<unknown>): Promise<boolean> {
  try {
    await write();
    return true;
  } catch (error) {
    if (
      typeof error === "object" &&
      error !== null &&
      (error as { code?: string }).code === UNIQUE_VIOLATION
    ) {
      return false;
    }
    throw error;
  }
}
