# Multi-stage static build for hallway-relay (~8 MB distroless image, non-root)
# Build from the repository root:
#   docker build -f deploy/relay/Dockerfile -t hallway-relay .

FROM rust:1.95-slim-bookworm AS builder
WORKDIR /src

# Build only the relay crate and its protocol dependency.
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY apps ./apps
COPY xtask ./xtask

RUN cargo build --release --locked -p hallway-relay --bin hallway-relay

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=builder /src/target/release/hallway-relay /usr/local/bin/hallway-relay

ENV RELAY_LISTEN=0.0.0.0:8080
EXPOSE 8080

USER nonroot:nonroot
ENTRYPOINT ["/usr/local/bin/hallway-relay"]
