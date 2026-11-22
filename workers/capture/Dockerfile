# The picture service: one Rust binary and a headless Chromium.
#
# Built from the repository root:
#
#   docker build -f workers/capture/Dockerfile -t ryokai/capture:$(git rev-parse --short HEAD) .
#
# Its own image because the browser and its fonts are a few hundred megabytes the other
# workers have no use for, and because what this pod runs (a browser loading strangers'
# pages) deserves an image with nothing else in it.

FROM rust:1.90-bookworm AS build
WORKDIR /repo
COPY workers workers
RUN cargo build --release --locked --manifest-path workers/Cargo.toml -p ryokai-capture

FROM debian:bookworm-slim AS runtime

# Chromium, and fonts so a page's text is drawn as text: Latin, the common emoji,
# and CJK, which otherwise render as empty boxes in a picture someone will look at.
RUN apt-get update \
  && apt-get install --no-install-recommends --yes \
       chromium ca-certificates \
       fonts-liberation fonts-dejavu-core fonts-noto-color-emoji fonts-noto-cjk \
  && rm -rf /var/lib/apt/lists/*

RUN groupadd --gid 1001 ryokai && useradd --uid 1001 --gid ryokai --create-home ryokai
COPY --from=build /repo/workers/target/release/ryokai-capture /usr/local/bin/

USER ryokai
ENV CAPTURE_CHROME=/usr/bin/chromium
ENTRYPOINT ["ryokai-capture"]
