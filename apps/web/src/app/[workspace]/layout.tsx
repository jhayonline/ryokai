import Link from "next/link";
import type { ReactNode } from "react";
import { ResendVerification } from "@/components/resend-verification.tsx";
import { SignOutButton } from "@/components/sign-out-button.tsx";
import { WorkspaceTabs } from "@/components/workspace-tabs.tsx";
import { allows, requireWorkspace } from "@/server/page-auth.ts";

export default async function WorkspaceLayout({
  children,
  params,
}: {
  children: ReactNode;
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { user, workspace } = await requireWorkspace(slug);

  return (
    <div className="min-h-screen">
      <header className="site-masthead">
        <div className="mx-auto flex max-w-5xl flex-wrap items-baseline gap-x-6 gap-y-2 px-4 py-5 sm:px-8">
          <Link href={`/${slug}`} className="brand-mark" aria-label="Ryokai home">
            <span aria-hidden="true" className="brand-mark__glyph">
              ★
            </span>
            <span>Ryokai</span>
          </Link>
          <span className="text-base text-ink-soft">{workspace.name}</span>
          <span className="text-sm text-ink-faint">{workspace.role}</span>

          <div className="ml-auto flex items-baseline gap-5">
            <span className="hidden text-sm text-ink-faint sm:inline">{user.email}</span>
            <SignOutButton />
          </div>
        </div>

        <div className="mx-auto max-w-5xl px-4 sm:px-8">
          <WorkspaceTabs
            slug={slug}
            showTeam={allows(workspace, "member.view")}
            showUsage={allows(workspace, "billing.view")}
            showSettings={allows(workspace, "workspace.view")}
          />
        </div>
      </header>

      {!user.emailVerified && (
        <div className="border-b border-charge/60 bg-charge/10">
          <div className="mx-auto flex max-w-5xl flex-wrap items-baseline gap-x-4 gap-y-1 px-4 py-3 text-base sm:px-8">
            <p>
              Verify <span className="text-ink-soft">{user.email}</span> to keep your account
              recoverable.
            </p>
            <ResendVerification />
          </div>
        </div>
      )}

      <main className="mx-auto max-w-5xl px-4 py-10 sm:px-8">{children}</main>
    </div>
  );
}
