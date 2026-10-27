import Link from "next/link";
import { Suspense } from "react";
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
      {/*
        The form reads `next` from the query string, and useSearchParams opts a page
        out of static prerendering unless it sits behind a Suspense boundary. Without
        this the build fails at export time rather than at type-check or in dev, which
        is a long way from where the mistake was made.
      */}
      <Suspense fallback={<p className="mt-6 text-base text-ink-soft">Loading…</p>}>
        <SignInForm />
      </Suspense>
    </AuthShell>
  );
}
