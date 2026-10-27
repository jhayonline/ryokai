"use client";

import Link from "next/link";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { Field, FormProblem, Submit } from "@/components/field.tsx";
import { post, type ApiFailure } from "@/lib/api.ts";

export function SignInForm() {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  const problems = failure?.details ?? {};
  const formProblem = failure !== null && failure.details === undefined ? failure.message : null;

  async function onSubmit(event: React.FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    setBusy(true);
    setFailure(null);

    const form = new FormData(event.currentTarget);
    const result = await post("/api/auth/sign-in", {
      email: form.get("email"),
      password: form.get("password"),
    });

    if (!result.ok) {
      setFailure(result.error);
      setBusy(false);
      return;
    }

    // Which workspace is a server-side question, so the landing route resolves it.
    router.push("/dashboard");
  }

  return (
    <form onSubmit={onSubmit} noValidate>
      <FormProblem message={formProblem} />

      <Field
        label="Email"
        name="email"
        type="email"
        autoComplete="email"
        required
        problem={problems["email"]}
      />
      <Field
        label="Password"
        name="password"
        type="password"
        autoComplete="current-password"
        required
        problem={problems["password"]}
      />

      <Submit busy={busy}>Sign in</Submit>

      <p className="mt-5 text-sm">
        <Link
          href="/forgot-password"
          className="text-ink-soft underline decoration-ink/30 hover:text-ink"
        >
          Forgotten your password?
        </Link>
      </p>
    </form>
  );
}
