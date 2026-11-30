# Seedscape

Minecraft seed map in the browser: biomes, structures, strongholds, slime chunks for every Java version (Beta 1.7 → 1.21.4+) and Bedrock 1.18+, Overworld / Nether / End, 2D with hillshade or 3D terrain. Includes a multi-core seed finder and a sketch-to-seed sandbox. Works on phones and can be installed as an app.

**Live:** https://theonlyrealagentp.github.io/seedscape/

## How it works
- The 2D map and seed finder run on `mapgen/`, a Rust port of [cubiomes](https://github.com/Cubitect/cubiomes) (MIT): layered biomes for Beta 1.7–1.17, climate noise for 1.18+, Nether/End, structure placement and viability, strongholds, spawn and slime chunks. It compiles to `site/seedmap.wasm` (no imports) and runs in a pool of Web Workers. `mapgen/oracle/check.sh` replays ~39k calls through both cubiomes and the port and diffs the results; they match except for Beta 1.7 terrain, where cubiomes reads past its noise table and the port follows Java.
- Bedrock structure placement is an independent implementation (MT19937 region RNG + per-structure salts) checked against reference data: 0 mismatches in 300k random placements vs. an open-source reference, 9/9 recorded Bedrock coordinates, and an in-game village list (seed 6666). Confidence per structure is shown in the UI.
- `site/` is a static site (no build step). three.js is vendored for the 3D view.
- The game-world 3D view runs on Seedscape's own engine in Rust (`engine/`), compiled to WebAssembly with one instance per worker. It downloads Minecraft's worldgen data, block models, textures and structure templates from Mojang's client jar at runtime (range requests, cached in IndexedDB); nothing from the game is hosted here.
- Trees, plants and other surface decoration come from the game's own placed/configured feature JSON (`engine/src/features/`), seeded per chunk and per feature the way the game does it. A chunk's decoration reads the terrain of its neighbours, so each worker caches a band of terrain around the surface for nearby chunks, and the page sends each worker chunks from the same regions. Ores are placed too; below that band the deep terrain is approximated, so ores are fitted to the real chunk when applied (none in caves, deepslate variants in deepslate). Cave vegetation and geodes aren't placed yet, and a few 26.x shapes (poplars, mangrove roots) are approximations.
- The 2D map works like a continuous seed map that turns into 3D: flat biome colours with borders and labels, flick panning, and past a zoom threshold (the "3D in N blocks" meter) the 3D engine's canvas is docked over the map as a transparent top-down layer whose camera follows the map. The Y slider slices that view (and picks the cave-biome layer on the map). The atlas pads each texture with repeated edges so distant mipmaps don't bleed.
- Side panels (a slot rail): Biomes (filter, highlight several, dim the rest, Find), Structures, Find (nearest biome patches or structures within a radius, worker job `findBiome`), Pins (saved in the browser), Display, Go to, plus the seed finder, sketch sandbox and About. Clicking the map selects a spot and shows a card with copy and pin buttons.
- The UI has a Minecraft-style skin (`site/css/mc.css`): stone buttons, slot rail, tooltip-style boxes, and textures and icons drawn in `site/js/theme.js` (generated noise and Seedscape's own pixel art, no game assets). The pixel font is Seedscape's own design, built by `python tools/pixelfont.py` (needs fontTools) into `site/fonts/seedscape-pixel.ttf`.
- X-ray (game view, `X`): natural ground is meshed into a faint see-through layer, so ores, lava, caves and buried structures show; a "structures only" mode hides ores too. The relief view has a stepped "Blocks" style.
  - Terrain: the game's 26.x data-driven noise router (density functions with interpolation cells and caches), aquifers, and material rules (ore veins, badlands bands, steep slopes, eroded-badlands pillars). Biomes come from the climate parameters through the game's 1.21 biome tree (table from cubiomes) and the fuzzy per-block biome zoom.
  - Structures: an independent port of jigsaw assembly and template processors. It builds villages, pillager outposts, bastions, ancient cities, trail ruins and trial chambers block by block.
  - Meshing: blockstates and models baked into quads, one texture atlas, and opaque, cut-out and translucent layers. It also supports a Y cut, and zooming past the closest map level flies into 3D.

## Build
Engine (Rust, needs the `wasm32-unknown-unknown` target):
```
rustup target add wasm32-unknown-unknown
sh engine/build.sh          # builds and copies site/engine.wasm
cargo run --release --example gen --manifest-path engine/Cargo.toml -- <extracted jar dir> <seed> <dim> <cx> <cz>   # native test
cargo run --release --example deco --manifest-path engine/Cargo.toml -- <extracted jar dir> <seed> <dim> <biome name | x z> [chunks]   # what features place
```
Map generator (C, cubiomes):
```
python -m pip install ziglang
python -m ziglang cc -target wasm32-wasi -O3 -mexec-model=reactor -fno-math-errno -s -Wl,-z,stack-size=4194304 \
  -o site/seedmap.wasm wasm/seedmap.c cubiomes/{biomes,biomenoise,finders,generator,layers,noise,quadbase,util}.c
```

Not affiliated with Mojang or Microsoft.
