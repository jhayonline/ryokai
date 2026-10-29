/**
 * A deployment's status, in the vocabulary the API uses.
 *
 * The same words as the status column rather than friendlier synonyms: a developer
 * reading "building" here and `building` in the API should not have to work out
 * whether they are the same thing.
 */

/**
 * One ink per outcome.
 *
 * Failure is red and work-in-progress is blue, neither of them the amber this design
 * reserves for money still being charged — a failed build and a storage charge must
 * not look like the same kind of event.
 */
const COLOUR: Record<string, string> = {
  queued: "text-ink-faint",
  // Amber, which this design reserves for money still being charged. A sleeping
  // environment has stopped paying for compute and has not stopped paying for its
  // disk, and that is the one thing about sleep a customer must not be surprised by.
  sleeping: "text-charge",
  detecting: "text-work",
  building: "text-work",
  publishing: "text-work",
  releasing: "text-work",
  live: "text-cedi",
  running: "text-cedi",
  failed: "text-fail",
  cancelled: "text-ink-faint",
};

const IN_FLIGHT = new Set(["queued", "detecting", "building", "publishing", "releasing"]);

export function DeploymentStatus({
  status,
  framework,
}: {
  status: string;
  framework?: string | null;
}) {
  const colour = COLOUR[status] ?? "text-ink-soft";

  return (
    <span className="inline-flex items-baseline gap-2">
      <span
        aria-hidden="true"
        className={`inline-block h-2 w-2 translate-y-[-1px] rounded-full ${
          status === "failed"
            ? "bg-fail"
            : status === "sleeping"
              ? "bg-charge"
              : status === "live" || status === "running"
                ? "bg-cedi"
                : IN_FLIGHT.has(status)
                  ? "animate-pulse bg-work"
                  : "bg-ink-faint"
        }`}
      />
      <span className={`text-[0.9375rem] ${colour}`}>{status}</span>
      {framework !== null && framework !== undefined && framework !== "unknown" && (
        <span className="text-sm text-ink-faint">{framework}</span>
      )}
    </span>
  );
}
