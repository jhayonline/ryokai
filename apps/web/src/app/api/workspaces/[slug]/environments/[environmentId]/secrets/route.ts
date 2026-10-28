import { complaintAbout, listKeys, replaceAll } from "@/server/secrets.ts";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { ok } from "@/server/http/responses.ts";
import { ApiError } from "@/server/http/errors.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string }>;
}

/** Names only. Knowing DATABASE_URL is set is part of understanding a deployment. */
export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "secret.list");

    const listing = await listKeys(member.workspaceId, member.userId, environmentId);

    return ok({ secrets: listing });
  });
}

/**
 * Replaces the whole set.
 *
 * Whole-set rather than per-key, because a revision points at one bundle: a partial
 * update would have to invent which version it was based on, and two people editing
 * different keys would silently lose one of the changes.
 */
export async function PUT(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "secret.write");

    const body = await readJson(request);
    const supplied = body["values"];

    if (typeof supplied !== "object" || supplied === null || Array.isArray(supplied)) {
      throw new ApiError("validation_failed", {
        message: "Expected `values` to be an object of names to values.",
      });
    }

    const values: Record<string, string> = {};
    const problems: Record<string, string> = {};

    for (const [key, value] of Object.entries(supplied)) {
      const complaint = complaintAbout(key);
      if (complaint !== null) {
        problems[key] = complaint;
        continue;
      }
      if (typeof value !== "string") {
        problems[key] = "Values must be text.";
        continue;
      }
      values[key] = value;
    }

    if (Object.keys(problems).length > 0) {
      throw new ApiError("validation_failed", { details: problems });
    }

    const saved = await replaceAll(member.workspaceId, member.userId, environmentId, values);

    return ok({
      secrets: saved,
      // Said plainly, because the most common complaint about a secrets screen is
      // changing a value and finding the running app still has the old one.
      appliesOn: "next deploy",
    });
  });
}
