import type { NextConfig } from "next";

const config: NextConfig = {
  reactStrictMode: true,
  // The workers, not the web tier, hold the cluster credentials. Nothing in this app
  // should ever need them, and an accidental import is worth failing the build over.
  serverExternalPackages: ["postgres", "ioredis", "bcryptjs"],
  poweredByHeader: false,
};

export default config;
