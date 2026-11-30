#!/bin/sh
# Build the Rust engine for the browser and copy it into the site.
set -e
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/seedscape_engine.wasm ../site/engine.wasm
ls -l ../site/engine.wasm
