"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { FormProblem } from "@/components/field.tsx";
import { post, type ApiFailure } from "@/lib/api.ts";

export interface PickableRepository {
  readonly installationId: string;
  readonly repositoryId: string;
  readonly fullName: string;
  readonly defaultBranch: string;
  readonly isPrivate: boolean;
}

export function RepositoryPicker({
  workspace,
  repositories,
}: {
  workspace: string;
  repositories: PickableRepository[];
}) {
  const router = useRouter();
  const [filter, setFilter] = useState("");
  const [connecting, setConnecting] = useState<string | null>(null);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  const needle = filter.trim().toLowerCase();
  const shown =
    needle === ""
      ? repositories
      : repositories.filter((repository) =>
          repository.fullName.toLowerCase().includes(needle),
        );

  async function connect(repository: PickableRepository): Promise<void> {
    setConnecting(repository.repositoryId);
    setFailure(null);

    const result = await post<{ project: { deploymentId: string } }>(
      `/api/workspaces/${workspace}/projects`,
      {
        installationId: repository.installationId,
        repositoryId: repository.repositoryId,
        fullName: repository.fullName,
        branch: repository.defaultBranch,
      },
    );

    if (!result.ok) {
      setFailure(result.error);
      setConnecting(null);
      return;
    }

    // Straight to the build. Connecting a repository and watching it build are one
    // action as far as the person is concerned.
    router.push(`/${workspace}/deployments/${result.data.project.deploymentId}`);
  }

  if (repositories.length === 0) {
    return (
      <p className="mt-8 text-base text-ink-soft">
        Ryokai is installed, but it has not been given access to any repositories yet.
      </p>
    );
  }

  return (
    <div className="mt-8">
      <FormProblem message={failure?.message ?? null} />

      <label htmlFor="filter" className="block text-base">
        Find a repository
      </label>
      <input
        id="filter"
        value={filter}
        onChange={(event) => setFilter(event.target.value)}
        placeholder="owner/name"
        className="mt-2 w-full max-w-sm border border-ink bg-paper-bright px-3 py-2.5 text-base placeholder:text-ink-faint"
      />

      <ul className="mt-6 divide-y divide-ink/15 border-t border-ink">
        {shown.map((repository) => (
          <li
            key={repository.repositoryId}
            className="flex flex-wrap items-baseline gap-x-6 gap-y-2 py-3"
          >
            <div className="min-w-[16rem] flex-1">
              <span className="block text-base">{repository.fullName}</span>
              <span className="block text-sm text-ink-faint">
                {repository.defaultBranch}
                {repository.isPrivate && " · private"}
              </span>
            </div>

            <button
              type="button"
              disabled={connecting !== null}
              onClick={() => void connect(repository)}
              className="border border-ink px-4 py-2 text-base transition-colors hover:bg-ink hover:text-paper-bright disabled:border-ink/25 disabled:text-ink-faint"
            >
              {connecting === repository.repositoryId ? "Connecting…" : "Deploy this"}
            </button>
          </li>
        ))}
      </ul>

      {shown.length === 0 && (
        <p className="mt-4 text-base text-ink-soft">Nothing matches “{filter}”.</p>
      )}
    </div>
  );
}
