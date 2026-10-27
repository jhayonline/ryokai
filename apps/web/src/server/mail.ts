/**
 * Outbound email.
 *
 * STUB. There is no provider wired up yet: `deliver` writes the message to the
 * process log so verification and reset links are usable in development, and refuses
 * to pretend in production.
 *
 * It fails loudly rather than returning silently when unconfigured, because the
 * failure mode of a quiet no-op is a customer who cannot verify their address and a
 * platform that reports success — which looks like a working sign-up until someone
 * tries to use it.
 */

import { env } from "./env.ts";

export interface Mail {
  readonly to: string;
  readonly subject: string;
  readonly body: string;
}

export async function deliver(mail: Mail): Promise<void> {
  if (process.env.NODE_ENV === "production") {
    throw new Error(
      "No email provider is configured. Wire one up before serving production traffic.",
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
