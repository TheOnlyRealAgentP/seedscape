#!/bin/sh
# Build the Rust map generator for the browser and copy it into the site as seedmap.wasm.
set -e
cd "$(dirname "$0")"
cargo build --release --target wasm32-unknown-unknown
cp target/wasm32-unknown-unknown/release/seedscape_mapgen.wasm ../site/seedmap.wasm
ls -l ../site/seedmap.wasm
