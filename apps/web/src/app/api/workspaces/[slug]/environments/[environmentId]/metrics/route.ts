import { environmentMetrics, WINDOWS, type Window } from "@/server/metrics.ts";
import { requireMember, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string }>;
}

export async function GET(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "environment.view");

    const requested = new URL(request.url).searchParams.get("window") ?? "1h";
    // Clamped to the offered windows rather than passed through: the value becomes
    // part of a query expression, and an arbitrary one is both a wide open door and a
    // way to ask the metrics store for something expensive.
    const window: Window = requested in WINDOWS ? (requested as Window) : "1h";

    const metrics = await environmentMetrics(
      member.workspaceId,
      member.userId,
      environmentId,
      window,
    );

    return ok({ metrics });
  });
}
