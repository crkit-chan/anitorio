#!/bin/sh
set -e

npm ci
rustc --version
wasm-pack --version || {
    node -e "fetch('https://rustwasm.github.io/wasm-pack/installer/init.sh').then(r=>r.text()).then(console.log)" | sh
}