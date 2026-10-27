import { AuthShell } from "@/components/auth-shell.tsx";
import { SetPasswordForm } from "@/components/set-password-form.tsx";

export const metadata = { title: "Set a new password" };

export default async function ResetPasswordPage({
  searchParams,
}: {
  searchParams: Promise<{ token?: string }>;
}) {
  const { token } = await searchParams;

  if (token === undefined || token === "") {
    return (
      <AuthShell
        title="That link is incomplete"
        intro="The reset link is missing its token. Open it again from the email, or ask for a new one."
      >
        <p className="mt-6 text-base">
          <a href="/forgot-password" className="text-ink underline decoration-ink/40">
            Request a new link
          </a>
        </p>
      </AuthShell>
    );
  }

  return (
    <AuthShell
      title="Set a new password"
      intro="This also signs out every other device, which is the point if you are here because something looked wrong."
    >
      <SetPasswordForm token={token} submitLabel="Set password" />
    </AuthShell>
  );
}
