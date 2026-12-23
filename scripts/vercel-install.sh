#!/bin/sh
set -e

npm ci
rustc --version

export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export PATH="$CARGO_HOME/bin:$PATH"

echo "Installing wasm-pack 0.15.1..."
cargo install wasm-pack --version 0.15.1 --locked --force

wasm-pack --version