"use client";

import { useEffect, useRef, useState } from "react";
import { get } from "@/lib/api.ts";

interface Line {
  readonly id: number;
  readonly pod: string;
  readonly message: string;
}

/**
 * A running application's logs.
 *
 * Opened on request rather than on page load. It is a live connection to every pod of
 * the active revision, and a project page left open in a tab should not hold one
 * indefinitely for something nobody is reading.
 */
export function RuntimeLog({
  workspace,
  environmentId,
}: {
  workspace: string;
  environmentId: string;
}) {
  const [watching, setWatching] = useState(false);
  const [lines, setLines] = useState<Line[]>([]);
  const [problem, setProblem] = useState<string | null>(null);
  const nextId = useRef(0);
  const bottom = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!watching) return;

    let stream: EventSource | null = null;
    let abandoned = false;

    const open = async (): Promise<void> => {
      const issued = await get<{ stream: { url: string } }>(
        `/api/workspaces/${workspace}/environments/${environmentId}/log-stream`,
      );

      if (abandoned) return;
      if (!issued.ok) {
        setProblem(issued.error.message);
        setWatching(false);
        return;
      }

      stream = new EventSource(issued.data.stream.url);

      stream.addEventListener("line", (event) => {
        const payload = JSON.parse((event as MessageEvent<string>).data) as {
          pod: string;
          message: string;
        };
        setLines((existing) => {
          const id = nextId.current;
          nextId.current += 1;
          // Bounded: a chatty application would otherwise grow this list until the
          // tab runs out of memory.
          const kept = [...existing, { id, pod: payload.pod, message: payload.message }];
          return kept.length > 2000 ? kept.slice(-2000) : kept;
        });
      });

      stream.addEventListener("end", (event) => {
        const payload = JSON.parse((event as MessageEvent<string>).data || "{}") as {
          reason?: string;
        };
        if (payload.reason !== undefined) setProblem(payload.reason);
        stream?.close();
        setWatching(false);
      });
    };

    void open();

    return () => {
      abandoned = true;
      stream?.close();
    };
  }, [watching, workspace, environmentId]);

  useEffect(() => {
    if (watching) bottom.current?.scrollIntoView({ block: "end" });
  }, [lines, watching]);

  return (
    <div className="mt-4">
      <div className="flex flex-wrap items-center gap-4">
        <button
          type="button"
          onClick={() => {
            setProblem(null);
            setWatching((on) => !on);
          }}
          className="border border-ink px-4 py-2 text-base transition-colors hover:bg-ink hover:text-paper-bright"
        >
          {watching ? "Stop tailing" : "Tail the logs"}
        </button>

        {watching && <span className="text-sm text-cedi">live</span>}
        {problem !== null && <span className="text-sm text-gold">{problem}</span>}
      </div>

      {lines.length > 0 && (
        <div className="plate mt-4 bg-paper-bright">
          <div className="max-h-[28rem] overflow-y-auto p-4">
            <ol className="space-y-0.5">
              {lines.map((line) => (
                <li
                  key={line.id}
                  className="whitespace-pre-wrap break-words text-sm leading-relaxed"
                >
                  {/* The pod's suffix, so several replicas can be told apart without
                      the full name taking up half the line. */}
                  <span className="mr-2 text-ink-faint">{line.pod}</span>
                  {line.message}
                </li>
              ))}
            </ol>
            <div ref={bottom} />
          </div>
        </div>
      )}
    </div>
  );
}
