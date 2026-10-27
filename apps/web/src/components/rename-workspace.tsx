"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { Field, FormProblem } from "@/components/field.tsx";
import { patch, type ApiFailure } from "@/lib/api.ts";

export function RenameWorkspace({ slug, name }: { slug: string; name: string }) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState(false);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  async function onSubmit(event: React.FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    setBusy(true);
    setSaved(false);
    setFailure(null);

    const form = new FormData(event.currentTarget);
    const result = await patch(`/api/workspaces/${slug}`, { name: form.get("name") });

    setBusy(false);
    if (!result.ok) {
      setFailure(result.error);
      return;
    }

    setSaved(true);
    // The name is in the header, which is server-rendered, so the shell has to be
    // refreshed for the change to be visible where the person expects it.
    router.refresh();
  }

  return (
    <form onSubmit={onSubmit} noValidate className="mt-2">
      <FormProblem message={failure !== null && failure.details === undefined ? failure.message : null} />

      <Field
        label="Name"
        name="name"
        defaultValue={name}
        required
        problem={failure?.details?.["name"]}
      />

      <div className="mt-4 flex items-center gap-4">
        <button
          type="submit"
          disabled={busy}
          className="border border-ink bg-ink px-5 py-2.5 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi disabled:border-ink-faint disabled:bg-ink-faint"
        >
          {busy ? "Saving…" : "Save changes"}
        </button>

        {/* "Saved", to match the button that produced it. */}
        {saved && <span className="text-base text-cedi">Saved</span>}
      </div>
    </form>
  );
}
