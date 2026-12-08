# Multi-stage static build for ArcWeave Studio (Rust WASM + Vite + Nginx)
FROM rust:1-bookworm AS wasm-builder
ARG WASM_BINDGEN_VERSION=0.2.129
WORKDIR /app

RUN rustup target add wasm32-unknown-unknown \
    && ARCH="$(uname -m)" \
    && case "$ARCH" in \
         x86_64) WB_TARGET="x86_64-unknown-linux-musl" ;; \
         aarch64) WB_TARGET="aarch64-unknown-linux-gnu" ;; \
         *) echo "Unsupported arch: $ARCH" && exit 1 ;; \
       esac \
    && curl -fsSL "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/${WASM_BINDGEN_VERSION}/wasm-bindgen-${WASM_BINDGEN_VERSION}-${WB_TARGET}.tar.gz" -o /tmp/wb.tar.gz \
    && tar -xzf /tmp/wb.tar.gz -C /tmp \
    && install -m 0755 "/tmp/wasm-bindgen-${WASM_BINDGEN_VERSION}-${WB_TARGET}/wasm-bindgen" /usr/local/bin/wasm-bindgen \
    && rm -rf /tmp/wb*

COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
RUN cargo build --release --target wasm32-unknown-unknown -p arcweave-wasm \
    && mkdir -p /app/ui/src/wasm \
    && wasm-bindgen /app/target/wasm32-unknown-unknown/release/arcweave_wasm.wasm --target web --out-dir /app/ui/src/wasm

FROM node:22-slim AS web-builder
WORKDIR /app/ui
COPY ui/package.json ui/package-lock.json ./
RUN npm ci
COPY ui/ ./
COPY --from=wasm-builder /app/ui/src/wasm ./src/wasm
RUN npm run build

FROM nginx:1.27-alpine AS runtime
COPY deploy/vps/nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=web-builder /app/ui/dist /usr/share/nginx/html
EXPOSE 80
