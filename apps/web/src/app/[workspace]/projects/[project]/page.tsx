import { ConsolePage } from "@/components/console-page.tsx";
import Link from "next/link";
import { notFound } from "next/navigation";
import { DeployButton } from "@/components/deploy-button.tsx";
import { DeploymentStatus } from "@/components/deployment-status.tsx";
import { EnvironmentMetrics } from "@/components/environment-metrics.tsx";
import { RevisionList } from "@/components/revision-list.tsx";
import { RuntimeLog } from "@/components/runtime-log.tsx";
import { SecretsEditor } from "@/components/secrets-editor.tsx";
import { DatastorePanel } from "@/components/datastore-panel.tsx";
import { DomainPanel } from "@/components/domain-panel.tsx";
import { SleepPanel } from "@/components/sleep-panel.tsx";
import { listDeployments, listRevisions, projectDetail } from "@/server/deployments.ts";
import { listKeys } from "@/server/secrets.ts";
import { allows, requireWorkspace } from "@/server/page-auth.ts";
import { environmentSleep, publishedWakeLatency } from "@/server/sleep.ts";
import { listDatastores, listRestores } from "@/server/datastores.ts";
import { listHostnames } from "@/server/hostnames.ts";

export default async function ProjectPage({
  params,
}: {
  params: Promise<{ workspace: string; project: string }>;
}) {
  const { workspace: slug, project: projectSlug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  const project = await projectDetail(workspace.id, user.userId, projectSlug);
  if (project === null) notFound();

  const [revisions, deployments, secrets, sleep, published, datastores, restores, domains] =
    await Promise.all([
    listRevisions(workspace.id, user.userId, project.environmentId),
    listDeployments(workspace.id, user.userId, {
      environmentId: project.environmentId,
      limit: 5,
    }),
    allows(workspace, "secret.list")
      ? listKeys(workspace.id, user.userId, project.environmentId)
      : Promise.resolve({ version: 0, keys: [], updatedAt: null }),
    environmentSleep(workspace.id, user.userId, project.environmentId),
    publishedWakeLatency(),
    listDatastores(workspace.id, user.userId, project.environmentId),
    listRestores(workspace.id, user.userId, project.environmentId),
    listHostnames(workspace.id, user.userId, project.environmentId),
  ]);

  // The platform-wide figure for this environment's framework, so the panel can put
  // one application's wakes next to everybody's. Undefined when nothing has been
  // measured and when the figures could not be read at all — both of which the panel
  // shows as an em dash rather than as a zero, because neither is a fast wake.
  const platform = published?.find(
    (entry) => entry.framework === (sleep?.framework ?? "unknown"),
  );

  const url = project.hostname === "" ? null : `https://${project.hostname}`;

  return (
    <ConsolePage
      title={project.projectName}
      back={{ href: `/${slug}`, label: "Projects" }}
      meta={
        <>
          {project.repositoryFullName ?? "no repository"} · {project.branch}
          {project.rootDirectory !== "" && ` · ${project.rootDirectory}`}
        </>
      }
      actions={
        allows(workspace, "environment.deploy") ? (
          <DeployButton workspace={slug} environmentId={project.environmentId} />
        ) : undefined
      }
    >
      <div className="plate bg-paper">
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
              <a href={url} className="underline decoration-rule hover:decoration-cedi">
                {url}
              </a>
            </p>
          )}
        </div>
      </div>

      {sleep !== null && (
        <section className="mt-10">
          <div className="flex flex-wrap items-baseline justify-between gap-4">
            <h2 className="text-2xl">Sleep</h2>
            <span className="text-sm text-ink-faint">measured, not estimated</span>
          </div>

          <div className="mt-4">
            <SleepPanel
              workspace={slug}
              environmentId={project.environmentId}
              canBuy={allows(workspace, "billing.manage")}
              state={{
                blocker: sleep.blocker,
                explanation: sleep.explanation,
                reserved: sleep.reserved,
                idleThresholdSeconds: sleep.idleThresholdSeconds,
                size: sleep.size,
                framework: sleep.framework,
                // Serialised rather than passed as a Date: this crosses into a client
                // component, and "since 4 minutes ago" is computed where the reader is.
                asleepSince: sleep.asleepSince?.toISOString() ?? null,
                p50Ms: sleep.p50Ms,
                p95Ms: sleep.p95Ms,
                measured: sleep.recentWakes.filter(
                  (wake) => wake.trigger === "request" && wake.latencyMs !== null,
                ).length,
                publishedP50Ms: platform?.p50Ms ?? null,
                publishedMeasured: platform?.measured ?? 0,
              }}
            />
          </div>
        </section>
      )}

      <section className="mt-10">
        <DomainPanel
          workspace={slug}
          environmentId={project.environmentId}
          canManage={allows(workspace, "environment.deploy")}
          domains={domains.map((domain) => ({
            id: domain.id,
            hostname: domain.hostname,
            verification: domain.verification,
            certificate: domain.certificate,
            primary: domain.primary,
            isApex: domain.isApex,
            // Serialised rather than passed as Dates: this crosses into a client
            // component, and "checked four minutes ago" is computed where the reader
            // is rather than where the server is.
            verifiedAt: domain.verifiedAt?.toISOString() ?? null,
            lastCheckedAt: domain.lastCheckedAt?.toISOString() ?? null,
            failureReason: domain.failureReason,
            records: domain.records,
            notes: domain.notes,
            suggestion: domain.suggestion,
          }))}
        />
      </section>

      <section className="mt-10">
        <DatastorePanel
          workspace={slug}
          environmentId={project.environmentId}
          canManage={allows(workspace, "billing.manage")}
          // Dates are serialised here rather than passed through: this crosses into a
          // client component, and "two hours ago" is computed where the reader is.
          datastores={datastores.map((datastore) => ({
            id: datastore.id,
            name: datastore.name,
            engine: datastore.engine,
            status: datastore.status,
            explanation: datastore.explanation,
            size: datastore.size,
            variable: datastore.variable,
            failureReason: datastore.failureReason,
            earliestRestore: datastore.earliestRestore?.toISOString() ?? null,
            backupCount: datastore.backupCount,
          }))}
          restores={restores.map((restore) => ({
            id: restore.id,
            sourceName: restore.sourceName,
            targetName: restore.targetName,
            recoveryTarget: restore.recoveryTarget.toISOString(),
            startedAt: restore.startedAt.toISOString(),
            completedAt: restore.completedAt?.toISOString() ?? null,
            failureReason: restore.failureReason,
          }))}
        />
      </section>

      <section className="mt-10">
        <h2 className="text-2xl">How it is doing</h2>
        <EnvironmentMetrics workspace={slug} environmentId={project.environmentId} />
      </section>

      <section className="mt-10">
        <div className="flex flex-wrap items-baseline justify-between gap-4">
          <h2 className="text-2xl">Revisions</h2>
          <Link
            href={`/${slug}/deployments`}
            className="text-sm text-ink-soft underline decoration-rule hover:text-ink"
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
          <h2 className="text-2xl">Recent builds</h2>
          <ul className="mt-4 divide-y divide-rule border-t border-rule">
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
          <h2 className="text-2xl">Logs</h2>
          <p className="mt-2 max-w-[62ch] text-base leading-relaxed text-ink-soft">
            A live tail of every pod serving the current revision.
          </p>
          <RuntimeLog workspace={slug} environmentId={project.environmentId} />
        </section>
      )}

      {allows(workspace, "secret.list") && (
        <section className="mt-10">
          <h2 className="text-2xl">Environment variables</h2>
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
    </ConsolePage>
  );
}
