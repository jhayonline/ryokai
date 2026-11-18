import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import type { NextConfig } from "next";

const config: NextConfig = {
  reactStrictMode: true,
  // The workers, not the web tier, hold the cluster credentials. Nothing in this app
  // should ever need them, and an accidental import is worth failing the build over.
  serverExternalPackages: ["postgres", "ioredis", "bcryptjs"],
  poweredByHeader: false,

  // Builds .next/standalone: the server plus only the dependencies the build actually
  // traced, so the container carries that rather than the whole workspace's
  // node_modules.
  output: "standalone",

  // The trace has to start at the repository root rather than here. @ryokai/contracts
  // is a workspace package resolved through a symlink that points outside apps/next-server,
  // and a trace rooted in this directory leaves it out — which fails at runtime on
  // the first import rather than at build time.
  outputFileTracingRoot: join(dirname(fileURLToPath(import.meta.url)), "..", ".."),
};

export default config;
