import Link from "next/link";
import { AuthShell } from "@/components/auth-shell.tsx";
import { previewMode } from "@/server/preview.ts";
import { SignUpForm } from "./sign-up-form.tsx";

export const metadata = { title: "Create an account" };

export default function SignUpPage() {
  // The same closed door as sign-in. An account cannot be created against a
  // deployment with no database, and the form would take a password before failing.
  if (previewMode()) {
    return (
      <AuthShell
        title="Not open yet"
        intro="Ryokai isn't open for sign-ups yet. Accounts open once the platform is running on its own infrastructure; this is a preview of the product rather than the product."
      />
    );
  }

  return (
    <AuthShell
      title="Create an account"
      intro="One account, one workspace to start. You can add people to it afterwards."
      footer={
        <p>
          Already have an account?{" "}
          <Link href="/sign-in">
            Sign in
          </Link>
        </p>
      }
    >
      <SignUpForm />
    </AuthShell>
  );
}
