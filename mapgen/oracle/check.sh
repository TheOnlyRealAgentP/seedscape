#!/bin/sh
# Differential test: replay the same plan of ss_* calls through the C reference
# (cubiomes + the old seedmap.c wrapper) and through the Rust port, then diff.
# Needs Python with `pip install ziglang`, and cargo.
set -e
cd "$(dirname "$0")"
C=../../cubiomes
python -m ziglang cc -O2 -I$C -o runner_c.exe runner.c $C/biomes.c $C/biomenoise.c $C/finders.c $C/generator.c $C/layers.c $C/noise.c $C/quadbase.c $C/util.c
cargo build --release --example runner --manifest-path ../Cargo.toml
python mkplan.py
./runner_c.exe < plan.txt 2>/dev/null | tr -d '\r' > ref.txt
../target/release/examples/runner < plan.txt > rust.txt
if diff ref.txt rust.txt > diff.txt; then echo "identical: $(wc -l < ref.txt) ops"; else
  echo "$(grep -c '^>' diff.txt) of $(wc -l < ref.txt) ops differ (see diff.txt)."
  echo "Expected: only Beta 1.7 overworld terrain ops, where cubiomes reads past its 257-byte permutation table"
  echo "(Java uses a 512-entry doubled table; the Rust port follows Java)."
fi
