import Link from "next/link";
import { Suspense } from "react";
import { AuthShell } from "@/components/auth-shell.tsx";
import { previewMode } from "@/server/preview.ts";
import { SignInForm } from "./sign-in-form.tsx";

export const metadata = { title: "Sign in" };

export default function SignInPage() {
  // A preview deployment has no database, so a sign-in attempt cannot succeed. Say so
  // here rather than letting somebody find out by submitting.
  if (previewMode()) {
    return (
      <AuthShell
        title="Not open yet"
        intro="Ryokai isn't open for sign-ups yet, so there are no accounts to sign in to. This is a preview of the product rather than the product."
      />
    );
  }

  return (
    <AuthShell
      title="Sign in"
      footer={
        <p>
          No account yet?{" "}
          <Link href="/sign-up">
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
      <Suspense fallback={<p className="rx-auth__intro">Loading…</p>}>
        <SignInForm />
      </Suspense>
    </AuthShell>
  );
}
