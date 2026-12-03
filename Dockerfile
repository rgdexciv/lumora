# Multi-stage minimal headless Lumora HTTP microservice (~2 MB final scratch image)
FROM rust:1.83-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN RUSTFLAGS="--remap-path-prefix=/root=/home -C target-feature=+crt-static" \
    cargo build --release -p lumora-server -p lumora-cli && \
    strip target/release/lumora-server target/release/lumora

FROM scratch
COPY --from=builder /src/target/release/lumora-server /lumora-server
COPY --from=builder /src/target/release/lumora /lumora
ENV LUMORA_BIND=0.0.0.0:8080
EXPOSE 8080
ENTRYPOINT ["/lumora-server"]
