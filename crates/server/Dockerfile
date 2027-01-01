# Build from the root of the repository:
#   docker build -f crates/server/Dockerfile -t groschen-server .
FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates/model crates/model
COPY crates/link crates/link
COPY crates/reading crates/reading
COPY crates/server crates/server
# only for the tests, but cargo wants to see them
COPY crates/client crates/client
COPY crates/samples crates/samples
# The app is not needed here; the versions of the rest stay as in Cargo.lock.
RUN cargo build --release -p groschen-server && mkdir /data

# Only with --target worst, for CI: reads the files that need the most memory.
FROM build AS worst
RUN cargo build --release -p groschen-server -p groschen-reading --example worst

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/groschen-server /usr/local/bin/groschen-server
COPY --from=build --chown=nonroot:nonroot /data /data
# SQLITE_TMPDIR: the rest of the container is often read-only
ENV GROSCHEN_DATA=/data SQLITE_TMPDIR=/data
VOLUME /data
LABEL org.opencontainers.image.source="https://github.com/MosesCommitsFraud/groschen" \
      org.opencontainers.image.description="Server for Groschen: receipts, people and your own AI" \
      org.opencontainers.image.licenses="MIT"
ENTRYPOINT ["/usr/local/bin/groschen-server"]
CMD ["serve"]
