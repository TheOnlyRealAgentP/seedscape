# Seedscape

Minecraft seed map in the browser: biomes, structures, strongholds, slime chunks for every Java version (Beta 1.7 → 1.21.4+) and Bedrock 1.18+, Overworld / Nether / End, 2D with hillshade or 3D terrain. Includes a multi-core seed finder and a sketch-to-seed sandbox. Works on phones and can be installed as an app.

**Live:** https://theonlyrealagentp.github.io/seedscape/

## How it works
- `wasm/seedmap.c` wraps [cubiomes](https://github.com/Cubitect/cubiomes) (MIT) and is compiled to WebAssembly with `zig cc` (see build below). Generation runs in a pool of Web Workers.
- Bedrock structure placement is an independent implementation (MT19937 region RNG + per-structure salts) checked against reference data: 0 mismatches in 300k random placements vs. an open-source reference, 9/9 recorded Bedrock coordinates, and an in-game village list (seed 6666). Confidence per structure is shown in the UI.
- `site/` is a static site (no build step). three.js is vendored for the 3D view.

## Build the WASM
```
python -m pip install ziglang
python -m ziglang cc -target wasm32-wasi -O3 -mexec-model=reactor -fno-math-errno -s -Wl,-z,stack-size=4194304 \
  -o site/seedmap.wasm wasm/seedmap.c cubiomes/{biomes,biomenoise,finders,generator,layers,noise,quadbase,util}.c
```

Not affiliated with Mojang or Microsoft.
