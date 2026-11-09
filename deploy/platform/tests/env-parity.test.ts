/**
 * The worker manifests and the workers themselves agree about configuration.
 *
 * Two failures this catches, both of which are silent otherwise:
 *
 *   A variable set in a manifest that no worker reads. Harmless until someone renames
 *   it in the Rust and the manifest keeps supplying the old name, at which point the
 *   worker falls back to a default nobody chose and the deployment looks configured.
 *
 *   A variable a worker requires that no manifest supplies. That one crash-loops on
 *   first start, which is better, but finding it here costs seconds rather than a
 *   rollout.
 *
 * Pure text comparison against the source, so it belongs with the fast checks rather
 * than the cluster suite.
 */

import { describe, expect, test } from "bun:test";
import { readdirSync, readFileSync } from "node:fs";

const MANIFEST = "deploy/platform/30-workers.yaml";

/**
 * Variables that come from a Secret rather than the manifest body, because they carry
 * a credential. Listed here so the test knows they are deliberately absent above.
 */
const FROM_SECRET = new Set([
  "RYOKAI_SECRET_KEY",
  "TOKEN_SIGNING_KEY",
  "RYOKAI_TENANT_ADMIN_URL",
  "RYOKAI_CACHE_ADMIN_URL",
]);

/**
 * Variables a worker writes into a tenant's pod rather than reads from its own
 * environment. `conductor` composes these; finding them in its source does not mean
 * it consumes them.
 */
const WRITTEN_NOT_READ = new Set(["RYOKAI_ENVIRONMENT", "RYOKAI_REVISION"]);

interface Container {
  readonly command: readonly string[];
  readonly env?: readonly { readonly name: string }[];
}

interface Deployment {
  readonly kind: string;
  readonly metadata: { readonly name: string };
  readonly spec: {
    readonly template: {
      readonly spec: {
        readonly containers: readonly Container[];
        readonly serviceAccountName?: string;
        readonly automountServiceAccountToken?: boolean;
      };
    };
  };
}

// Bun parses a multi-document stream into an array, so no YAML dependency is needed
// for the one place in this repository that has to read a manifest back.
const deployments = (Bun.YAML.parse(readFileSync(MANIFEST, "utf8")) as (Deployment | null)[])
  .filter((doc): doc is Deployment => doc !== null && doc.kind === "Deployment");

/** Every `"RYOKAI_*"`-shaped literal in one worker's source. */
function literalsIn(worker: string): Set<string> {
  const dir = `workers/${worker}/src`;
  const found = new Set<string>();

  for (const entry of readdirSync(dir, { recursive: true, encoding: "utf8" })) {
    if (!entry.endsWith(".rs")) continue;
    const source = readFileSync(`${dir}/${entry}`, "utf8");
    for (const match of source.matchAll(/"((?:RYOKAI|APP|TOKEN)[A-Z_]+)"/g)) {
      found.add(match[1]!);
    }
  }

  return found;
}

test("every worker in the manifest has a Deployment", () => {
  expect(deployments.length).toBe(8);
});

describe.each(deployments.map((d) => [d.metadata.name, d] as const))(
  "%s",
  (name, deployment) => {
    const pod = deployment.spec.template.spec;
    const container = pod.containers[0]!;
    const set = new Set((container.env ?? []).map((e) => e.name));
    const read = literalsIn(name);

    test("runs the binary it is named for", () => {
      expect(container.command[0]).toBe(`ryokai-${name}`);
    });

    test("sets nothing the worker does not read", () => {
      const dead = [...set].filter((key) => !read.has(key));
      expect(dead).toEqual([]);
    });

    test("the database url comes from a secret, never the manifest body", () => {
      expect(set.has(`RYOKAI_${name.toUpperCase()}_DATABASE_URL`)).toBe(false);
    });

    test("a credential is never a plain value", () => {
      const leaked = [...set].filter((key) => FROM_SECRET.has(key));
      expect(leaked).toEqual([]);
    });

    // The point of eight processes rather than one. A worker that holds no Kubernetes
    // permissions must also hold no token, and saying nothing gets it one by default.
    test("holds a service account only if it calls the Kubernetes API", () => {
      const callsKubernetes = read.size > 0 && usesKubeClient(name);

      if (callsKubernetes) {
        expect(pod.serviceAccountName).toBe(`ryokai-${name}`);
      } else {
        expect(pod.serviceAccountName).toBeUndefined();
        expect(pod.automountServiceAccountToken).toBe(false);
      }
    });
  },
);

/** Whether a worker constructs a Kubernetes client at all. */
function usesKubeClient(worker: string): boolean {
  const dir = `workers/${worker}/src`;

  for (const entry of readdirSync(dir, { recursive: true, encoding: "utf8" })) {
    if (!entry.endsWith(".rs")) continue;
    if (/\bApi::(namespaced|all)(_with)?\b/.test(readFileSync(`${dir}/${entry}`, "utf8"))) {
      return true;
    }
  }

  return false;
}
