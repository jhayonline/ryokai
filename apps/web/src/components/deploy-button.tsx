"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { post, type ApiFailure } from "@/lib/api.ts";

export function DeployButton({
  workspace,
  environmentId,
}: {
  workspace: string;
  environmentId: string;
}) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  async function deploy(): Promise<void> {
    setBusy(true);
    setFailure(null);

    const result = await post<{
      deployment: { id: string };
      supersededDeployments: number;
    }>(`/api/workspaces/${workspace}/environments/${environmentId}/deployments`);

    if (!result.ok) {
      setFailure(result.error);
      setBusy(false);
      return;
    }

    // Straight to the build. Pressing deploy and watching it are one action.
    router.push(`/${workspace}/deployments/${result.data.deployment.id}`);
  }

  return (
    <div className="text-right">
      <button
        type="button"
        onClick={() => void deploy()}
        disabled={busy}
        className="border border-ink bg-ink px-5 py-2.5 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi disabled:border-ink-faint disabled:bg-ink-faint"
      >
        {busy ? "Starting…" : "Deploy"}
      </button>
      {failure !== null && (
        <p role="alert" className="mt-2 max-w-[32ch] text-sm text-charge">
          {failure.message}
        </p>
      )}
    </div>
  );
}
