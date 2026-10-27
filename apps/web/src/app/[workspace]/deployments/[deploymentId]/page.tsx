import Link from "next/link";
import { notFound } from "next/navigation";
import { BuildLog } from "@/components/build-log.tsx";
import { DeploymentStatus } from "@/components/deployment-status.tsx";
import { deployment as loadDeployment, deploymentLog } from "@/server/deployments.ts";
import { requireWorkspace } from "@/server/page-auth.ts";

export const metadata = { title: "Deployment" };

export default async function DeploymentPage({
  params,
}: {
  params: Promise<{ workspace: string; deploymentId: string }>;
}) {
  const { workspace: slug, deploymentId } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  const deployment = await loadDeployment(workspace.id, user.userId, deploymentId);
  if (deployment === null) notFound();

  // Rendered server-side so the log is there on first paint, then followed by the
  // client from the last sequence it was given.
  const initial = await deploymentLog(workspace.id, user.userId, deploymentId);

  const finished = ["live", "failed", "cancelled", "releasing"].includes(deployment.status);

  return (
    <div>
      <Link
        href={`/${slug}/deployments`}
        className="text-sm text-ink-soft underline decoration-ink/30 hover:text-ink"
      >
        All deployments
      </Link>

      <h1 className="mt-3 font-display text-3xl">
        {deployment.projectSlug}
        <span className="text-ink-faint"> / {deployment.environmentName}</span>
      </h1>

      <div className="mt-4">
        <DeploymentStatus status={deployment.status} />
      </div>

      {deployment.failureReason !== null && (
        <p className="mt-4 max-w-[70ch] border-l-2 border-charge pl-3 text-base text-charge">
          {deployment.failureReason}
        </p>
      )}

      <dl
        className="rule mt-6 grid max-w-2xl grid-cols-[auto_1fr] gap-x-6 gap-y-2 pt-5 text-base"
        data-figures
      >
        <dt className="text-ink-soft">Repository</dt>
        <dd>{deployment.repositoryFullName ?? "—"}</dd>

        <dt className="text-ink-soft">Branch</dt>
        <dd>{deployment.sourceBranch}</dd>

        <dt className="text-ink-soft">Commit</dt>
        <dd>
          {deployment.sourceCommit === "" ? (
            "—"
          ) : (
            <>
              <code>{deployment.sourceCommit.slice(0, 12)}</code>
              {deployment.sourceMessage !== "" && (
                <span className="text-ink-soft"> — {deployment.sourceMessage}</span>
              )}
            </>
          )}
        </dd>

        {/* What detection concluded. Shown with the build rather than buried in
            settings, because it is the thing most likely to be wrong and the thing a
            developer most wants to check. */}
        <dt className="text-ink-soft">Detected</dt>
        <dd>
          {deployment.framework === "unknown" ? (
            <span className="text-gold">nothing recognised</span>
          ) : (
            <>
              {deployment.framework}
              <span className="text-ink-faint"> via {deployment.builder}</span>
            </>
          )}
        </dd>

        {deployment.rootDirectory !== "" && (
          <>
            <dt className="text-ink-soft">Directory</dt>
            <dd>
              <code>{deployment.rootDirectory}</code>
            </dd>
          </>
        )}

        {deployment.artifactDigest !== null && (
          <>
            <dt className="text-ink-soft">Image</dt>
            <dd className="break-all">
              <code className="text-sm">{deployment.artifactDigest}</code>
            </dd>
          </>
        )}
      </dl>

      <h2 className="mt-10 font-display text-2xl">Build log</h2>
      <BuildLog
        workspace={slug}
        deploymentId={deploymentId}
        initialLines={initial}
        follow={!finished}
      />
    </div>
  );
}
