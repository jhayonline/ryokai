# The workers, in one image. `capture` has its own (workers/capture/Dockerfile),
# because it carries a browser the others have no use for.
#
# Built from the repository root:
#
#   docker build -f workers/Dockerfile -t ryokai/workers .
#
# One image rather than eight because they share every dependency and differ only in
# which binary runs. Each Deployment names its own with `command`, so what separates
# them in the cluster is the service account, the database role and the secrets they
# are given — not the filesystem. Those are the boundaries that matter; shipping
# conductor a copy of git it never calls is not one of them.

FROM rust:1.90-bookworm AS build
WORKDIR /repo

# Manifests and empty sources first, so the dependency build is a cached layer that
# survives every change to the workers' own code. Cargo wants a crate root to exist
# before it will resolve a workspace.
COPY workers/Cargo.toml workers/Cargo.lock workers/
COPY workers/shared/Cargo.toml workers/shared/
COPY workers/conductor/Cargo.toml workers/conductor/
COPY workers/forge/Cargo.toml workers/forge/
COPY workers/releaser/Cargo.toml workers/releaser/
COPY workers/relay/Cargo.toml workers/relay/
COPY workers/meter/Cargo.toml workers/meter/
COPY workers/treasury/Cargo.toml workers/treasury/
COPY workers/warden/Cargo.toml workers/warden/
COPY workers/steward/Cargo.toml workers/steward/
COPY workers/lens/Cargo.toml workers/lens/
COPY workers/capture/Cargo.toml workers/capture/
RUN mkdir -p workers/shared/src && echo "" > workers/shared/src/lib.rs && \
    for crate in conductor forge releaser relay meter treasury warden steward lens capture; do \
      mkdir -p "workers/$crate/src" && \
      echo "fn main() {}" > "workers/$crate/src/main.rs"; \
    done && \
    cargo build --release --manifest-path workers/Cargo.toml --locked && \
    find workers/target/release -maxdepth 1 -name 'ryokai-*' -delete

COPY workers workers
# Cargo decides by mtime, and the placeholder sources above are newer than the real
# ones a COPY just restored. Touching them is what makes the real build happen.
RUN find workers -name '*.rs' -exec touch {} + && \
    cargo build --release --manifest-path workers/Cargo.toml --locked

FROM debian:bookworm-slim AS runtime

# ca-certificates for TLS to Postgres, the Kubernetes API, the registry and the
# payment provider — everything here speaks rustls, so there is no OpenSSL to carry.
# git because forge shallow-clones a customer's repository; it is the only external
# command any worker runs.
RUN apt-get update \
  && apt-get install --no-install-recommends --yes ca-certificates git \
  && rm -rf /var/lib/apt/lists/*

RUN groupadd --gid 1001 ryokai && useradd --uid 1001 --gid ryokai --create-home ryokai

COPY --from=build /repo/workers/target/release/ryokai-conductor /usr/local/bin/
COPY --from=build /repo/workers/target/release/ryokai-forge /usr/local/bin/
COPY --from=build /repo/workers/target/release/ryokai-releaser /usr/local/bin/
COPY --from=build /repo/workers/target/release/ryokai-relay /usr/local/bin/
COPY --from=build /repo/workers/target/release/ryokai-meter /usr/local/bin/
COPY --from=build /repo/workers/target/release/ryokai-treasury /usr/local/bin/
COPY --from=build /repo/workers/target/release/ryokai-warden /usr/local/bin/
COPY --from=build /repo/workers/target/release/ryokai-steward /usr/local/bin/
COPY --from=build /repo/workers/target/release/ryokai-lens /usr/local/bin/

USER ryokai

# No default. Every worker holds different credentials and does different damage, so
# a container started without being told which one to be should fail rather than pick.
ENTRYPOINT []
CMD ["/bin/sh", "-c", "echo 'Name a worker: ryokai-conductor, ryokai-forge, ryokai-releaser, ryokai-relay, ryokai-meter, ryokai-treasury, ryokai-warden, ryokai-steward or ryokai-lens.' >&2; exit 1"]
