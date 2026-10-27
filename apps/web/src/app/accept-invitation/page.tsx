import { AuthShell } from "@/components/auth-shell.tsx";
import { SetPasswordForm } from "@/components/set-password-form.tsx";

export const metadata = { title: "Accept your invitation" };

/**
 * An invitation and a password reset are the same mechanism: proving control of the
 * address by setting a password. Only the wording differs, so only the wording is
 * duplicated.
 */
export default async function AcceptInvitationPage({
  searchParams,
}: {
  searchParams: Promise<{ token?: string }>;
}) {
  const { token } = await searchParams;

  if (token === undefined || token === "") {
    return (
      <AuthShell
        title="That invitation link is incomplete"
        intro="Open it again from the email you were sent, or ask whoever invited you to send another."
      />
    );
  }

  return (
    <AuthShell
      title="Accept your invitation"
      intro="Choose a password and the workspace you were invited to will be waiting."
    >
      <SetPasswordForm token={token} submitLabel="Accept and sign in" />
    </AuthShell>
  );
}
