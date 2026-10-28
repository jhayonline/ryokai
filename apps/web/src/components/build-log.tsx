"use client";

import { useEffect, useRef, useState } from "react";
import { get } from "@/lib/api.ts";

export interface LogLine {
  readonly sequence: number;
  readonly stream: string;
  readonly message: string;
}

type Source = "streaming" | "polling" | "finished";

/**
 * The build log.
 *
 * Streamed from the log service over server-sent events, which is what makes a build
 * feel live rather than refreshed. If that service cannot be reached the component
 * falls back to polling the API — the dashboard should not lose a feature because a
 * separate process is down, and the fallback is the endpoint that existed before the
 * stream did.
 *
 * Either way the cursor is a sequence number. During a build most lines share a
 * millisecond, so a timestamp cursor silently skips them.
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
  const [source, setSource] = useState<Source>(follow ? "streaming" : "finished");
  const cursor = useRef(initialLines.at(-1)?.sequence ?? -1);
  const bottom = useRef<HTMLDivElement | null>(null);

  const append = (arriving: LogLine[]): void => {
    const fresh = arriving.filter((line) => line.sequence > cursor.current);
    if (fresh.length === 0) return;
    cursor.current = fresh[fresh.length - 1]?.sequence ?? cursor.current;
    setLines((existing) => [...existing, ...fresh]);
  };

  // The stream.
  useEffect(() => {
    if (source !== "streaming") return;

    let stream: EventSource | null = null;
    let abandoned = false;

    const open = async (): Promise<void> => {
      // The URL is minted by the API, which checks the capability; this component
      // never assembles one.
      const issued = await get<{ stream: { url: string } }>(
        `/api/workspaces/${workspace}/deployments/${deploymentId}/log-stream`,
      );

      if (abandoned) return;
      if (!issued.ok) {
        setSource("polling");
        return;
      }

      stream = new EventSource(issued.data.stream.url);

      stream.addEventListener("lines", (event) => {
        const payload = JSON.parse((event as MessageEvent<string>).data) as {
          lines: LogLine[];
        };
        append(payload.lines);
      });

      stream.addEventListener("end", () => {
        stream?.close();
        setSource("finished");
      });

      stream.addEventListener("error", () => {
        // EventSource reconnects by itself, so this fires on ordinary blips too.
        // Falling back only once the connection is actually closed avoids abandoning
        // a stream that is about to recover.
        if (stream?.readyState === EventSource.CLOSED) {
          setSource("polling");
        }
      });
    };

    void open();

    return () => {
      abandoned = true;
      stream?.close();
    };
  }, [workspace, deploymentId, source]);

  // The fallback.
  useEffect(() => {
    if (source !== "polling") return;

    let cancelled = false;

    const poll = async (): Promise<void> => {
      const result = await get<{ lines: LogLine[]; cursor: number }>(
        `/api/workspaces/${workspace}/deployments/${deploymentId}/log?after=${cursor.current}`,
      );
      if (cancelled || !result.ok) return;
      append(result.data.lines);
    };

    const timer = setInterval(() => void poll(), 2000);
    void poll();

    return () => {
      cancelled = true;
      clearInterval(timer);
    };
  }, [workspace, deploymentId, source]);

  useEffect(() => {
    if (source !== "finished") bottom.current?.scrollIntoView({ block: "end" });
  }, [lines, source]);

  if (lines.length === 0) {
    return (
      <p className="mt-4 text-base text-ink-soft">
        {source === "finished" ? "No output was recorded." : "Waiting for the builder…"}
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
        {/* Said plainly, because "why is this not updating" is the question a log
            viewer gets asked, and the answer is usually which of the two it is on. */}
        {source === "streaming" && <span className="text-cedi">live</span>}
        {source === "polling" && <span>refreshing every 2s</span>}
      </div>
    </div>
  );
}
