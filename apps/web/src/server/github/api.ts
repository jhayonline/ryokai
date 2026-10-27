/**
 * The GitHub REST calls the dashboard makes.
 *
 * Narrow on purpose: listing what an installation can see, and listing a repository's
 * branches. Everything else a deploy needs comes from the clone itself, which keeps
 * the number of places that depend on GitHub's API shape small.
 */

import { GITHUB_API, GithubError, installationToken } from "./app.ts";

export interface GithubRepository {
  readonly id: string;
  readonly fullName: string;
  readonly defaultBranch: string;
  readonly private: boolean;
  readonly pushedAt: string | null;
}

interface RepositoriesResponse {
  readonly total_count: number;
  readonly repositories: {
    id: number;
    full_name: string;
    default_branch: string;
    private: boolean;
    pushed_at: string | null;
  }[];
}

async function get<T>(path: string, installationId: string): Promise<T> {
  const token = await installationToken(installationId);

  const response = await fetch(`${GITHUB_API}${path}`, {
    headers: {
      Authorization: `Bearer ${token}`,
      Accept: "application/vnd.github+json",
      "X-GitHub-Api-Version": "2022-11-28",
    },
  });

  if (response.status === 404) {
    throw new GithubError("not_found", "That repository is not available to this installation.");
  }

  if (!response.ok) {
    console.error(`[github] GET ${path} failed with ${response.status}`);
    throw new GithubError("github_unavailable", "GitHub could not be reached. Try again shortly.");
  }

  return (await response.json()) as T;
}

/**
 * Every repository the installation has been granted.
 *
 * Paginated through to the end rather than returning the first page: a developer
 * whose repository is alphabetically late would otherwise be told it does not exist.
 * Capped, because an installation on a large organisation can see thousands and a
 * picker is not the right interface for that.
 */
export async function repositories(installationId: string): Promise<GithubRepository[]> {
  const found: GithubRepository[] = [];
  const perPage = 100;
  const maxPages = 10;

  for (let page = 1; page <= maxPages; page += 1) {
    const body = await get<RepositoriesResponse>(
      `/installation/repositories?per_page=${perPage}&page=${page}`,
      installationId,
    );

    for (const repository of body.repositories) {
      found.push({
        id: String(repository.id),
        fullName: repository.full_name,
        defaultBranch: repository.default_branch,
        private: repository.private,
        pushedAt: repository.pushed_at,
      });
    }

    if (body.repositories.length < perPage) break;
  }

  // Most recently pushed first: the repository someone wants to deploy is almost
  // always the one they were just working on.
  return found.sort((a, b) => (b.pushedAt ?? "").localeCompare(a.pushedAt ?? ""));
}

export async function branches(installationId: string, fullName: string): Promise<string[]> {
  const body = await get<{ name: string }[]>(
    `/repos/${fullName}/branches?per_page=100`,
    installationId,
  );

  return body.map((branch) => branch.name);
}

/** The latest commit on a branch, for recording what a manual deploy is deploying. */
export async function headCommit(
  installationId: string,
  fullName: string,
  branch: string,
): Promise<{ sha: string; message: string }> {
  const body = await get<{ sha: string; commit: { message: string } }>(
    `/repos/${fullName}/commits/${encodeURIComponent(branch)}`,
    installationId,
  );

  return {
    sha: body.sha,
    // The subject only. A commit body can be paragraphs, and this goes in a list.
    message: body.commit.message.split("\n")[0] ?? "",
  };
}
