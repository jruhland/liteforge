FROM node:22-alpine AS web-builder
RUN corepack enable
WORKDIR /web
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml tsconfig.json vite.web.config.ts ./
COPY scripts ./scripts
COPY public ./public
COPY src ./src
RUN pnpm install --frozen-lockfile && pnpm build:web

FROM rust:1-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /build
COPY crates/combat-log ./crates/combat-log
COPY crates/addon-client ./crates/addon-client
COPY server/Cargo.toml server/Cargo.lock ./server/
COPY server/migrations ./server/migrations
COPY server/src ./server/src
WORKDIR /build/server
RUN cargo build --release

FROM alpine:3.21
RUN apk add --no-cache ca-certificates nodejs && mkdir -p /tmp/liteforge-cache/backups /tmp/liteforge-cache/logs /tmp/liteforge-cache/codex_batches /tmp/liteforge-cache/wtf_backups /app/web-dist
COPY --from=builder /build/server/target/release/liteforge-server /usr/local/bin/liteforge-server
COPY --from=web-builder /web/dist-web /app/web-dist
COPY --from=web-builder /web/scripts/ssr-server.mjs /app/ssr-server.mjs
ENV NODE_ENV=production
ENV LITEFORGE_BIND=0.0.0.0:8080
ENV LITEFORGE_DATA_DIR=/tmp/liteforge-cache
ENV LITEFORGE_WEB_DIST=/app/web-dist
ENV LITEFORGE_SSR_SCRIPT=/app/ssr-server.mjs
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/liteforge-server"]
