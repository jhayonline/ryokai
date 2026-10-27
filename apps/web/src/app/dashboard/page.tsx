import { redirect } from "next/navigation";
import { requireUser } from "@/server/page-auth.ts";
import { workspacesFor } from "@/server/workspaces.ts";

/**
 * Where sign-in lands.
 *
 * Which workspace to open is a server-side question — it depends on membership — so
 * the browser is not asked to work it out. This page exists only to answer it and get
 * out of the way.
 */
export default async function DashboardPage() {
  const user = await requireUser();
  const workspaces = await workspacesFor(user.userId);

  const first = workspaces[0];

  // Every account is created with a workspace, so an empty list means the person was
  // removed from the last one they had. Sending them to sign-up would be wrong — they
  // have an account — so they land on a page that explains the situation.
  if (first === undefined) redirect("/dashboard/no-workspace");

  redirect(`/${first.slug}`);
}
