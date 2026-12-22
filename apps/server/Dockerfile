FROM node:22-alpine AS web-builder
RUN corepack enable
WORKDIR /repo
COPY package.json pnpm-lock.yaml pnpm-workspace.yaml tsconfig.base.json ./
COPY packages/ui/package.json ./packages/ui/package.json
COPY apps/web/package.json ./apps/web/package.json
COPY apps/desktop/package.json ./apps/desktop/package.json
COPY apps/downloads/package.json ./apps/downloads/package.json
RUN pnpm install --frozen-lockfile --filter @liteforge/web...
COPY packages/ui ./packages/ui
COPY apps/web ./apps/web
COPY scripts/ssr-server.mjs ./scripts/ssr-server.mjs
RUN pnpm build:web

FROM rust:1-alpine AS builder
RUN apk add --no-cache musl-dev
WORKDIR /repo
COPY Cargo.toml Cargo.lock ./
COPY packages/combat-log ./packages/combat-log
COPY packages/addon-client ./packages/addon-client
COPY apps/server ./apps/server
COPY apps/desktop/src-tauri/Cargo.toml ./apps/desktop/src-tauri/Cargo.toml
RUN mkdir -p apps/desktop/src-tauri/src \
  && printf '' > apps/desktop/src-tauri/src/lib.rs \
  && printf 'fn main() {}\n' > apps/desktop/src-tauri/src/main.rs \
  && printf 'fn main() {}\n' > apps/desktop/src-tauri/build.rs
RUN cargo build --release --locked -p liteforge-server

FROM alpine:3.21
RUN apk add --no-cache ca-certificates nodejs \
  && mkdir -p /tmp/liteforge-cache/backups /tmp/liteforge-cache/logs /tmp/liteforge-cache/codex_batches /tmp/liteforge-cache/wtf_backups /app/web-dist
COPY --from=builder /repo/target/release/liteforge-server /usr/local/bin/liteforge-server
COPY --from=web-builder /repo/dist/web /app/web-dist
COPY --from=web-builder /repo/scripts/ssr-server.mjs /app/ssr-server.mjs
ENV NODE_ENV=production
ENV LITEFORGE_BIND=0.0.0.0:8080
ENV LITEFORGE_DATA_DIR=/tmp/liteforge-cache
ENV LITEFORGE_WEB_DIST=/app/web-dist
ENV LITEFORGE_SSR_SCRIPT=/app/ssr-server.mjs
EXPOSE 8080
ENTRYPOINT ["/usr/local/bin/liteforge-server"]
