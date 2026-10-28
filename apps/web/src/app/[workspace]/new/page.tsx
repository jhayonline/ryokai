import { ConsolePage } from "@/components/console-page.tsx";
import { CostDisclosure } from "@/components/cost-disclosure.tsx";
import { available, walletFor } from "@/server/wallet.ts";
import Link from "next/link";
import { RepositoryPicker } from "@/components/repository-picker.tsx";
import { availableRepositories, installations, installUrl } from "@/server/github/connect.ts";
import { requireWorkspace } from "@/server/page-auth.ts";

export const metadata = { title: "Connect a repository" };

/**
 * Three states, and which one you see depends on things outside this workspace: GitHub
 * may not be configured on this deployment at all, the workspace may have no
 * installation yet, or it may have one and a list of repositories.
 *
 * Each is reported for what it is. "No repositories found" when the real problem is a
 * missing app registration is the kind of message that costs an afternoon.
 */
export default async function ConnectPage({
  params,
}: {
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  let link: string | null = null;
  let configured = true;
  try {
    link = installUrl(workspace.id);
  } catch {
    // githubConfig throws when the app credentials are absent, which is a deployment
    // problem rather than a customer one.
    configured = false;
  }

  if (!configured) {
    return (
      <ConsolePage title="Connect a repository" width="prose">
        <div className="plate bg-paper">
          <div className="p-6">
            <h2 className="text-lg">GitHub is not set up on this deployment</h2>
            <p className="mt-3 text-base leading-relaxed text-ink-soft">
              The GitHub App credentials are missing, so repositories cannot be listed.
              This is a configuration problem on our side, not something you can fix from
              here.
            </p>
          </div>
        </div>
      </ConsolePage>
    );
  }

  const connected = await installations(workspace.id, user.userId);

  if (connected.length === 0) {
    return (
      <ConsolePage title="Connect a repository" width="prose">
        <div className="plate bg-paper">
          <div className="p-6">
            <h2 className="text-lg">Install Ryokai on GitHub</h2>
            <p className="mt-3 max-w-[60ch] text-base leading-relaxed text-ink-soft">
              You choose which repositories we can see, and you can change that at any
              time from GitHub. We never ask for anything else.
            </p>
            <a
              href={link ?? "#"}
              className="btn btn--solid mt-6 inline-block"
            >
              Install on GitHub
            </a>
          </div>
        </div>
      </ConsolePage>
    );
  }

  const repositories = await availableRepositories(workspace.id, user.userId).catch(() => []);

  // Shown before the first deploy rather than linked to. The sleeping-storage charge
  // is the one thing a customer will otherwise discover from a balance.
  const wallet = await walletFor(workspace.id, user.userId);

  return (
    <ConsolePage title="Connect a repository" width="prose">
      <p className="max-w-[62ch] text-base leading-relaxed text-ink-soft">
        Pick one and we will work out how it builds. You will see what we found before
        anything runs.
      </p>

      <div className="mt-6">
        <CostDisclosure
          size="nano"
          balancePesewas={wallet === null ? null : available(wallet)}
        />
      </div>

      <RepositoryPicker
        workspace={slug}
        repositories={repositories.map((repository) => ({
          installationId: repository.installationId,
          repositoryId: repository.id,
          fullName: repository.fullName,
          defaultBranch: repository.defaultBranch,
          isPrivate: repository.private,
        }))}
      />

      <p className="mt-8 text-sm text-ink-faint">
        Missing a repository?{" "}
        <a href={link ?? "#"} className="text-ink underline decoration-rule">
          Adjust what Ryokai can see on GitHub
        </a>
        , or{" "}
        <Link href={`/${slug}`} className="text-ink underline decoration-rule">
          go back
        </Link>
        .
      </p>
    </ConsolePage>
  );
}
