import Link from "next/link";
import { AuthShell } from "@/components/auth-shell.tsx";
import { SignInForm } from "./sign-in-form.tsx";

export const metadata = { title: "Sign in" };

export default function SignInPage() {
  return (
    <AuthShell
      title="Sign in"
      footer={
        <p>
          No account yet?{" "}
          <Link href="/sign-up" className="text-ink underline decoration-ink/40 hover:decoration-cedi">
            Create one
          </Link>
        </p>
      }
    >
      <SignInForm />
    </AuthShell>
  );
}
