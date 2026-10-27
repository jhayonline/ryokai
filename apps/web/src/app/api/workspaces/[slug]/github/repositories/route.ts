import { availableRepositories } from "@/server/github/connect.ts";
import { requireMember, respond } from "@/server/http/guard.ts";
import { failure, ok } from "@/server/http/responses.ts";
import { GithubError } from "@/server/github/app.ts";

interface Params {
  readonly params: Promise<{ slug: string }>;
}

export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug } = await params;
    const member = await requireMember(slug, "project.create");

    try {
      const repositories = await availableRepositories(member.workspaceId, member.userId);

      return ok({
        repositories: repositories.map((repository) => ({
          id: repository.id,
          installationId: repository.installationId,
          fullName: repository.fullName,
          defaultBranch: repository.defaultBranch,
          private: repository.private,
          pushedAt: repository.pushedAt,
        })),
      });
    } catch (error) {
      // GitHub being unreachable is not this platform being broken, and the
      // difference matters to whoever is looking at the screen.
      if (error instanceof GithubError) {
        return failure("conflict", { message: error.message });
      }
      throw error;
    }
  });
}
