#!/usr/bin/env bash
set -euo pipefail

if ! command -v cargo >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi
source "$HOME/.cargo/env"
rustup target add wasm32-unknown-unknown
if ! command -v wasm-bindgen >/dev/null 2>&1; then
  cargo install wasm-bindgen-cli --version 0.2.100 --locked
fi
cargo build --release --locked --target wasm32-unknown-unknown
wasm-bindgen --target web --weak-refs --no-typescript --out-dir static/pkg target/wasm32-unknown-unknown/release/hmis_web.wasm
