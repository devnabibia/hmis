#!/usr/bin/env bash
set -euo pipefail

# Vercel build images may provide Rust without the rustup shell profile.
if ! command -v cargo >/dev/null 2>&1; then
  curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal
fi

if [ -f "$HOME/.cargo/env" ]; then
  source "$HOME/.cargo/env"
fi

command -v rustup >/dev/null 2>&1 || {
  echo "rustup is required to install the WebAssembly target" >&2
  exit 1
}

rustup target add wasm32-unknown-unknown

if ! command -v wasm-bindgen >/dev/null 2>&1; then
  cargo install wasm-bindgen-cli --version 0.2.100 --locked
fi

cargo build --release --locked --target wasm32-unknown-unknown
mkdir -p static/pkg
wasm-bindgen --target web --weak-refs --no-typescript --out-dir static/pkg target/wasm32-unknown-unknown/release/hmis_web.wasm
