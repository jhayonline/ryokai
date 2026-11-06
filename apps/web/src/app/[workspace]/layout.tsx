import Link from "next/link";
import type { ReactNode } from "react";
import { ResendVerification } from "@/components/resend-verification.tsx";
import { SignOutButton } from "@/components/sign-out-button.tsx";
import { WorkspaceNav } from "@/components/workspace-nav.tsx";
import { WorkspaceSwitcher } from "@/components/workspace-switcher.tsx";
import { allows, requireWorkspace } from "@/server/page-auth.ts";
import { workspacesFor } from "@/server/workspaces.ts";

/**
 * The console frame.
 *
 * A dark rail and a light workspace. Navigation lives down the side because this is
 * somewhere people stay, and a list they are reading should not take its own
 * controls off the screen as they scroll. The rail is the one dark thing on the
 * screen: it is chrome, and keeping it visibly separate from the work is what stops
 * a page of deployments from reading as part of the furniture.
 */
export default async function WorkspaceLayout({
  children,
  params,
}: {
  children: ReactNode;
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { user, workspace } = await requireWorkspace(slug);
  const choices = await workspacesFor(user.userId);

  return (
    <div className="console">
      <aside className="console__side">
        <Link href="/" className="rail-brand" aria-label="Ryokai home">
          Ryo<b>kai</b>
        </Link>

        <div className="min-w-0 flex-1 lg:flex-none">
          <WorkspaceSwitcher
            current={{ slug, name: workspace.name, role: workspace.role }}
            choices={choices.map((choice) => ({
              slug: choice.slug,
              name: choice.name,
              role: choice.role,
            }))}
          />
        </div>

        <WorkspaceNav
          slug={slug}
          showTeam={allows(workspace, "member.view")}
          showUsage={allows(workspace, "billing.view")}
          showSettings={allows(workspace, "workspace.view")}
        />

        {/* Pushed to the end of the header row on a phone and to the foot of the
            sidebar on a desktop. Hiding it below the breakpoint, as the first version
            did, left no way to sign out on a phone at all. */}
        <div className="ml-auto lg:ml-0 lg:mt-auto lg:w-full lg:border-t lg:border-rule lg:pt-3">
          <p
            className="hidden truncate px-1.5 text-[0.8125rem] text-ink-faint lg:block"
            title={user.email}
          >
            {user.email}
          </p>
          <div className="lg:mt-1 lg:px-1.5">
            <SignOutButton />
          </div>
        </div>
      </aside>

      <div className="console__main">
        {!user.emailVerified && (
          <div className="border-b border-charge/30 bg-charge-wash px-5 py-2.5 text-[0.9375rem] sm:px-8">
            <p className="flex flex-wrap items-baseline gap-x-3 gap-y-1">
              <span className="text-charge">
                Verify {user.email} to keep your account recoverable.
              </span>
              <ResendVerification />
            </p>
          </div>
        )}

        {children}
      </div>
    </div>
  );
}
