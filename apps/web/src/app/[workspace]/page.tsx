import Link from "next/link";
import { DeploymentStatus } from "@/components/deployment-status.tsx";
import { listProjects } from "@/server/deployments.ts";
import { allows, requireWorkspace } from "@/server/page-auth.ts";

export default async function ProjectsPage({
  params,
}: {
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  const projects = await listProjects(workspace.id, user.userId);
  const canCreate = allows(workspace, "project.create");

  return (
    <div>
      <div className="flex flex-wrap items-baseline justify-between gap-4">
        <h1 className="font-display text-3xl">Projects</h1>
        {canCreate && projects.length > 0 && (
          <Link
            href={`/${slug}/new`}
            className="border border-ink bg-ink px-4 py-2 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi"
          >
            Connect a repository
          </Link>
        )}
      </div>

      {projects.length === 0 ? (
        <div className="plate mt-8 bg-paper-bright">
          <div className="p-6 sm:p-8">
            <h2 className="text-lg">Nothing here yet</h2>
            <p className="mt-3 max-w-[62ch] text-base leading-relaxed text-ink-soft">
              Connect a GitHub repository and Ryokai will work out how it builds, build
              it, and keep the image. Running it comes next.
            </p>
            {canCreate && (
              <Link
                href={`/${slug}/new`}
                className="mt-6 inline-block border border-ink bg-ink px-5 py-2.5 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi"
              >
                Connect a repository
              </Link>
            )}
          </div>
        </div>
      ) : (
        <ul className="mt-8 divide-y divide-ink/15 border-t border-ink">
          {projects.map((project) => (
            <li key={project.id} className="flex flex-wrap items-baseline gap-x-6 gap-y-2 py-4">
              <div className="min-w-[14rem] flex-1">
                <span className="block text-lg">{project.name}</span>
                <span className="block text-sm text-ink-faint">
                  {project.repositoryFullName ?? "no repository"}
                  {project.branch !== null && ` · ${project.branch}`}
                </span>
              </div>

              <div className="min-w-[10rem]">
                {project.latestStatus === null ? (
                  <span className="text-base text-ink-faint">never deployed</span>
                ) : (
                  <DeploymentStatus
                    status={project.latestStatus}
                    framework={project.latestFramework}
                  />
                )}
              </div>

              <Link
                href={`/${slug}/deployments?project=${project.slug}`}
                className="text-base text-ink-soft underline decoration-ink/30 hover:text-ink"
              >
                Deployments
              </Link>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
