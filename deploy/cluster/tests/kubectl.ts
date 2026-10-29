/**
 * A thin kubectl wrapper for the cluster tests.
 *
 * Shelling out rather than using a Kubernetes client: these tests assert what the
 * cluster actually does with a manifest, and the fewer layers between the YAML and
 * the API server, the fewer places a passing test can be lying.
 */

import { resolve } from "node:path";

const ROOT = resolve(import.meta.dir, "../../..");
const KUBECTL = resolve(ROOT, ".bin/kubectl");
const CONTEXT = process.env["RYOKAI_KUBE_CONTEXT"] ?? "k3d-ryokai";

export interface Run {
  readonly code: number;
  readonly stdout: string;
  readonly stderr: string;
}

export async function kubectl(args: string[], stdin?: string): Promise<Run> {
  const proc = Bun.spawn([KUBECTL, "--context", CONTEXT, ...args], {
    ...(stdin === undefined ? {} : { stdin: new TextEncoder().encode(stdin) }),
    stdout: "pipe",
    stderr: "pipe",
  });

  const [stdout, stderr, code] = await Promise.all([
    new Response(proc.stdout).text(),
    new Response(proc.stderr).text(),
    proc.exited,
  ]);

  return { code, stdout, stderr };
}

export async function apply(manifest: string): Promise<Run> {
  return kubectl(["apply", "-f", "-"], manifest);
}

export async function clusterIsReachable(): Promise<boolean> {
  const result = await kubectl(["get", "--raw", "/readyz"]);
  return result.code === 0;
}

/** Waits for a condition, returning false on timeout rather than throwing. */
export async function waitFor(args: string[], timeout = "120s"): Promise<boolean> {
  const result = await kubectl([...args, `--timeout=${timeout}`]);
  return result.code === 0;
}

/**
 * Runs a one-shot curl pod and reports whether it connected.
 *
 * `--max-time` matters: a denied connection is dropped rather than refused, so the
 * client hangs until something gives up. Without a bound, "blocked" and "still
 * waiting" look the same and the test either stalls or passes by accident.
 */
export async function curlFrom(
  namespace: string,
  url: string,
  seconds = 5,
): Promise<{ connected: boolean; output: string }> {
  // Tried twice, because `kubectl run --attach` races the container it is attaching
  // to: a curl that connects, prints a page and exits can be gone before the attach
  // lands, and the result comes back as a success with no output at all. A curl that
  // genuinely reached a web server always prints something, so "connected and silent"
  // is never an answer about the network — it is the harness having missed it.
  for (let attempt = 0; ; attempt += 1) {
    const result = await probe(namespace, url, seconds);

    if (!result.connected || result.output !== "" || attempt === 1) return result;
  }
}

async function probe(
  namespace: string,
  url: string,
  seconds: number,
): Promise<{ connected: boolean; output: string }> {
  const name = `probe-${Math.random().toString(36).slice(2, 8)}`;

  const result = await kubectl([
    "run",
    name,
    "--namespace",
    namespace,
    "--image=curlimages/curl:8.11.1",
    "--restart=Never",
    "--attach",
    "--rm",
    "--quiet",
    "--command",
    "--",
    "curl",
    "--silent",
    "--show-error",
    "--max-time",
    String(seconds),
    url,
  ]);

  // kubectl run --attach surfaces the pod's exit code as its own, so a non-zero code
  // is curl's verdict rather than a problem with the test harness.
  return { connected: result.code === 0, output: `${result.stdout}${result.stderr}`.trim() };
}
