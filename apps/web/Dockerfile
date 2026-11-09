# The web tier: marketing page, dashboard, API and webhooks.
#
# Built from the repository root, because the app depends on a workspace package:
#
#   docker build -f apps/web/Dockerfile -t ryokai/web .
#
# Two stages. Bun builds, because bun.lock is the lockfile this repository keeps and
# installing with anything else would resolve a different tree. Node runs, because
# Next's standalone output is a Node server and this is not the place to find out
# which of its edges Bun implements differently.

FROM oven/bun:1.4.2-debian AS build
WORKDIR /repo

# Manifests first, so a source-only change reuses the install layer.
COPY package.json bun.lock tsconfig.base.json tsconfig.json ./
COPY apps/web/package.json apps/web/
COPY packages/contracts/package.json packages/contracts/
RUN bun install --frozen-lockfile

COPY packages/contracts packages/contracts
COPY apps/web apps/web

# Required at build time: the pages that read it are prerendered, so a value that
# only appears at runtime would be baked in as empty. Everything else — the database,
# Redis, the signing keys — is read per request and must not be present here.
ARG RYOKAI_PREVIEW=""
ENV RYOKAI_PREVIEW=$RYOKAI_PREVIEW

ENV NEXT_TELEMETRY_DISABLED=1
RUN cd apps/web && bun run build

FROM node:22-bookworm-slim AS runtime
WORKDIR /app

ENV NODE_ENV=production
ENV NEXT_TELEMETRY_DISABLED=1
ENV PORT=3000
ENV HOSTNAME=0.0.0.0

# Not root, and not a uid the cluster's pod security admission has to make an
# exception for.
RUN groupadd --gid 1001 ryokai && useradd --uid 1001 --gid ryokai --create-home ryokai

# The standalone server, then the two directories it deliberately does not include:
# static assets are served from disk, and public/ is never traced because nothing
# imports it.
COPY --from=build --chown=ryokai:ryokai /repo/apps/web/.next/standalone ./
COPY --from=build --chown=ryokai:ryokai /repo/apps/web/.next/static ./apps/web/.next/static
COPY --from=build --chown=ryokai:ryokai /repo/apps/web/public ./apps/web/public

USER ryokai
EXPOSE 3000

# Liveness only. It answers without touching Postgres or Valkey, which is the point:
# a probe that fails when a dependency is down gets the pod killed and fixes nothing.
HEALTHCHECK --interval=15s --timeout=3s --start-period=20s --retries=3 \
  CMD node -e "fetch('http://127.0.0.1:3000/api/health').then(r=>process.exit(r.ok?0:1)).catch(()=>process.exit(1))"

CMD ["node", "apps/web/server.js"]
