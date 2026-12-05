#!/bin/sh
set -e

npm ci
rustc --version

export CARGO_HOME="${CARGO_HOME:-$HOME/.cargo}"
export PATH="$CARGO_HOME/bin:$PATH"

if ! command -v wasm-pack >/dev/null 2>&1; then
    echo "Installing wasm-pack..."
    node -e "fetch('https://rustwasm.github.io/wasm-pack/installer/init.sh').then(async r => { if (!r.ok) throw Error(r.status); console.log(await r.text()) })" | sh
fi

wasm-pack --version