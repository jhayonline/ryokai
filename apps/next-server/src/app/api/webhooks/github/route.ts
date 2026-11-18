import { unscoped } from "@/server/db.ts";
import { insertIgnoringDuplicate } from "@/server/http/duplicate.ts";
import { isEmptyCommit, parse, signatureIsValid } from "@/server/github/webhook.ts";
import { respond } from "@/server/http/guard.ts";
import { failure, noContent } from "@/server/http/responses.ts";

/**
 * Receives GitHub's webhooks.
 *
 * Verifies the signature and writes the event down. It deliberately does nothing
 * else: working out which environments a push affects is a read across every
 * workspace, and this tier's database role must never be able to do that. The builder
 * picks the event up and queues the deployments.
 *
 * Deliberately not wrapped in `requireTrustedOrigin`: GitHub is a cross-site caller
 * by definition, and the signature is what authenticates it.
 */
export async function POST(request: Request): Promise<Response> {
  return respond(async () => {
    // The raw bytes, before any parsing. Re-serialising a parsed body does not
    // reproduce what GitHub signed, so a handler that parses first can never verify.
    const raw = await request.text();

    if (!signatureIsValid(raw, request.headers.get("x-hub-signature-256"))) {
      // Logged because a stream of these means either a misconfigured secret or
      // somebody probing the endpoint, and both are worth knowing about.
      console.warn("[github] rejected a webhook with an invalid signature");
      return failure("forbidden", { message: "Invalid signature." });
    }

    const eventName = request.headers.get("x-github-event") ?? "";
    const deliveryId = request.headers.get("x-github-delivery") ?? "";

    if (deliveryId === "") {
      return failure("validation_failed", { message: "Missing delivery id." });
    }

    let payload: unknown;
    try {
      payload = JSON.parse(raw);
    } catch {
      return failure("validation_failed", { message: "Body was not JSON." });
    }

    const event = parse(eventName, payload);

    // Answered 204 rather than stored. GitHub sends everything the app subscribes to,
    // and a 500 on an event we do not handle teaches it to retry forever.
    if (event.kind !== "push" && event.kind !== "pull_request") return noContent();

    if (event.kind === "push") {
      if (event.deleted || event.branch === "" || isEmptyCommit(event.commit)) {
        return noContent();
      }
    } else {
      // The four actions a preview environment responds to. GitHub sends a dozen
      // more — labelled, assigned, review requested — and storing them would fill
      // the table with rows the build worker only has to skip.
      const acted = ["opened", "reopened", "synchronize", "closed"];

      if (!acted.includes(event.action) || event.branch === "" || event.number === 0) {
        return noContent();
      }
    }

    // Both shapes, flattened. A pull request carries its number, its action and
    // whether it came from a fork; a push carries none of those and leaves them null.
    const pullRequestNumber = event.kind === "pull_request" ? event.number : null;
    const action = event.kind === "pull_request" ? event.action : "";
    const fromFork = event.kind === "pull_request" ? event.fromFork : false;
    const message = event.kind === "pull_request" ? event.title : event.message;

    // Unique on the delivery id, so GitHub's own retries — including retries of our
    // 500s — cannot queue a second build for one push.
    // Not ON CONFLICT: that clause reads the arbiter index, so Postgres wants SELECT
    // on the table, and this role deliberately cannot read git_events at all. A
    // redelivery therefore raised a unique violation and answered 500 — which GitHub
    // responds to by redelivering.
    await insertIgnoringDuplicate(
      () => unscoped()`
        INSERT INTO git_events
          (provider, event_name, delivery_id, installation_id, repository_id,
           full_name, branch, commit_sha, commit_message,
           pull_request_number, action, from_fork)
        VALUES ('github', ${eventName}, ${deliveryId}, ${event.installationId},
                ${event.repositoryId}, ${event.fullName}, ${event.branch},
                ${event.commit}, ${message},
                ${pullRequestNumber}, ${action}, ${fromFork})
      `,
    );

    return noContent();
  });
}
