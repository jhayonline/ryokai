"use client";

import Link from "next/link";
import { useState } from "react";
import { Field, FormProblem, Submit } from "@/components/field.tsx";
import { post, type ApiFailure } from "@/lib/api.ts";

export function ForgotPasswordForm() {
  const [busy, setBusy] = useState(false);
  const [sent, setSent] = useState(false);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  async function onSubmit(event: React.FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    setBusy(true);
    setFailure(null);

    const form = new FormData(event.currentTarget);
    const result = await post("/api/auth/forgot-password", { email: form.get("email") });

    setBusy(false);
    if (!result.ok) {
      setFailure(result.error);
      return;
    }
    setSent(true);
  }

  // Confirmed the same way whether or not the address is registered. Saying "no such
  // account" here would turn this form into a way to find out who has one.
  if (sent) {
    return (
      <div className="mt-6">
        <p className="text-base leading-relaxed">
          If that address has an account, a link is on its way. It is good for one hour.
        </p>
        <p className="mt-4 text-base text-ink-soft">
          Nothing arrived? Check the address you typed, then{" "}
          <button
            type="button"
            onClick={() => setSent(false)}
            className="text-ink underline decoration-ink/40 hover:decoration-cedi"
          >
            try again
          </button>
          .
        </p>
        <p className="mt-6 text-sm">
          <Link href="/sign-in" className="text-ink-soft underline decoration-ink/30 hover:text-ink">
            Back to sign in
          </Link>
        </p>
      </div>
    );
  }

  return (
    <form onSubmit={onSubmit} noValidate>
      <FormProblem message={failure?.message ?? null} />
      <Field
        label="Email"
        name="email"
        type="email"
        autoComplete="email"
        required
        problem={failure?.details?.["email"]}
      />
      <Submit busy={busy}>Send the link</Submit>
    </form>
  );
}
