"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { Field, FormProblem, Submit } from "@/components/field.tsx";
import { post, type ApiFailure } from "@/lib/api.ts";

interface SignUpResponse {
  readonly workspace: { slug: string };
  readonly verificationEmailSent: boolean;
}

export function SignUpForm() {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  const problems = failure?.details ?? {};
  // A 422 belongs on the fields; anything else belongs to the form.
  const formProblem = failure !== null && failure.details === undefined ? failure.message : null;

  async function onSubmit(event: React.FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    setBusy(true);
    setFailure(null);

    const form = new FormData(event.currentTarget);
    const result = await post<SignUpResponse>("/api/auth/sign-up", {
      name: form.get("name"),
      email: form.get("email"),
      workspaceName: form.get("workspaceName"),
      password: form.get("password"),
    });

    if (!result.ok) {
      setFailure(result.error);
      setBusy(false);
      return;
    }

    // Straight in. The address is unverified and the dashboard says so; waiting on an
    // email round-trip loses people who would have deployed something in five minutes.
    router.push(`/${result.data.workspace.slug}`);
  }

  return (
    <form className="rx-auth__form" onSubmit={onSubmit} noValidate>
      <FormProblem message={formProblem} />

      <Field
        label="Your name"
        name="name"
        autoComplete="name"
        required
        problem={problems["name"]}
      />
      <Field
        label="Email"
        name="email"
        type="email"
        autoComplete="email"
        required
        problem={problems["email"]}
      />
      <Field
        label="Workspace name"
        name="workspaceName"
        hint="Your company or project. It becomes part of your app URLs."
        required
        problem={problems["workspaceName"]}
      />
      <Field
        label="Password"
        name="password"
        type="password"
        autoComplete="new-password"
        hint="At least 12 characters. A phrase you can remember beats a word with symbols in it."
        required
        problem={problems["password"]}
      />

      <Submit busy={busy}>Create account</Submit>
    </form>
  );
}
