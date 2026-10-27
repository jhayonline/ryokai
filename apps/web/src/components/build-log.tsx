"use client";

import { useEffect, useRef, useState } from "react";

export interface LogLine {
  readonly sequence: number;
  readonly stream: string;
  readonly message: string;
}

/**
 * The build log, followed while the build is running.
 *
 * Polled by sequence number rather than by time: during a build most lines share a
 * millisecond, so a timestamp cursor silently skips them. Live streaming over one
 * connection arrives with the log service in a later phase; the cursor is the same
 * either way, so switching does not change this component's contract.
 */
export function BuildLog({
  workspace,
  deploymentId,
  initialLines,
  follow,
}: {
  workspace: string;
  deploymentId: string;
  initialLines: LogLine[];
  follow: boolean;
}) {
  const [lines, setLines] = useState<LogLine[]>(initialLines);
  const [following, setFollowing] = useState(follow);
  const cursor = useRef(initialLines.at(-1)?.sequence ?? -1);
  const bottom = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!following) return;

    let cancelled = false;

    const poll = async (): Promise<void> => {
      const response = await fetch(
        `/api/workspaces/${workspace}/deployments/${deploymentId}/log?after=${cursor.current}`,
        { credentials: "same-origin" },
      ).catch(() => null);

      if (cancelled || response === null || !response.ok) return;

      const body = (await response.json()) as { lines: LogLine[]; cursor: number };
      if (body.lines.length > 0) {
        cursor.current = body.cursor;
        setLines((existing) => [...existing, ...body.lines]);
      }
    };

    // Two seconds: fast enough that a build feels live, slow enough that a long build
    // is not a thousand requests.
    const timer = setInterval(() => void poll(), 2000);
    void poll();

    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [workspace, deploymentId, following]);

  useEffect(() => {
    if (following) bottom.current?.scrollIntoView({ block: "end" });
  }, [lines, following]);

  if (lines.length === 0) {
    return (
      <p className="mt-4 text-base text-ink-soft">
        {following ? "Waiting for the builder…" : "No output was recorded."}
      </p>
    );
  }

  return (
    <div className="mt-4">
      <div className="plate bg-paper-bright">
        <div className="max-h-[32rem] overflow-y-auto p-4">
          <ol className="space-y-0.5">
            {lines.map((line) => (
              <li
                key={line.sequence}
                className={`whitespace-pre-wrap break-words text-sm leading-relaxed ${
                  line.stream === "platform"
                    ? "text-plate"
                    : line.stream === "stderr"
                      ? "text-charge"
                      : "text-ink"
                }`}
              >
                {line.message}
              </li>
            ))}
          </ol>
          <div ref={bottom} />
        </div>
      </div>

      <div className="mt-2 flex items-baseline gap-4 text-sm text-ink-faint">
        <span>{lines.length} lines</span>
        {follow && (
          <button
            type="button"
            onClick={() => setFollowing((on) => !on)}
            className="text-ink-soft underline decoration-ink/30 hover:text-ink"
          >
            {following ? "Stop following" : "Follow"}
          </button>
        )}
      </div>
    </div>
  );
}
