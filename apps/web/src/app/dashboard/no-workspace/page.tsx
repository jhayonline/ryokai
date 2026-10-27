import { AuthShell } from "@/components/auth-shell.tsx";
import { SignOutButton } from "@/components/sign-out-button.tsx";
import { requireUser } from "@/server/page-auth.ts";

export const metadata = { title: "No workspace" };

export default async function NoWorkspacePage() {
  const user = await requireUser();

  return (
    <AuthShell
      title="You are not in a workspace"
      intro={`${user.email} has an account, but no workspace. Someone with an invitation can add you to theirs, or you can start a new one.`}
    >
      <div className="mt-7">
        <SignOutButton label="Sign out" />
      </div>
    </AuthShell>
  );
}
