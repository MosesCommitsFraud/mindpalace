# Build from the root of the repository:
#   docker build -f crates/gateway/Dockerfile -t mindpalace-gateway .
FROM rust:1.92-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/palace crates/palace
COPY crates/sync crates/sync
COPY crates/link crates/link
COPY crates/gateway crates/gateway
# The PC app and its dependencies are not needed here. The versions of the rest stay as in Cargo.lock.
RUN sed -i 's|^members = .*|members = ["crates/palace", "crates/sync", "crates/link", "crates/gateway"]|' Cargo.toml \
 && cargo build --release -p mindpalace-gateway \
 && mkdir /data

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/mindpalace-gateway /usr/local/bin/gateway
COPY --from=build --chown=nonroot:nonroot /data /data
# SQLITE_TMPDIR: the rest of the container is often read-only, and compacting the database needs room
ENV GATEWAY_DATA=/data SQLITE_TMPDIR=/data
VOLUME /data
LABEL org.opencontainers.image.source="https://github.com/MosesCommitsFraud/mindpalace" \
      org.opencontainers.image.description="Encrypted sync and access to your own AI for Mindpalace devices" \
      org.opencontainers.image.licenses="MIT"
ENTRYPOINT ["/usr/local/bin/gateway"]
CMD ["serve"]
