import Link from "next/link";
import { DeploymentStatus } from "@/components/deployment-status.tsx";
import { listDeployments } from "@/server/deployments.ts";
import { requireWorkspace } from "@/server/page-auth.ts";

export const metadata = { title: "Deployments" };

export default async function DeploymentsPage({
  params,
}: {
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  const deployments = await listDeployments(workspace.id, user.userId, { limit: 50 });

  return (
    <div>
      <h1 className="font-display text-3xl">Deployments</h1>

      {deployments.length === 0 ? (
        <p className="mt-6 max-w-[62ch] text-base leading-relaxed text-ink-soft">
          Nothing has been deployed yet. Connect a repository and the first build starts
          straight away.
        </p>
      ) : (
        <ul className="mt-8 divide-y divide-ink/15 border-t border-ink">
          {deployments.map((deployment) => (
            <li key={deployment.id} className="py-4">
              <Link
                href={`/${slug}/deployments/${deployment.id}`}
                className="flex flex-wrap items-baseline gap-x-6 gap-y-1 hover:text-cedi"
              >
                <div className="min-w-[16rem] flex-1">
                  <span className="block text-base">
                    {deployment.projectSlug}
                    <span className="text-ink-faint"> / {deployment.environmentName}</span>
                  </span>
                  <span className="block text-sm text-ink-faint">
                    {deployment.sourceCommit === ""
                      ? deployment.sourceBranch
                      : `${deployment.sourceBranch} · ${deployment.sourceCommit.slice(0, 7)}`}
                    {deployment.sourceMessage !== "" && ` — ${deployment.sourceMessage}`}
                  </span>
                </div>

                <DeploymentStatus
                  status={deployment.status}
                  framework={deployment.framework}
                />

                <span className="text-sm text-ink-faint">{deployment.trigger}</span>
              </Link>

              {deployment.failureReason !== null && (
                <p className="mt-1 max-w-[70ch] text-sm text-charge">
                  {deployment.failureReason}
                </p>
              )}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
