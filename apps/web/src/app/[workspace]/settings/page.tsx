import { ConsolePage } from "@/components/console-page.tsx";
import { RenameWorkspace } from "@/components/rename-workspace.tsx";
import { SignOutEverywhere } from "@/components/sign-out-everywhere.tsx";
import { allows, requireWorkspace } from "@/server/page-auth.ts";

export const metadata = { title: "Settings" };

export default async function SettingsPage({
  params,
}: {
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  return (
    <ConsolePage title="Settings" width="prose">

      <section className="mt-8">
        <h2 className="text-lg">Workspace</h2>

        {allows(workspace, "workspace.update") ? (
          <RenameWorkspace slug={slug} name={workspace.name} />
        ) : (
          <dl className="mt-4 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 text-base">
            <dt className="text-ink-soft">Name</dt>
            <dd>{workspace.name}</dd>
          </dl>
        )}

        <dl className="rule-faint mt-6 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 pt-5 text-base">
          <dt className="text-ink-soft">Address</dt>
          <dd>
            <code className="text-ink">{slug}</code>
            <p className="mt-1 max-w-[56ch] text-sm leading-relaxed text-ink-faint">
              Fixed. It appears in your app URLs and in any DNS records you point at them,
              so renaming the workspace deliberately leaves it alone.
            </p>
          </dd>

          <dt className="text-ink-soft">Your role</dt>
          <dd>{workspace.role}</dd>
        </dl>
      </section>

      <section className="rule mt-10 pt-6">
        <h2 className="text-lg">Your account</h2>
        <dl className="mt-4 grid grid-cols-[auto_1fr] gap-x-6 gap-y-2 text-base">
          <dt className="text-ink-soft">Email</dt>
          <dd>
            {user.email}
            {!user.emailVerified && <span className="ml-2 text-sm text-charge">unverified</span>}
          </dd>
        </dl>

        <div className="mt-6">
          <SignOutEverywhere />
        </div>
      </section>
    </ConsolePage>
  );
}
