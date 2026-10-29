"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { del, post } from "@/lib/api.ts";
import { cedis, computeRatePerMinute } from "@/lib/money.ts";
import { timeAgo } from "@/lib/when.ts";

export interface DatastoreRow {
  readonly id: string;
  readonly name: string;
  readonly engine: string;
  readonly status: string;
  readonly explanation: string;
  readonly size: string;
  readonly variable: string;
  readonly failureReason: string | null;
  /** ISO strings: this crosses into a client component. */
  readonly earliestRestore: string | null;
  readonly backupCount: number;
}

export interface RestoreRow {
  readonly id: string;
  readonly sourceName: string;
  readonly targetName: string;
  readonly recoveryTarget: string;
  readonly startedAt: string;
  readonly completedAt: string | null;
  readonly failureReason: string | null;
}

/** 30 days of minutes, to quote a database the way the price list quotes compute. */
const MINUTES_PER_MONTH = 43_200n;

/**
 * The databases an environment has, and the way back to a moment before something
 * went wrong.
 *
 * The connection string is never shown. It arrives in the environment, which is the
 * only place it is useful, and putting it on a page turns a credential scoped to one
 * namespace into one that has been read and copied. What is shown instead is the name
 * of the variable it arrives as, which is the thing a developer actually needs.
 */
export function DatastorePanel({
  workspace,
  environmentId,
  datastores,
  restores,
  canManage,
}: {
  workspace: string;
  environmentId: string;
  datastores: readonly DatastoreRow[];
  restores: readonly RestoreRow[];
  canManage: boolean;
}) {
  const router = useRouter();
  const [adding, setAdding] = useState(false);
  const [restoring, setRestoring] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);

  const base = `/api/workspaces/${workspace}/environments/${environmentId}/datastores`;

  async function run(work: () => Promise<{ ok: boolean; error?: { message: string } }>) {
    setProblem(null);
    setBusy(true);

    const result = await work();

    setBusy(false);

    if (result.ok) {
      setAdding(false);
      setRestoring(null);
      router.refresh();
      return;
    }

    setProblem(result.error?.message ?? "That did not work.");
  }

  return (
    <div>
      <div className="flex flex-wrap items-baseline justify-between gap-4">
        <h2 className="text-2xl">Databases</h2>
        {canManage && !adding && (
          <button type="button" onClick={() => setAdding(true)} className="text-link text-sm">
            Add a database
          </button>
        )}
      </div>

      {datastores.length === 0 && !adding ? (
        <p className="mt-3 max-w-[62ch] text-base leading-relaxed text-ink-soft">
          No database yet. Ryokai creates one, keeps it backed up, and puts its
          connection string into this environment — nothing to configure and no host to
          copy anywhere.
        </p>
      ) : (
        <ul className="row-list mt-4">
          {datastores.map((datastore) => (
            <li key={datastore.id} className="bg-paper px-4 py-3.5">
              <div className="flex flex-wrap items-baseline gap-x-5 gap-y-1">
                <span className="inline-flex items-baseline gap-2">
                  <span
                    aria-hidden="true"
                    className={`inline-block h-2 w-2 translate-y-[-1px] rounded-full ${
                      datastore.status === "available"
                        ? "bg-cedi"
                        : datastore.status === "failed"
                          ? "bg-fail"
                          : "animate-pulse bg-work"
                    }`}
                  />
                  <span className="text-[0.9375rem] font-semibold">{datastore.name}</span>
                </span>

                <span className="text-sm text-ink-faint">
                  {datastore.engine} · {datastore.size} · {datastore.explanation}
                </span>

                <span className="font-mono text-[0.8125rem] text-ink-soft">
                  {datastore.variable}
                </span>

                <span className="ml-auto font-mono text-sm tabular-nums">
                  {cedis(computeRatePerMinute(datastore.size) * MINUTES_PER_MONTH)}
                  <span className="text-ink-faint"> / month</span>
                </span>
              </div>

              {datastore.failureReason !== null && (
                <p className="mt-1.5 max-w-[70ch] text-[0.8125rem] text-fail">
                  {datastore.failureReason}
                </p>
              )}

              {datastore.status === "available" && (
                <div className="mt-2 flex flex-wrap items-baseline gap-x-4 gap-y-1 text-[0.8125rem]">
                  <span className="text-ink-faint">
                    {datastore.backupCount === 0
                      ? "no backup yet"
                      : datastore.earliestRestore === null
                        ? `${datastore.backupCount} backups, none still in retention`
                        : `restorable to any moment since ${timeAgo(datastore.earliestRestore)}`}
                  </span>

                  {canManage && datastore.earliestRestore !== null && (
                    <button
                      type="button"
                      onClick={() =>
                        setRestoring(restoring === datastore.id ? null : datastore.id)
                      }
                      className="text-link text-[0.8125rem]"
                    >
                      Restore to a moment
                    </button>
                  )}

                  {canManage && (
                    <button
                      type="button"
                      disabled={busy}
                      onClick={() =>
                        void run(() => del(`${base}/${datastore.id}`) as never)
                      }
                      className="text-[0.8125rem] text-ink-faint underline decoration-rule hover:text-fail"
                    >
                      Remove
                    </button>
                  )}
                </div>
              )}

              {restoring === datastore.id && (
                <RestoreForm
                  busy={busy}
                  earliest={datastore.earliestRestore}
                  onCancel={() => setRestoring(null)}
                  onSubmit={(at) =>
                    void run(
                      () =>
                        post(`${base}/${datastore.id}/restores`, {
                          recoveryTarget: at,
                        }) as never,
                    )
                  }
                />
              )}
            </li>
          ))}
        </ul>
      )}

      {adding && (
        <AddForm
          busy={busy}
          onCancel={() => setAdding(false)}
          onSubmit={(body) => void run(() => post(base, body) as never)}
        />
      )}

      {problem !== null && <p className="mt-3 text-[0.8125rem] text-fail">{problem}</p>}

      {restores.length > 0 && (
        <div className="mt-6">
          <h3 className="text-[0.9375rem] font-semibold">Restores</h3>
          <ul className="mt-2 divide-y divide-rule border-t border-rule">
            {restores.map((restore) => (
              <li key={restore.id} className="flex flex-wrap items-baseline gap-x-4 py-2">
                <span className="text-[0.9375rem]">
                  {restore.sourceName}
                  <span className="text-ink-faint"> → </span>
                  {restore.targetName}
                </span>
                <span className="text-[0.8125rem] text-ink-faint">
                  back to {new Date(restore.recoveryTarget).toLocaleString()}
                </span>
                <span
                  className={`ml-auto text-[0.8125rem] ${
                    restore.failureReason !== null
                      ? "text-fail"
                      : restore.completedAt !== null
                        ? "text-cedi"
                        : "text-work"
                  }`}
                >
                  {restore.failureReason !== null
                    ? restore.failureReason
                    : restore.completedAt !== null
                      ? `restored ${timeAgo(restore.completedAt)}`
                      : "restoring…"}
                </span>
              </li>
            ))}
          </ul>
        </div>
      )}
    </div>
  );
}

/** Asking for a database. Three choices, and a sensible answer to all of them. */
function AddForm({
  busy,
  onCancel,
  onSubmit,
}: {
  busy: boolean;
  onCancel: () => void;
  onSubmit: (body: { name: string; engine: string; size: string }) => void;
}) {
  const [name, setName] = useState("main");
  const [engine, setEngine] = useState("postgres");
  const [size, setSize] = useState("nano");

  return (
    <form
      className="plate mt-4 bg-paper p-5"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit({ name, engine, size });
      }}
    >
      <div className="grid gap-4 sm:grid-cols-3">
        <label className="block">
          <span className="block text-[0.8125rem] text-ink-soft">Name</span>
          <input
            value={name}
            onChange={(event) => setName(event.target.value)}
            className="control mt-1 w-full"
            pattern="[a-z][a-z0-9_]{0,38}[a-z0-9]"
            required
          />
          <span className="mt-1 block text-[0.75rem] text-ink-faint">
            Arrives as {name.toUpperCase()}_
            {engine === "valkey" ? "REDIS_URL" : "DATABASE_URL"}
          </span>
        </label>

        <label className="block">
          <span className="block text-[0.8125rem] text-ink-soft">Engine</span>
          <select
            value={engine}
            onChange={(event) => setEngine(event.target.value)}
            className="control mt-1 w-full"
          >
            <option value="postgres">PostgreSQL</option>
            <option value="valkey">Valkey</option>
          </select>
        </label>

        <label className="block">
          <span className="block text-[0.8125rem] text-ink-soft">Size</span>
          <select
            value={size}
            onChange={(event) => setSize(event.target.value)}
            className="control mt-1 w-full"
          >
            {["nano", "micro", "small", "medium", "large"].map((option) => (
              <option key={option} value={option}>
                {option} — {cedis(computeRatePerMinute(option) * MINUTES_PER_MONTH)}/month
              </option>
            ))}
          </select>
        </label>
      </div>

      <p className="mt-3 max-w-[62ch] text-[0.8125rem] leading-relaxed text-ink-soft">
        Charged from the moment it can be connected to, and while the application
        sleeps — a database asleep is still holding the data.
      </p>

      <div className="mt-4 flex gap-3">
        <button type="submit" disabled={busy} className="btn btn--solid h-9">
          {busy ? "Creating…" : "Create database"}
        </button>
        <button type="button" onClick={onCancel} className="btn btn--ghost h-9">
          Cancel
        </button>
      </div>
    </form>
  );
}

/**
 * Choosing a moment to go back to.
 *
 * A free moment rather than a list of backups, because that is what continuous
 * archiving actually offers: any second since the oldest backup still in retention.
 * Offering a list would be describing the mechanism instead of the capability.
 */
function RestoreForm({
  busy,
  earliest,
  onCancel,
  onSubmit,
}: {
  busy: boolean;
  earliest: string | null;
  onCancel: () => void;
  onSubmit: (at: string) => void;
}) {
  // Defaults to an hour ago: whatever went wrong usually went wrong recently, and a
  // default of "now" would restore the damage.
  const [at, setAt] = useState(() =>
    new Date(Date.now() - 60 * 60 * 1000).toISOString().slice(0, 16),
  );

  return (
    <form
      className="mt-3 border-t border-rule pt-3"
      onSubmit={(event) => {
        event.preventDefault();
        onSubmit(new Date(at).toISOString());
      }}
    >
      <p className="max-w-[62ch] text-[0.8125rem] leading-relaxed text-ink-soft">
        The database is rebuilt as it was at the moment you choose, into a{" "}
        <b>new database alongside this one</b>. Nothing here is overwritten, so if the
        moment turns out to be wrong you still have both.
      </p>

      <div className="mt-3 flex flex-wrap items-end gap-3">
        <label className="block">
          <span className="block text-[0.75rem] text-ink-soft">Go back to</span>
          <input
            type="datetime-local"
            value={at}
            min={earliest === null ? undefined : earliest.slice(0, 16)}
            max={new Date().toISOString().slice(0, 16)}
            onChange={(event) => setAt(event.target.value)}
            className="control mt-1"
            required
          />
        </label>

        <button type="submit" disabled={busy} className="btn btn--solid h-9">
          {busy ? "Starting…" : "Restore"}
        </button>
        <button type="button" onClick={onCancel} className="btn btn--ghost h-9">
          Cancel
        </button>
      </div>
    </form>
  );
}
