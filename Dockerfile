# --- frontend ---
FROM node:24-slim AS web
WORKDIR /web
COPY frontend/package.json frontend/package-lock.json ./
RUN npm ci
COPY frontend/ ./
RUN npm run build

# --- backend ---
FROM rust:1-slim-bookworm AS api
WORKDIR /app
COPY backend/Cargo.toml backend/Cargo.lock ./
# Cache dependencies
RUN mkdir src && echo "fn main() {}" > src/main.rs && echo "" > src/lib.rs && cargo build --release && rm -rf src
COPY backend/ ./
RUN touch src/main.rs src/lib.rs && cargo build --release

# --- runtime ---
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 app
COPY --from=api /app/target/release/qarzdaftar /usr/local/bin/qarzdaftar
COPY --from=web /web/dist /srv/web
# PORT is the listen port (0.0.0.0:$PORT); Render overrides it, Compose/Caddy use 8090.
ENV PORT=8090 STATIC_DIR=/srv/web COOKIE_SECURE=true RUST_LOG=info,tower_http=info,sqlx=warn
USER app
EXPOSE 8090
CMD ["qarzdaftar"]
