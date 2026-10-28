import { ConsolePage } from "@/components/console-page.tsx";
import { TeamList } from "@/components/team-list.tsx";
import { allows, requireWorkspace } from "@/server/page-auth.ts";
import { membersOf } from "@/server/workspaces.ts";

export const metadata = { title: "Team" };

export default async function TeamPage({
  params,
}: {
  params: Promise<{ workspace: string }>;
}) {
  const { workspace: slug } = await params;
  const { workspace, user } = await requireWorkspace(slug);

  const members = await membersOf(workspace.id, user.userId);

  return (
    <ConsolePage title="Team" width="prose">
      <p className="mt-3 max-w-[62ch] text-base leading-relaxed text-ink-soft">
        An observer reads. An engineer deploys and reads secret values. A maintainer runs
        the workspace. An owner also pays for it.
      </p>

      <TeamList
        slug={slug}
        currentUserId={user.userId}
        currentRole={workspace.role}
        canInvite={allows(workspace, "member.invite")}
        canChangeRole={allows(workspace, "member.change_role")}
        canRemove={allows(workspace, "member.remove")}
        members={members.map((member) => ({
          id: member.id,
          userId: member.userId,
          email: member.email,
          name: member.name,
          role: member.role,
          pending: member.acceptedAt === null,
        }))}
      />
    </ConsolePage>
  );
}
