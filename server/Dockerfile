FROM rust:1-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release

FROM alpine:3.21
RUN apk add --no-cache ca-certificates && mkdir -p /data/backups
COPY --from=builder /app/target/release/liteforge-market-server /usr/local/bin/liteforge-market-server
ENV LITEFORGE_BIND=0.0.0.0:8080
ENV LITEFORGE_DATA_DIR=/data
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/liteforge-market-server"]
