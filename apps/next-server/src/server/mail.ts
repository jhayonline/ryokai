/**
 * Outbound email.
 *
 * STUB. No provider is wired up yet. `MAIL_TRANSPORT=log` writes the message to the
 * process log, which is what makes verification and reset links usable in
 * development. Any other value, or none, and `deliver` throws.
 *
 * Gated on an explicit setting rather than on NODE_ENV: whether this deployment may
 * fake email is a deployment decision, and a production build run locally is a normal
 * thing to do. It fails loudly rather than returning silently because the failure mode
 * of a quiet no-op is a customer who cannot verify their address and a platform that
 * reports success.
 */

import { env } from "./env.ts";

export interface Mail {
  readonly to: string;
  readonly subject: string;
  readonly body: string;
}

export async function deliver(mail: Mail): Promise<void> {
  if (process.env["MAIL_TRANSPORT"] !== "log") {
    throw new Error(
      "No email provider is configured. Set MAIL_TRANSPORT=log for local development, " +
        "or wire up a provider before serving production traffic.",
    );
  }

  console.info(
    [
      "",
      "─".repeat(72),
      `  to:      ${mail.to}`,
      `  subject: ${mail.subject}`,
      "",
      mail.body
        .split("\n")
        .map((line) => `  ${line}`)
        .join("\n"),
      "─".repeat(72),
      "",
    ].join("\n"),
  );

  return Promise.resolve();
}

/**
 * Delivers without letting a failure fail the request.
 *
 * Returns whether it got through. Used by every flow where the record is already
 * committed before the message is sent — sign-up, invitation, password reset — because
 * the alternative is a 500 for an operation that actually succeeded: an account that
 * exists, with no session and no email, whose owner is told it failed and whose second
 * attempt is refused as a duplicate.
 *
 * The caller reports delivery in its response so the dashboard can offer to resend.
 */
export async function deliverQuietly(mail: Mail): Promise<boolean> {
  try {
    await deliver(mail);
    return true;
  } catch (error) {
    console.error(
      `[mail] could not deliver "${mail.subject}" to ${mail.to}:`,
      error instanceof Error ? error.message : error,
    );
    return false;
  }
}

export function verificationEmail(to: string, name: string, token: string): Mail {
  const link = `${env().APP_ORIGIN}/verify-email?token=${encodeURIComponent(token)}`;

  return {
    to,
    subject: "Verify your Ryokai email address",
    body: [
      `Hi ${name},`,
      "",
      "Confirm this address to finish setting up your Ryokai account:",
      "",
      link,
      "",
      "The link is good for 24 hours. If you did not sign up, you can ignore this.",
    ].join("\n"),
  };
}

export function passwordResetEmail(to: string, name: string, token: string): Mail {
  const link = `${env().APP_ORIGIN}/reset-password?token=${encodeURIComponent(token)}`;

  return {
    to,
    subject: "Reset your Ryokai password",
    body: [
      `Hi ${name},`,
      "",
      "Use this link to set a new password:",
      "",
      link,
      "",
      "The link is good for one hour and can be used once. Signing in with your",
      "existing password will leave it unused.",
      "",
      "If you did not ask for this, nothing has changed on your account.",
    ].join("\n"),
  };
}

export function invitationEmail(
  to: string,
  workspaceName: string,
  invitedBy: string,
  token: string,
): Mail {
  const link = `${env().APP_ORIGIN}/accept-invitation?token=${encodeURIComponent(token)}`;

  return {
    to,
    subject: `${invitedBy} invited you to ${workspaceName} on Ryokai`,
    body: [
      `${invitedBy} has invited you to the ${workspaceName} workspace on Ryokai.`,
      "",
      "Set a password to accept:",
      "",
      link,
      "",
      "The link is good for one hour. Until you use it you have no access to the",
      "workspace, so an invitation sent to the wrong address grants nothing.",
    ].join("\n"),
  };
}

export function addedToWorkspaceEmail(to: string, workspaceName: string, invitedBy: string): Mail {
  return {
    to,
    subject: `${invitedBy} added you to ${workspaceName} on Ryokai`,
    body: [
      `${invitedBy} has added you to the ${workspaceName} workspace on Ryokai.`,
      "",
      `It is already in your workspace list: ${env().APP_ORIGIN}`,
    ].join("\n"),
  };
}
