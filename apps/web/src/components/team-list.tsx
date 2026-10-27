"use client";

import { MEMBER_ROLE, type MemberRole } from "@ryokai/contracts/generated";
import { useRouter } from "next/navigation";
import { useState } from "react";
import { Field, FormProblem } from "@/components/field.tsx";
import { del, patch, post, type ApiFailure } from "@/lib/api.ts";

export interface TeamMember {
  readonly id: string;
  readonly userId: string;
  readonly email: string;
  readonly name: string;
  readonly role: MemberRole;
  readonly pending: boolean;
}

const RANK: Record<MemberRole, number> = { observer: 0, engineer: 1, maintainer: 2, owner: 3 };

export function TeamList({
  slug,
  members,
  currentUserId,
  currentRole,
  canInvite,
  canChangeRole,
  canRemove,
}: {
  slug: string;
  members: TeamMember[];
  currentUserId: string;
  currentRole: MemberRole;
  canInvite: boolean;
  canChangeRole: boolean;
  canRemove: boolean;
}) {
  const router = useRouter();
  const [failure, setFailure] = useState<ApiFailure | null>(null);
  const [workingOn, setWorkingOn] = useState<string | null>(null);

  // Mirrors the rule the API enforces: nobody grants a role above their own. Shown
  // here so the dashboard does not offer an option that will come back refused.
  const grantable = MEMBER_ROLE.filter((role) => RANK[role] <= RANK[currentRole]);

  async function changeRole(member: TeamMember, role: MemberRole): Promise<void> {
    setWorkingOn(member.id);
    setFailure(null);

    const result = await patch(`/api/workspaces/${slug}/members/${member.id}`, { role });

    setWorkingOn(null);
    if (!result.ok) {
      setFailure(result.error);
      return;
    }
    router.refresh();
  }

  async function remove(member: TeamMember): Promise<void> {
    setWorkingOn(member.id);
    setFailure(null);

    const result = await del(`/api/workspaces/${slug}/members/${member.id}`);

    setWorkingOn(null);
    if (!result.ok) {
      setFailure(result.error);
      return;
    }

    // Removing yourself takes your own access with it, so there is nothing left to
    // refresh into.
    if (member.userId === currentUserId) {
      router.replace("/dashboard");
      return;
    }
    router.refresh();
  }

  return (
    <div className="mt-8">
      <FormProblem message={failure !== null && failure.details === undefined ? failure.message : null} />

      <table className="w-full border-collapse text-base">
        <thead>
          <tr className="border-b border-ink text-left">
            <th scope="col" className="py-2 pr-4 font-normal">
              Member
            </th>
            <th scope="col" className="py-2 pr-4 font-normal">
              Role
            </th>
            <th scope="col" className="py-2 font-normal" />
          </tr>
        </thead>
        <tbody>
          {members.map((member) => {
            const isSelf = member.userId === currentUserId;
            const busy = workingOn === member.id;

            return (
              <tr key={member.id} className="border-b border-ink/15 align-top">
                <td className="py-3 pr-4">
                  <span className="block">{member.name}</span>
                  <span className="block text-sm text-ink-faint">{member.email}</span>
                  {member.pending && (
                    <span className="mt-1 block text-sm text-gold">
                      Invited. No access until they set a password.
                    </span>
                  )}
                </td>

                <td className="py-3 pr-4">
                  {canChangeRole && !isSelf && RANK[member.role] <= RANK[currentRole] ? (
                    <select
                      aria-label={`Role for ${member.email}`}
                      value={member.role}
                      disabled={busy}
                      onChange={(event) => {
                        void changeRole(member, event.target.value as MemberRole);
                      }}
                      className="border border-ink bg-paper-bright px-2 py-1.5 text-base"
                    >
                      {grantable.map((role) => (
                        <option key={role} value={role}>
                          {role}
                        </option>
                      ))}
                    </select>
                  ) : (
                    <span className={isSelf ? "" : "text-ink-soft"}>
                      {member.role}
                      {isSelf && <span className="ml-2 text-sm text-ink-faint">you</span>}
                    </span>
                  )}
                </td>

                <td className="py-3 text-right">
                  {(canRemove || isSelf) && (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() => void remove(member)}
                      className="text-base text-charge underline decoration-charge/40 hover:decoration-charge disabled:text-ink-faint"
                    >
                      {isSelf ? "Leave" : "Remove"}
                    </button>
                  )}
                </td>
              </tr>
            );
          })}
        </tbody>
      </table>

      {canInvite && <InviteForm slug={slug} grantable={grantable} />}
    </div>
  );
}

function InviteForm({ slug, grantable }: { slug: string; grantable: readonly MemberRole[] }) {
  const router = useRouter();
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<ApiFailure | null>(null);
  const [invited, setInvited] = useState<string | null>(null);

  async function onSubmit(event: React.FormEvent<HTMLFormElement>): Promise<void> {
    event.preventDefault();
    setBusy(true);
    setFailure(null);
    setInvited(null);

    const form = event.currentTarget;
    const data = new FormData(form);
    const result = await post(`/api/workspaces/${slug}/members`, {
      email: data.get("email"),
      role: data.get("role"),
    });

    setBusy(false);
    if (!result.ok) {
      setFailure(result.error);
      return;
    }

    setInvited(String(data.get("email")));
    form.reset();
    router.refresh();
  }

  return (
    <form onSubmit={onSubmit} noValidate className="plate mt-10 bg-paper-bright">
      <div className="p-6">
        <h2 className="text-lg">Invite someone</h2>
        <p className="mt-2 max-w-[56ch] text-base leading-relaxed text-ink-soft">
          They get an email with a link to set a password. Until they use it they have no
          access, so an address typed wrong costs nothing.
        </p>

        <FormProblem message={failure !== null && failure.details === undefined ? failure.message : null} />

        <div className="flex flex-wrap items-end gap-4">
          <div className="min-w-[16rem] flex-1">
            <Field
              label="Email"
              name="email"
              type="email"
              required
              problem={failure?.details?.["email"]}
            />
          </div>

          <div className="mt-5">
            <label htmlFor="role" className="block text-base">
              Role
            </label>
            <select
              id="role"
              name="role"
              defaultValue="engineer"
              className="mt-2 border border-ink bg-paper-bright px-3 py-2.5 text-base"
            >
              {grantable.map((role) => (
                <option key={role} value={role}>
                  {role}
                </option>
              ))}
            </select>
          </div>

          <button
            type="submit"
            disabled={busy}
            className="mt-5 border border-ink bg-ink px-5 py-2.5 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi disabled:border-ink-faint disabled:bg-ink-faint"
          >
            {busy ? "Inviting…" : "Send invitation"}
          </button>
        </div>

        {invited !== null && <p className="mt-4 text-base text-cedi">Invited {invited}.</p>}
      </div>
    </form>
  );
}
