import Link from "next/link";
import { allows, requireWorkspace } from "@/server/page-auth.ts";

export default async function ProjectsPage({
  params,
}: {
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { workspace } = await requireWorkspace(slug);

  return (
    <div>
      <h1 className="font-display text-3xl">Projects</h1>

      {/*
        An honest empty state. Deploying from GitHub is not built yet, and a greyed-out
        "Connect GitHub" button that does nothing would waste a click and cost trust.
        So this says where the platform is and offers the things that do work.
      */}
      <div className="plate mt-8 bg-paper-bright">
        <div className="p-6 sm:p-8">
          <h2 className="text-lg">Nothing here yet</h2>
          <p className="mt-3 max-w-[62ch] text-base leading-relaxed text-ink-soft">
            This is where your projects will appear. Connecting a repository and deploying
            it is being built now — it is the next thing to land, and it will show up on
            this page when it does.
          </p>

          <p className="rule-faint mt-6 max-w-[62ch] pt-5 text-base leading-relaxed text-ink-soft">
            In the meantime, this workspace is real: its team, its roles and its audit trail
            all work, so you can set it up before there is anything to deploy into it.
          </p>

          {allows(workspace, "member.invite") && (
            <Link
              href={`/${slug}/team`}
              className="mt-6 inline-block border border-ink bg-ink px-5 py-2.5 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi"
            >
              Add your team
            </Link>
          )}
        </div>
      </div>
    </div>
  );
}
