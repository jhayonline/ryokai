import Link from "next/link";
import { AuthShell } from "@/components/auth-shell.tsx";
import { SignUpForm } from "./sign-up-form.tsx";

export const metadata = { title: "Create an account" };

export default function SignUpPage() {
  return (
    <AuthShell
      title="Create an account"
      intro="One account, one workspace to start. You can add people to it afterwards."
      footer={
        <p>
          Already have an account?{" "}
          <Link href="/sign-in" className="text-ink underline decoration-ink/40 hover:decoration-cedi">
            Sign in
          </Link>
        </p>
      }
    >
      <SignUpForm />
    </AuthShell>
  );
}
