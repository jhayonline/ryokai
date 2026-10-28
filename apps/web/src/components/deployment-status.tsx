/**
 * A deployment's status, in the vocabulary the API uses.
 *
 * The same words as the status column rather than friendlier synonyms: a developer
 * reading "building" here and `building` in the API should not have to work out
 * whether they are the same thing.
 */

const COLOUR: Record<string, string> = {
  queued: "text-ink-faint",
  detecting: "text-plate",
  building: "text-plate",
  publishing: "text-plate",
  releasing: "text-plate",
  live: "text-cedi",
  failed: "text-charge",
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
            ? "bg-charge"
            : status === "live" || status === "releasing"
              ? "bg-cedi"
              : IN_FLIGHT.has(status)
                ? "animate-pulse bg-charge"
                : "bg-ink-faint"
        }`}
      />
      <span className={`text-base ${colour}`}>{status}</span>
      {framework !== null && framework !== undefined && framework !== "unknown" && (
        <span className="text-sm text-ink-faint">{framework}</span>
      )}
    </span>
  );
}
