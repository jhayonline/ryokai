/**
 * Preview mode: the public page, published without the platform behind it.
 *
 * Set on a deployment that can reach neither Postgres nor Valkey — today a Vercel
 * build of the landing page, used as a link worth sending somebody. Everything on the
 * public page renders from constants; everything behind an account does not.
 *
 * The account pages would otherwise show a form that looks like it works and fails on
 * submit, after a visitor has typed their email and chosen a password. A closed door
 * tells them more than a broken one does.
 *
 * Off unless the value is exactly "1", so a deployment carrying the variable empty
 * does not fall into it by accident.
 */
export function previewMode(): boolean {
  return process.env["RYOKAI_PREVIEW"] === "1";
}
