import { queueDeployment } from "@/server/deployments.ts";
import { requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { created, rateLimited } from "@/server/http/responses.ts";
import { consume } from "@/server/rate-limit.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string }>;
}

/** Deploys an environment now. */
export async function POST(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "environment.deploy");

    // Builds cost money and hold a slot in a shared quota, so the trigger is limited
    // per environment rather than per user.
    const limit = await consume("mutation", `deploy:${environmentId}`);
    if (!limit.allowed) return rateLimited(limit.retryAfterSeconds);

    const result = await queueDeployment(
      member.workspaceId,
      member.userId,
      environmentId,
      "manual",
    );

    return created({
      deployment: { id: result.deploymentId },
      // Reported so the dashboard can say "the previous build was cancelled" rather
      // than appearing to lose one.
      supersededDeployments: result.superseded,
    });
  });
}
