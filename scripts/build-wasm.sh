#!/bin/sh
set -e

rm -rf pkg/
wasm-pack build --target web "$@"
node scripts/write-build-info.mjs "$@"