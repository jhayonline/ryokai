"use client";

import Link from "next/link";
import { useMemo, useState } from "react";
import { DeploymentStatus } from "@/components/deployment-status.tsx";
import { timeAgo } from "@/lib/when.ts";

export interface ProjectRow {
  readonly id: string;
  readonly slug: string;
  readonly name: string;
  readonly repositoryFullName: string | null;
  readonly branch: string | null;
  readonly hostname: string | null;
  readonly latestStatus: string | null;
  readonly latestFramework: string | null;
  readonly latestMessage: string | null;
  readonly latestCommit: string | null;
  readonly latestAt: string | null;
}

/**
 * Every project in the workspace, and the state of each one's production.
 *
 * Laid out so the answer to "which of these is broken" is a single downward glance:
 * the status sits in the same column on every row, and the most recent change is
 * beside it. Searching and switching views happen here rather than on the server,
 * because filtering a list you can already see should not be a round trip.
 */
export function ProjectList({ slug, projects }: { slug: string; projects: ProjectRow[] }) {
  const [query, setQuery] = useState("");
  const [grid, setGrid] = useState(false);

  const matches = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (needle === "") return projects;

    return projects.filter((project) =>
      [project.name, project.repositoryFullName, project.hostname]
        .filter((value): value is string => value !== null)
        .some((value) => value.toLowerCase().includes(needle)),
    );
  }, [projects, query]);

  return (
    <>
      <div className="flex flex-wrap items-center gap-3">
        <label className="relative min-w-0 flex-1 sm:max-w-sm">
          <span className="sr-only">Search projects</span>
          <SearchGlyph />
          <input
            type="search"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            placeholder="Search projects"
            className="control w-full pl-9"
          />
        </label>

        <div className="ml-auto flex items-center gap-1 rounded-lg border border-rule p-0.5">
          <ViewButton active={!grid} onClick={() => setGrid(false)} label="List view">
            <path d="M2 4h12M2 8h12M2 12h12" />
          </ViewButton>
          <ViewButton active={grid} onClick={() => setGrid(true)} label="Grid view">
            <rect x="2" y="2" width="5" height="5" rx="1" />
            <rect x="9" y="2" width="5" height="5" rx="1" />
            <rect x="2" y="9" width="5" height="5" rx="1" />
            <rect x="9" y="9" width="5" height="5" rx="1" />
          </ViewButton>
        </div>
      </div>

      {matches.length === 0 ? (
        <p className="mt-10 text-[0.9375rem] text-ink-soft">
          No project matches “{query}”.
        </p>
      ) : grid ? (
        <div className="mt-5 grid gap-4 sm:grid-cols-2 xl:grid-cols-3">
          {matches.map((project) => (
            <Card key={project.id} slug={slug} project={project} />
          ))}
        </div>
      ) : (
        <div className="row-list mt-5">
          {matches.map((project) => (
            <Row key={project.id} slug={slug} project={project} />
          ))}
        </div>
      )}
    </>
  );
}

function Row({ slug, project }: { slug: string; project: ProjectRow }) {
  return (
    <Link href={`/${slug}/projects/${project.slug}`} className="row">
      <span className="row__glyph" aria-hidden="true">
        {project.name.slice(0, 1).toUpperCase()}
      </span>

      <span className="min-w-0 flex-1">
        <span className="block truncate text-[0.9375rem] font-semibold text-ink">
          {project.name}
        </span>
        <span className="mt-0.5 block truncate font-mono text-[0.8125rem] text-ink-soft">
          {project.hostname ?? "not yet routed"}
        </span>
      </span>

      <span className="hidden min-w-0 flex-1 md:block">
        <span className="block truncate text-[0.875rem] text-ink-soft">
          {project.latestMessage ?? "no deployment yet"}
        </span>
        <span className="mt-0.5 block truncate text-[0.8125rem] text-ink-faint">
          {project.repositoryFullName ?? "no repository"}
          {project.branch !== null && ` · ${project.branch}`}
          {" · "}
          {timeAgo(project.latestAt)}
        </span>
      </span>

      <span className="hidden shrink-0 sm:block">
        {project.latestStatus === null ? (
          <span className="text-[0.875rem] text-ink-faint">never deployed</span>
        ) : (
          <DeploymentStatus
            status={project.latestStatus}
            framework={project.latestFramework}
          />
        )}
      </span>

      <Chevron />
    </Link>
  );
}

function Card({ slug, project }: { slug: string; project: ProjectRow }) {
  return (
    <Link
      href={`/${slug}/projects/${project.slug}`}
      className="plate block bg-paper p-4 transition-colors hover:border-ink-faint"
    >
      <div className="flex items-center gap-3">
        <span className="row__glyph" aria-hidden="true">
          {project.name.slice(0, 1).toUpperCase()}
        </span>
        <span className="min-w-0 flex-1">
          <span className="block truncate text-[0.9375rem] font-semibold text-ink">
            {project.name}
          </span>
          <span className="mt-0.5 block truncate font-mono text-[0.8125rem] text-ink-soft">
            {project.hostname ?? "not yet routed"}
          </span>
        </span>
      </div>

      <p className="mt-4 truncate text-[0.875rem] text-ink-soft">
        {project.latestMessage ?? "no deployment yet"}
      </p>
      <p className="mt-0.5 truncate text-[0.8125rem] text-ink-faint">
        {project.repositoryFullName ?? "no repository"} · {timeAgo(project.latestAt)}
      </p>

      <div className="mt-4 border-t border-rule-soft pt-3">
        {project.latestStatus === null ? (
          <span className="text-[0.875rem] text-ink-faint">never deployed</span>
        ) : (
          <DeploymentStatus
            status={project.latestStatus}
            framework={project.latestFramework}
          />
        )}
      </div>
    </Link>
  );
}

function ViewButton({
  active,
  onClick,
  label,
  children,
}: {
  active: boolean;
  onClick: () => void;
  label: string;
  children: React.ReactNode;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-pressed={active}
      title={label}
      className={`grid size-8 place-items-center rounded-md transition-colors ${
        active ? "bg-paper-sunk text-ink" : "text-ink-faint hover:text-ink"
      }`}
    >
      <span className="sr-only">{label}</span>
      <svg
        viewBox="0 0 16 16"
        aria-hidden="true"
        className="size-4"
        fill="none"
        stroke="currentColor"
        strokeWidth="1.4"
        strokeLinecap="round"
        strokeLinejoin="round"
      >
        {children}
      </svg>
    </button>
  );
}

function SearchGlyph() {
  return (
    <svg
      viewBox="0 0 16 16"
      aria-hidden="true"
      className="pointer-events-none absolute left-3 top-1/2 size-4 -translate-y-1/2 text-ink-faint"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.4"
      strokeLinecap="round"
    >
      <circle cx="7" cy="7" r="4.5" />
      <path d="m10.5 10.5 3 3" />
    </svg>
  );
}

function Chevron() {
  return (
    <svg
      viewBox="0 0 16 16"
      aria-hidden="true"
      className="size-4 shrink-0 text-ink-faint"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
    >
      <path d="m6 3.5 5 4.5-5 4.5" />
    </svg>
  );
}
