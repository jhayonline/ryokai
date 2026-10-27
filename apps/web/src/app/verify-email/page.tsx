import { AuthShell } from "@/components/auth-shell.tsx";
import { VerifyEmail } from "./verify-email.tsx";

export const metadata = { title: "Verify your email" };

export default async function VerifyEmailPage({
  searchParams,
}: {
  searchParams: Promise<{ token?: string }>;
}) {
  const { token } = await searchParams;

  if (token === undefined || token === "") {
    return (
      <AuthShell
        title="That link is incomplete"
        intro="The verification link is missing its token. Open it again from the email, or ask for a new one from your dashboard."
      />
    );
  }

  return (
    <AuthShell title="Verifying your email">
      <VerifyEmail token={token} />
    </AuthShell>
  );
}
