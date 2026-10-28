import Link from "next/link";
import { ProjectList } from "@/components/project-list.tsx";
import { listProjects } from "@/server/deployments.ts";
import { allows, requireWorkspace } from "@/server/page-auth.ts";

export const metadata = { title: "Projects" };

export default async function ProjectsPage({
  params,
}: {
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  const projects = await listProjects(workspace.id, user.userId);
  const canCreate = allows(workspace, "project.create");

  const rows = projects.map((project) => ({
    id: project.id,
    slug: project.slug,
    name: project.name,
    repositoryFullName: project.repositoryFullName,
    branch: project.branch,
    hostname: project.hostname,
    latestStatus: project.latestStatus,
    latestFramework: project.latestFramework,
    latestMessage: project.latestMessage,
    latestCommit: project.latestCommit,
    // Serialised here rather than passed as a Date: this crosses into a client
    // component, and the relative time is computed in the reader's own timezone.
    latestAt: (project.latestFinishedAt ?? project.latestQueuedAt)?.toISOString() ?? null,
  }));

  return (
    <>
      <div className="console__bar">
        <h1 className="text-[1.0625rem] font-semibold">Projects</h1>
        <span className="text-[0.875rem] text-ink-faint">
          {projects.length === 0
            ? "none yet"
            : `${projects.length} ${projects.length === 1 ? "project" : "projects"}`}
        </span>

        {canCreate && projects.length > 0 && (
          <Link href={`/${slug}/new`} className="btn btn--solid ml-auto h-9">
            Add new project
          </Link>
        )}
      </div>

      <div className="console__body">
        {projects.length === 0 ? (
          <EmptyState slug={slug} canCreate={canCreate} />
        ) : (
          <ProjectList slug={slug} projects={rows} />
        )}
      </div>
    </>
  );
}

/** An empty screen is an invitation to act, so it says what the next step is. */
function EmptyState({ slug, canCreate }: { slug: string; canCreate: boolean }) {
  return (
    <div className="plate mx-auto mt-6 max-w-xl bg-paper p-8 text-center">
      <p className="text-[1.0625rem] font-semibold">Deploy your first project</p>
      <p className="mx-auto mt-2 max-w-[46ch] text-[0.9375rem] leading-relaxed text-ink-soft">
        Connect a GitHub repository and Ryokai works out how it builds, builds it, and
        gives it a URL in Accra. Nothing to configure first.
      </p>

      {canCreate ? (
        <Link href={`/${slug}/new`} className="btn btn--solid mt-6">
          Connect a repository
        </Link>
      ) : (
        <p className="mt-6 text-[0.875rem] text-ink-faint">
          Ask a maintainer to connect one.
        </p>
      )}
    </div>
  );
}
