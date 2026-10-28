"use client";

import { useRouter } from "next/navigation";
import { useState } from "react";
import { get, put, type ApiFailure } from "@/lib/api.ts";

interface Row {
  readonly id: number;
  name: string;
  value: string;
  /** True until the value has been fetched; existing values are not sent to the page. */
  hidden: boolean;
}

/**
 * The environment's variables.
 *
 * Values are not shipped with the page. Each one is fetched when asked for, which is
 * what makes reading a secret a deliberate act with an audit entry behind it — and
 * means a page left open on a screen is not an environment's whole configuration.
 */
export function SecretsEditor({
  workspace,
  environmentId,
  keys,
  version,
  canRead,
  canWrite,
}: {
  workspace: string;
  environmentId: string;
  keys: string[];
  version: number;
  canRead: boolean;
  canWrite: boolean;
}) {
  const router = useRouter();
  const [rows, setRows] = useState<Row[]>(
    keys.map((name, index) => ({ id: index, name, value: "", hidden: true })),
  );
  const [nextId, setNextId] = useState(keys.length);
  const [busy, setBusy] = useState(false);
  const [saved, setSaved] = useState<string | null>(null);
  const [failure, setFailure] = useState<ApiFailure | null>(null);

  const problems = failure?.details ?? {};

  async function reveal(row: Row): Promise<void> {
    const result = await get<{ value: string }>(
      `/api/workspaces/${workspace}/environments/${environmentId}/secrets/${encodeURIComponent(row.name)}`,
    );
    if (!result.ok) {
      setFailure(result.error);
      return;
    }
    setRows((existing) =>
      existing.map((candidate) =>
        candidate.id === row.id
          ? { ...candidate, value: result.data.value, hidden: false }
          : candidate,
      ),
    );
  }

  async function save(): Promise<void> {
    // Every row has to be sent, because the API replaces the whole set — so a value
    // still hidden must be revealed first or it would be saved as empty.
    const stillHidden = rows.filter((row) => row.hidden && row.name !== "");
    if (stillHidden.length > 0) {
      setFailure({
        code: "validation_failed",
        message:
          "Show the existing values before saving, or they would be overwritten with blanks.",
      });
      return;
    }

    setBusy(true);
    setFailure(null);
    setSaved(null);

    const values: Record<string, string> = {};
    for (const row of rows) {
      if (row.name.trim() === "") continue;
      values[row.name.trim()] = row.value;
    }

    const result = await put<{ secrets: { version: number } }>(
      `/api/workspaces/${workspace}/environments/${environmentId}/secrets`,
      { values },
    );

    setBusy(false);
    if (!result.ok) {
      setFailure(result.error);
      return;
    }

    setSaved(`Saved as version ${result.data.secrets.version}.`);
    router.refresh();
  }

  return (
    <div className="mt-4">
      {failure !== null && failure.details === undefined && (
        <p role="alert" className="mb-3 border-l-2 border-charge pl-3 text-base text-charge">
          {failure.message}
        </p>
      )}

      {rows.length === 0 && (
        <p className="text-base text-ink-soft">
          None set. Anything added here is encrypted before it is stored.
        </p>
      )}

      <ul className="space-y-3">
        {rows.map((row) => (
          <li key={row.id} className="flex flex-wrap items-start gap-3">
            <div className="min-w-[12rem] flex-1">
              <input
                aria-label="Name"
                value={row.name}
                readOnly={!canWrite}
                onChange={(event) =>
                  setRows((existing) =>
                    existing.map((candidate) =>
                      candidate.id === row.id
                        ? { ...candidate, name: event.target.value }
                        : candidate,
                    ),
                  )
                }
                className={`w-full border bg-paper-bright px-3 py-2 text-base ${
                  problems[row.name] === undefined ? "border-ink" : "border-charge"
                }`}
              />
              {problems[row.name] !== undefined && (
                <p className="mt-1 text-sm text-charge">{problems[row.name]}</p>
              )}
            </div>

            <div className="min-w-[12rem] flex-1">
              {row.hidden ? (
                <button
                  type="button"
                  disabled={!canRead}
                  onClick={() => void reveal(row)}
                  className="w-full border border-ink/40 bg-paper px-3 py-2 text-left text-base text-ink-soft hover:border-ink disabled:text-ink-faint"
                >
                  {canRead ? "Show value" : "hidden"}
                </button>
              ) : (
                <input
                  aria-label="Value"
                  value={row.value}
                  readOnly={!canWrite}
                  onChange={(event) =>
                    setRows((existing) =>
                      existing.map((candidate) =>
                        candidate.id === row.id
                          ? { ...candidate, value: event.target.value }
                          : candidate,
                      ),
                    )
                  }
                  className="w-full border border-ink bg-paper-bright px-3 py-2 text-base"
                />
              )}
            </div>

            {canWrite && (
              <button
                type="button"
                onClick={() =>
                  setRows((existing) => existing.filter((candidate) => candidate.id !== row.id))
                }
                className="mt-2 text-base text-charge underline decoration-charge/40"
              >
                Remove
              </button>
            )}
          </li>
        ))}
      </ul>

      {canWrite && (
        <div className="mt-5 flex flex-wrap items-center gap-4">
          <button
            type="button"
            onClick={() => {
              setRows((existing) => [
                ...existing,
                { id: nextId, name: "", value: "", hidden: false },
              ]);
              setNextId((id) => id + 1);
            }}
            className="border border-ink px-4 py-2 text-base transition-colors hover:bg-ink hover:text-paper-bright"
          >
            Add a variable
          </button>

          <button
            type="button"
            disabled={busy}
            onClick={() => void save()}
            className="border border-ink bg-ink px-5 py-2 text-base text-paper-bright transition-colors hover:border-cedi hover:bg-cedi disabled:border-ink-faint disabled:bg-ink-faint"
          >
            {busy ? "Saving…" : "Save changes"}
          </button>

          {saved !== null && <span className="text-base text-cedi">{saved}</span>}

          {/* The most common complaint about a secrets screen is changing a value and
              finding the running app still has the old one. */}
          <span className="text-sm text-ink-faint">
            {version > 0 && `version ${version} · `}applied on the next deploy
          </span>
        </div>
      )}
    </div>
  );
}
