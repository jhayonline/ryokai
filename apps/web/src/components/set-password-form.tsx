"use client";

import Link from "next/link";
import { useState } from "react";
import { Field, FormProblem, Submit } from "@/components/field.tsx";
import { post, type ApiFailure } from "@/lib/api.ts";

/**
 * Redeems a single-use token by setting a password. Shared by the reset and
 * invitation pages, which are the same operation with different copy.
 */
export function SetPasswordForm({
  token,
  submitLabel,
}: {
  token: string;
  submitLabel: string;
}) {
  const [busy, setBusy] = useState(false);
  const [done, setDone] = useState(false);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  async function onSubmit(event: React.FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();

    const form = new FormData(event.currentTarget);
    const password = String(form.get("password") ?? "");
    const confirmation = String(form.get("confirmation") ?? "");

    // Checked here rather than at the API: the server has no business knowing the
    // password twice, and the person needs the answer immediately.
    if (password !== confirmation) {
      setFailure({
        code: "validation_failed",
        message: "",
        details: { confirmation: "These two do not match." },
      });
      return;
    }

    setBusy(true);
    setFailure(null);

    const result = await post("/api/auth/reset-password", { token, password });

    setBusy(false);
    if (!result.ok) {
      setFailure(result.error);
      return;
    }
    setDone(true);
  }

  if (done) {
    return (
      <div className="mt-6">
        <p className="text-base leading-relaxed">
          Password set. Every session that was open before, including this one, has been
          signed out.
        </p>
        <Link
          href="/sign-in"
          className="mt-6 inline-block border border-ink bg-ink px-5 py-2.5 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi"
        >
          Sign in
        </Link>
      </div>
    );
  }

  const invalid = failure?.code === "invalid_token";

  return (
    <form onSubmit={onSubmit} noValidate>
      <FormProblem
        message={
          invalid
            ? "That link has expired or has already been used. Ask for a new one."
            : (failure !== null && failure.details === undefined ? failure.message : null)
        }
      />

      <Field
        label="New password"
        name="password"
        type="password"
        autoComplete="new-password"
        hint="At least 12 characters."
        required
        problem={failure?.details?.["password"]}
      />
      <Field
        label="New password again"
        name="confirmation"
        type="password"
        autoComplete="new-password"
        required
        problem={failure?.details?.["confirmation"]}
      />

      <Submit busy={busy}>{submitLabel}</Submit>
    </form>
  );
}
