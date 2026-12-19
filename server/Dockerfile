FROM node:22-alpine AS web-builder
RUN corepack enable
WORKDIR /web
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml tsconfig.json vite.web.config.ts index.web.html ./
COPY src ./src
RUN pnpm install --frozen-lockfile && pnpm build:web

FROM rust:1-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /app
COPY server/Cargo.toml server/Cargo.lock ./
COPY server/seed ./seed
COPY server/src ./src
RUN cargo build --release

FROM alpine:3.21
RUN apk add --no-cache ca-certificates && mkdir -p /data/backups /data/logs /app/web-dist
COPY --from=builder /app/target/release/liteforge-market-server /usr/local/bin/liteforge-market-server
COPY --from=web-builder /web/dist-web /app/web-dist
ENV LITEFORGE_BIND=0.0.0.0:8080
ENV LITEFORGE_DATA_DIR=/data
ENV LITEFORGE_WEB_DIST=/app/web-dist
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/liteforge-market-server"]
