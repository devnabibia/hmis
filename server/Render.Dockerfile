FROM rust:1-bookworm AS api-build
WORKDIR /app
COPY server/Cargo.toml server/Cargo.lock ./
COPY server/src ./src
RUN cargo build --release --locked

FROM rust:1-bookworm AS web-build
RUN rustup target add wasm32-unknown-unknown && cargo install wasm-bindgen-cli --version 0.2.100 --locked
WORKDIR /app
COPY web/ ./
RUN cargo build --release --locked --target wasm32-unknown-unknown \
 && wasm-bindgen --target web --weak-refs --no-typescript --out-dir static/pkg target/wasm32-unknown-unknown/release/hmis_web.wasm

FROM caddy:2 AS caddy-binary

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates postgresql-client gosu \
    && rm -rf /var/lib/apt/lists/*
WORKDIR /app
COPY --from=api-build /app/target/release/hmis-server /usr/local/bin/hmis-server
COPY --from=web-build /app/static /srv
COPY --from=caddy-binary /usr/bin/caddy /usr/bin/caddy
COPY db/ /app/db/
COPY server/entrypoint.sh /usr/local/bin/entrypoint.sh
COPY web/Caddyfile /etc/caddy/Caddyfile
RUN chmod 0755 /usr/local/bin/entrypoint.sh
EXPOSE 10000
ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
