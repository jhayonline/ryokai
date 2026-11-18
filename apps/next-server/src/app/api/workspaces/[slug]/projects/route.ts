import { connectRepository } from "@/server/github/connect.ts";
import { GithubError } from "@/server/github/app.ts";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { created, failure } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

/**
 * Connects a repository: a project, its production environment, and the first
 * deployment, in one transaction.
 *
 * This is the whole of "GitHub → select repository → deploy" from the server's side.
 * Everything after it — detection, build, publish — happens in the builder.
 */
export async function POST(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug } = await params;
    const member = await requireMember(slug, "project.create");

    // Read once: a Request body is a stream and a second read gets nothing.
    const body = await readJson(request);
    const fields = new Fields(body);
    const installationId = fields.string("installationId", { pattern: /^[0-9]+$/ });
    const repositoryId = fields.string("repositoryId", { pattern: /^[0-9]+$/ });
    const fullName = fields.string("fullName", {
      max: 200,
      pattern: /^[A-Za-z0-9._-]+\/[A-Za-z0-9._-]+$/,
      patternMessage: "Expected owner/name.",
    });
    const branch = fields.string("branch", { max: 200 });
    fields.finish();

    // Optional, and defaulted rather than required: most repositories build from
    // their root, and asking about it would be a question with one answer.
    const supplied = body["rootDirectory"];
    const rootDirectory = typeof supplied === "string" ? supplied.trim() : "";

    try {
      const connected = await connectRepository(member.workspaceId, member.userId, {
        installationId,
        repositoryId,
        fullName,
        branch,
        rootDirectory,
        // One region for now. Set at creation and immutable, so it is recorded
        // explicitly rather than defaulted in the database.
        region: process.env["RYOKAI_REGION"] ?? "accra-1",
      });

      return created({ project: connected });
    } catch (error) {
      if (error instanceof GithubError) {
        return failure("conflict", { message: error.message });
      }
      throw error;
    }
  });
}
