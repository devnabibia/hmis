FROM rust:1-bookworm AS build
RUN rustup target add wasm32-unknown-unknown && cargo install wasm-bindgen-cli --version 0.2.100 --locked
WORKDIR /app
COPY . .
RUN cargo build --release --locked --target wasm32-unknown-unknown \
 && wasm-bindgen --target web --weak-refs --no-typescript --out-dir static/pkg target/wasm32-unknown-unknown/release/hmis_web.wasm

FROM caddy:2
COPY Caddyfile /etc/caddy/Caddyfile
COPY --from=build /app/static /srv
