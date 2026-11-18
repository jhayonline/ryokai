import { DATASTORE_ENGINE, PROCESS_SIZE } from "@ryokai/contracts/generated";
import { readJson, requireMember, requireTrustedOrigin, respond } from "@/server/http/guard.ts";
import { created, ok } from "@/server/http/responses.ts";
import { Fields } from "@/server/http/validate.ts";
import { createDatastore, listDatastores } from "@/server/datastores.ts";

interface Params {
  readonly params: Promise<{ slug: string; environmentId: string }>;
}

export async function GET(_request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "environment.view");

    const datastores = await listDatastores(member.workspaceId, member.userId, environmentId);

    return ok({ datastores });
  });
}

/**
 * Asks for a database.
 *
 * Gated on billing rather than deploy: a database is a standing charge for as long as
 * it exists, and somebody who may ship code is not necessarily somebody who may
 * commit the workspace to spending.
 */
export async function POST(request: Request, { params }: Params): Promise<Response> {
  return respond(async () => {
    requireTrustedOrigin(request);

    const { slug, environmentId } = await params;
    const member = await requireMember(slug, "billing.manage");

    const fields = new Fields(await readJson(request));

    // The same shape the database enforces, checked here so the customer gets a
    // sentence rather than a constraint violation.
    const name = fields.string("name", {
      pattern: /^[a-z][a-z0-9_]{0,38}[a-z0-9]$/,
      patternMessage:
        "Lowercase letters, digits and underscores, starting with a letter. Two to forty characters.",
    });

    const engine = fields.string("engine", {
      pattern: new RegExp(`^(${DATASTORE_ENGINE.join("|")})$`),
      patternMessage: `Expected one of ${DATASTORE_ENGINE.join(", ")}.`,
    });

    const size = fields.string("size", {
      pattern: new RegExp(`^(${PROCESS_SIZE.join("|")})$`),
      patternMessage: `Expected one of ${PROCESS_SIZE.join(", ")}.`,
    });

    fields.finish();

    const datastore = await createDatastore(
      member.workspaceId,
      member.userId,
      environmentId,
      name,
      engine,
      size,
    );

    return created({ datastore });
  });
}
