import Link from "next/link";
import { notFound } from "next/navigation";
import { DeployButton } from "@/components/deploy-button.tsx";
import { DeploymentStatus } from "@/components/deployment-status.tsx";
import { EnvironmentMetrics } from "@/components/environment-metrics.tsx";
import { RevisionList } from "@/components/revision-list.tsx";
import { RuntimeLog } from "@/components/runtime-log.tsx";
import { SecretsEditor } from "@/components/secrets-editor.tsx";
import { listDeployments, listRevisions, projectDetail } from "@/server/deployments.ts";
import { listKeys } from "@/server/secrets.ts";
import { allows, requireWorkspace } from "@/server/page-auth.ts";

export default async function ProjectPage({
  params,
}: {
  params: Promise<{ workspace: string; project: string }>;
}) {
  const { workspace: slug, project: projectSlug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  const project = await projectDetail(workspace.id, user.userId, projectSlug);
  if (project === null) notFound();

  const [revisions, deployments, secrets] = await Promise.all([
    listRevisions(workspace.id, user.userId, project.environmentId),
    listDeployments(workspace.id, user.userId, {
      environmentId: project.environmentId,
      limit: 5,
    }),
    allows(workspace, "secret.list")
      ? listKeys(workspace.id, user.userId, project.environmentId)
      : Promise.resolve({ version: 0, keys: [], updatedAt: null }),
  ]);

  const url = project.hostname === "" ? null : `https://${project.hostname}`;

  return (
    <div className="max-w-3xl">
      <div className="flex flex-wrap items-baseline justify-between gap-4">
        <div>
          <h1 className="font-display text-3xl">{project.projectName}</h1>
          <p className="mt-1 text-sm text-ink-faint">
            {project.repositoryFullName ?? "no repository"} · {project.branch}
            {project.rootDirectory !== "" && ` · ${project.rootDirectory}`}
          </p>
        </div>

        {allows(workspace, "environment.deploy") && (
          <DeployButton workspace={slug} environmentId={project.environmentId} />
        )}
      </div>

      <div className="plate mt-8 bg-paper-bright">
        <div className="p-6">
          <div className="flex flex-wrap items-baseline justify-between gap-4">
            <DeploymentStatus status={project.environmentStatus} />
            <span className="text-sm text-ink-faint">
              {project.activeRevisionVersion === null
                ? "no revision serving"
                : `revision ${project.activeRevisionVersion}`}
              {" · "}
              {project.region}
            </span>
          </div>

          {/* The URL the Ingress actually answers on — recorded by the controller
              rather than rebuilt here, so the two cannot disagree. */}
          {url === null ? (
            <p className="rule-faint mt-4 pt-4 text-base text-ink-soft">
              No address yet. It appears once the first deploy reaches the cluster.
            </p>
          ) : (
            <p className="rule-faint mt-4 break-all pt-4 text-base">
              <a href={url} className="underline decoration-ink/40 hover:decoration-cedi">
                {url}
              </a>
            </p>
          )}
        </div>
      </div>

      <section className="mt-10">
        <h2 className="font-display text-2xl">How it is doing</h2>
        <EnvironmentMetrics workspace={slug} environmentId={project.environmentId} />
      </section>

      <section className="mt-10">
        <div className="flex flex-wrap items-baseline justify-between gap-4">
          <h2 className="font-display text-2xl">Revisions</h2>
          <Link
            href={`/${slug}/deployments`}
            className="text-sm text-ink-soft underline decoration-ink/30 hover:text-ink"
          >
            All deployments
          </Link>
        </div>

        <RevisionList
          workspace={slug}
          environmentId={project.environmentId}
          revisions={revisions.map((revision) => ({
            id: revision.id,
            version: revision.version,
            digest: revision.imageDigest,
            commit: revision.sourceCommit,
            active: revision.active,
          }))}
          canRollBack={allows(workspace, "environment.deploy")}
        />
      </section>

      {deployments.length > 0 && (
        <section className="mt-10">
          <h2 className="font-display text-2xl">Recent builds</h2>
          <ul className="mt-4 divide-y divide-ink/15 border-t border-ink">
            {deployments.map((deployment) => (
              <li key={deployment.id} className="py-3">
                <Link
                  href={`/${slug}/deployments/${deployment.id}`}
                  className="flex flex-wrap items-baseline gap-x-5 gap-y-1 hover:text-cedi"
                >
                  <DeploymentStatus status={deployment.status} framework={deployment.framework} />
                  <span className="text-sm text-ink-faint">
                    {deployment.trigger}
                    {deployment.sourceCommit !== "" &&
                      ` · ${deployment.sourceCommit.slice(0, 7)}`}
                  </span>
                </Link>
                {deployment.failureReason !== null && (
                  <p className="mt-1 max-w-[70ch] text-sm text-charge">
                    {deployment.failureReason}
                  </p>
                )}
              </li>
            ))}
          </ul>
        </section>
      )}

      {allows(workspace, "secret.read") && (
        <section className="mt-10">
          <h2 className="font-display text-2xl">Logs</h2>
          <p className="mt-2 max-w-[62ch] text-base leading-relaxed text-ink-soft">
            A live tail of every pod serving the current revision.
          </p>
          <RuntimeLog workspace={slug} environmentId={project.environmentId} />
        </section>
      )}

      {allows(workspace, "secret.list") && (
        <section className="mt-10">
          <h2 className="font-display text-2xl">Environment variables</h2>
          <SecretsEditor
            workspace={slug}
            environmentId={project.environmentId}
            keys={secrets.keys}
            version={secrets.version}
            canRead={allows(workspace, "secret.read")}
            canWrite={allows(workspace, "secret.write")}
          />
        </section>
      )}
    </div>
  );
}
