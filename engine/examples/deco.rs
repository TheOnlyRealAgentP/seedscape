//! Decorate a few chunks and report what the features placed, with timings.
#[path = "gen_common.rs"]
mod gen_common;
use std::collections::BTreeMap;
use std::time::Instant;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut e = gen_common::engine(&a[1]);
    let seed: i64 = a.get(2).map(|s| s.parse().unwrap()).unwrap_or(6666);
    let dim: i32 = a.get(3).map(|s| s.parse().unwrap()).unwrap_or(0);
    let mut x: i32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(0);
    let mut z: i32 = a.get(5).map(|s| s.parse().unwrap()).unwrap_or(0);
    let n: i32 = a.get(6).map(|s| s.parse().unwrap()).unwrap_or(2);
    e.set_world(seed, dim, false).unwrap();
    if let Some(want) = a.get(4).filter(|s| s.parse::<i32>().is_err()) {
        // find the biome: scan outwards
        let w = e.world.as_mut().unwrap();
        'f: for r in 0..400 {
            for i in -r..=r {
                for (px, pz) in [(i, -r), (i, r), (-r, i), (r, i)] {
                    let b = w.block_biome(px * 64, 70, pz * 64);
                    if seedscape_engine::biome::name_of(b) == want { x = px * 64; z = pz * 64; println!("found {want} at {x},{z}"); break 'f; }
                }
            }
        }
    }
    let (cx0, cz0) = (x.div_euclid(16), z.div_euclid(16));
    {
        let w = e.world.as_mut().unwrap();
        let ch = w.fill(cx0, cz0);
        let mut col = vec![];
        for y in (30..70).rev() { col.push(format!("{}:{}", y, e.reg.name(ch.get(8, y, 8)).trim_start_matches("minecraft:"))); }
        println!("column {}", col.join(" "));
        println!("band {:?}", w.band(cx0, cz0));
    }
    let t = Instant::now();
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut nchunks = 0;
    for cz in cz0..cz0 + n {
        for cx in cx0..cx0 + n {
            let t1 = Instant::now();
            let w = e.world.as_mut().unwrap();
            let b = w.block_biome(cx * 16 + 8, 64, cz * 16 + 8);
            let list = seedscape_engine::features::decorate(&e.data, &mut e.reg, w, cx, cz);
            for (_, id, _) in list.iter() {
                *counts.entry(e.reg.name(*id).trim_start_matches("minecraft:").to_string()).or_default() += 1;
            }
            println!("chunk ({cx},{cz}) {} writes {} in {:?}", seedscape_engine::biome::name_of(b), list.len(), t1.elapsed());
            nchunks += 1;
        }
    }
    println!("{} chunks in {:?}", nchunks, t.elapsed());
    let mut v: Vec<_> = counts.into_iter().collect();
    v.sort_by(|a, b| b.1.cmp(&a.1));
    println!("{}", v.iter().take(40).map(|(k, c)| format!("{k}:{c}")).collect::<Vec<_>>().join(" "));
    let t = Instant::now();
    e.chunk(cx0, cz0, None, &[]).unwrap();
    let o = e.out.as_ref().unwrap();
    println!("mesh chunk {:?}: quads {} / {} / {}", t.elapsed(), o.layers[0].i.len() / 6, o.layers[1].i.len() / 6, o.layers[2].i.len() / 6);
}
