FROM docker.io/library/rust:1-bookworm AS build
WORKDIR /src
COPY . .
RUN sed -i 's|, "crates/desktop"||' Cargo.toml && cargo build --release -p cognicon-server && mkdir /data

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/cognicon-server /cognicon-server
COPY --from=build --chown=nonroot:nonroot /data /data
# The root is read-only, so temporary copies go to the volume.
ENV DATA_DIR=/data TMPDIR=/data
VOLUME /data
EXPOSE 8443
ENTRYPOINT ["/cognicon-server"]
