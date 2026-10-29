"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { del, post, put } from "@/lib/api.ts";
import { timeAgo } from "@/lib/when.ts";

export interface DomainRow {
  readonly id: string;
  readonly hostname: string;
  readonly verification: string;
  readonly certificate: string;
  readonly primary: boolean;
  readonly isApex: boolean;
  /** ISO strings: this crosses into a client component. */
  readonly verifiedAt: string | null;
  readonly lastCheckedAt: string | null;
  readonly failureReason: string | null;
  readonly records: readonly {
    readonly type: string;
    readonly host: string;
    readonly value: string;
    readonly purpose: string;
  }[];
  readonly notes: readonly { readonly registrar: string; readonly note: string }[];
  readonly suggestion: string | null;
}

/**
 * Custom domains, and the records that make one work.
 *
 * Written for somebody who has this page open in one window and their registrar's
 * control panel in another. That is the whole design constraint: the records are
 * shown as a table of exactly what to type, each one copyable on its own, with the
 * reason beside it — because the commonest failure is not misunderstanding, it is
 * mistyping, and the second commonest is putting the full hostname in a field that
 * appends the domain itself.
 */
export function DomainPanel({
  workspace,
  environmentId,
  domains,
  canManage,
}: {
  workspace: string;
  environmentId: string;
  domains: readonly DomainRow[];
  canManage: boolean;
}) {
  const router = useRouter();
  const [adding, setAdding] = useState(false);
  const [input, setInput] = useState("");
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const base = `/api/workspaces/${workspace}/environments/${environmentId}/hostnames`;

  async function run(work: () => Promise<{ ok: boolean; error?: { message: string } }>) {
    setProblem(null);
    setBusy(true);

    const result = await work();

    setBusy(false);

    if (result.ok) {
      setAdding(false);
      setInput("");
      router.refresh();
      return;
    }

    setProblem(result.error?.message ?? "That did not work.");
  }

  return (
    <div>
      <div className="flex flex-wrap items-baseline justify-between gap-4">
        <h2 className="text-2xl">Domains</h2>
        {canManage && !adding && (
          <button type="button" onClick={() => setAdding(true)} className="text-link text-sm">
            Add a domain
          </button>
        )}
      </div>

      {domains.length === 0 && !adding && (
        <p className="mt-3 max-w-[62ch] text-base leading-relaxed text-ink-soft">
          This environment answers on its Ryokai address. Add your own domain and
          Ryokai will tell you the exact records to create, check for them, and issue
          a certificate once they are there.
        </p>
      )}

      {adding && (
        <form
          className="plate mt-4 bg-paper p-5"
          onSubmit={(event) => {
            event.preventDefault();
            void run(() => post(base, { hostname: input }) as never);
          }}
        >
          <label className="block">
            <span className="block text-[0.8125rem] text-ink-soft">Domain</span>
            <input
              value={input}
              onChange={(event) => setInput(event.target.value)}
              placeholder="shop.example.com"
              className="control mt-1 w-full max-w-md"
              required
            />
            <span className="mt-1 block text-[0.75rem] text-ink-faint">
              Paste it however you have it — a full URL is fine.
            </span>
          </label>

          <div className="mt-4 flex gap-3">
            <button type="submit" disabled={busy} className="btn btn--solid h-9">
              {busy ? "Adding…" : "Add domain"}
            </button>
            <button
              type="button"
              onClick={() => setAdding(false)}
              className="btn btn--ghost h-9"
            >
              Cancel
            </button>
          </div>
        </form>
      )}

      {problem !== null && <p className="mt-3 text-[0.8125rem] text-fail">{problem}</p>}

      <div className="mt-4 space-y-4">
        {domains.map((domain) => (
          <Domain
            key={domain.id}
            domain={domain}
            canManage={canManage}
            busy={busy}
            onPrimary={() => void run(() => put(`${base}/${domain.id}`) as never)}
            onRecheck={() =>
              void run(() => put(`${base}/${domain.id}`, { action: "recheck" }) as never)
            }
            onRelease={() => void run(() => del(`${base}/${domain.id}`) as never)}
            onClaimSuggestion={(hostname) =>
              void run(() => post(base, { hostname }) as never)
            }
          />
        ))}
      </div>
    </div>
  );
}

function Domain({
  domain,
  canManage,
  busy,
  onPrimary,
  onRecheck,
  onRelease,
  onClaimSuggestion,
}: {
  domain: DomainRow;
  canManage: boolean;
  busy: boolean;
  onPrimary: () => void;
  onRecheck: () => void;
  onRelease: () => void;
  onClaimSuggestion: (hostname: string) => void;
}) {
  const verified = domain.verification === "verified";
  const live = verified && domain.certificate === "issued";

  return (
    <div className="plate bg-paper">
      <div className="flex flex-wrap items-baseline gap-x-4 gap-y-1 border-b border-rule px-5 py-3.5">
        <span className="inline-flex items-baseline gap-2">
          <span
            aria-hidden="true"
            className={`inline-block h-2 w-2 translate-y-[-1px] rounded-full ${
              live
                ? "bg-cedi"
                : domain.verification === "failed"
                  ? "bg-fail"
                  : "animate-pulse bg-work"
            }`}
          />
          <span className="text-[0.9375rem] font-semibold">{domain.hostname}</span>
        </span>

        {domain.primary && (
          <span className="text-[0.75rem] text-ink-faint">canonical</span>
        )}

        <span className="text-sm text-ink-soft">
          <Progress domain={domain} />
        </span>

        {canManage && (
          <span className="ml-auto flex gap-4 text-[0.8125rem]">
            {verified && !domain.primary && (
              <button type="button" disabled={busy} onClick={onPrimary} className="text-link">
                Make canonical
              </button>
            )}
            {domain.verification === "failed" && (
              <button type="button" disabled={busy} onClick={onRecheck} className="text-link">
                Check again
              </button>
            )}
            <button
              type="button"
              disabled={busy}
              onClick={onRelease}
              className="text-ink-faint underline decoration-rule hover:text-fail"
            >
              Remove
            </button>
          </span>
        )}
      </div>

      {domain.failureReason !== null && (
        <p className="border-b border-rule px-5 py-3 text-[0.8125rem] leading-relaxed text-fail">
          {domain.failureReason}
        </p>
      )}

      {/* The records stay visible after verification. A customer who changes
          registrars, or who is asked by a colleague what the records were, should not
          have to remove the domain and re-add it to find out. */}
      <div className="px-5 py-4">
        <p className="text-[0.8125rem] text-ink-soft">
          {verified
            ? "These are the records that are in place."
            : `Add these at your registrar. ${
                domain.isApex
                  ? "This is your domain's root, so it needs address records rather than a CNAME."
                  : ""
              }`}
        </p>

        <table className="mt-3 w-full border-collapse text-[0.875rem]">
          <thead>
            <tr className="border-b border-rule text-left text-[0.75rem] text-ink-faint">
              <th scope="col" className="py-1.5 pr-4 font-medium">
                Type
              </th>
              <th scope="col" className="py-1.5 pr-4 font-medium">
                Host
              </th>
              <th scope="col" className="py-1.5 font-medium">
                Value
              </th>
            </tr>
          </thead>
          <tbody>
            {domain.records.map((record) => (
              <tr key={`${record.type}-${record.value}`} className="border-b border-rule-soft">
                <td className="py-2 pr-4 font-mono text-[0.8125rem]">{record.type}</td>
                <td className="py-2 pr-4 font-mono text-[0.8125rem] break-all">
                  {record.host}
                </td>
                <td className="py-2 font-mono text-[0.8125rem] break-all">{record.value}</td>
              </tr>
            ))}
          </tbody>
        </table>

        <ul className="mt-3 space-y-1 text-[0.75rem] text-ink-faint">
          {domain.records.map((record) => (
            <li key={`why-${record.value}`}>
              <span className="font-mono">{record.type}</span> — {record.purpose}
            </li>
          ))}
        </ul>

        {!verified && domain.notes.length > 0 && (
          <ul className="mt-4 space-y-2 border-t border-rule-soft pt-3 text-[0.75rem] leading-relaxed text-ink-soft">
            {domain.notes.map((note) => (
              <li key={`${note.registrar}-${note.note.slice(0, 16)}`}>
                <b className="text-ink">{note.registrar}:</b> {note.note}
              </li>
            ))}
          </ul>
        )}

        {domain.suggestion !== null && canManage && (
          <p className="mt-4 border-t border-rule-soft pt-3 text-[0.8125rem] text-ink-soft">
            Most people want{" "}
            <span className="font-mono text-ink">{domain.suggestion}</span> as well.{" "}
            <button
              type="button"
              disabled={busy}
              onClick={() => onClaimSuggestion(domain.suggestion as string)}
              className="text-link"
            >
              Add it
            </button>
          </p>
        )}
      </div>
    </div>
  );
}

/**
 * Where the claim has got to, in a sentence.
 *
 * Says which half is outstanding and, while waiting, when the platform last looked.
 * "Checked four minutes ago" is the difference between waiting and wondering, and
 * wondering is what produces a support ticket.
 */
function Progress({ domain }: { domain: DomainRow }) {
  if (domain.verification === "failed") {
    return <>stopped looking — correct the record, then check again</>;
  }

  if (domain.verification === "pending") {
    return (
      <>
        waiting for the TXT record
        {domain.lastCheckedAt !== null && ` · checked ${timeAgo(domain.lastCheckedAt)}`}
      </>
    );
  }

  if (domain.certificate === "issued") {
    return <>serving over HTTPS</>;
  }

  if (domain.certificate === "failed") {
    return <>verified, but the certificate could not be issued</>;
  }

  // Verified and the certificate is on its way. Worth saying what it is waiting for:
  // the authority has to reach the name, which depends on the customer's own routing
  // record as much as on us.
  return <>verified · issuing a certificate</>;
}
