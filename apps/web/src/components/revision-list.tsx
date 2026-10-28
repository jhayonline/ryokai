"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { post, type ApiFailure } from "@/lib/api.ts";

export interface Revision {
  readonly id: string;
  readonly version: number;
  readonly digest: string;
  readonly commit: string;
  readonly active: boolean;
}

/**
 * An environment's revisions, with the one serving marked.
 *
 * Going back to one runs no build, which is why this list is worth keeping in front of
 * someone: during an incident it is the fastest thing on the dashboard.
 */
export function RevisionList({
  workspace,
  environmentId,
  revisions,
  canRollBack,
}: {
  workspace: string;
  environmentId: string;
  revisions: Revision[];
  canRollBack: boolean;
}) {
  const router = useRouter();
  const [working, setWorking] = useState<string | null>(null);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  async function rollBack(revision: Revision): Promise<void> {
    setWorking(revision.id);
    setFailure(null);

    const result = await post<{ deployment: { id: string } }>(
      `/api/workspaces/${workspace}/environments/${environmentId}/rollback`,
      { revisionId: revision.id },
    );

    if (!result.ok) {
      setFailure(result.error);
      setWorking(null);
      return;
    }

    router.push(`/${workspace}/deployments/${result.data.deployment.id}`);
  }

  if (revisions.length === 0) {
    return (
      <p className="mt-4 text-base text-ink-soft">
        Nothing has been released yet. A revision appears once a build finishes.
      </p>
    );
  }

  return (
    <div className="mt-4">
      {failure !== null && (
        <p role="alert" className="mb-3 border-l-2 border-charge pl-3 text-base text-charge">
          {failure.message}
        </p>
      )}

      <ul className="divide-y divide-ink/15 border-t border-ink" data-figures>
        {revisions.map((revision) => (
          <li key={revision.id} className="flex flex-wrap items-baseline gap-x-6 gap-y-1 py-3">
            <span className="min-w-[7rem] text-base tabular-nums">
              revision {revision.version}
              {revision.active && <span className="ml-2 text-sm text-cedi">serving</span>}
            </span>

            <span className="min-w-[14rem] flex-1 text-sm text-ink-faint">
              {revision.commit === "" ? "" : `${revision.commit.slice(0, 7)} · `}
              <code>{revision.digest.slice(7, 19)}</code>
            </span>

            {canRollBack && !revision.active && (
              <button
                type="button"
                disabled={working !== null}
                onClick={() => void rollBack(revision)}
                className="text-base text-ink-soft underline decoration-ink/30 hover:text-ink disabled:text-ink-faint"
              >
                {working === revision.id ? "Going back…" : "Roll back to this"}
              </button>
            )}
          </li>
        ))}
      </ul>
    </div>
  );
}
