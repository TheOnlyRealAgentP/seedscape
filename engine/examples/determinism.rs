//! Check that heights don't depend on what was generated before.
#[path = "gen_common.rs"]
mod gen_common;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut e = gen_common::engine(&a[1]);
    e.set_world(6666, 0, false).unwrap();
    let cols: Vec<(i32, i32)> = (0..40).map(|i| (700 + (i * 7) % 60, 80 + (i * 13) % 60)).collect();
    let cold: Vec<i32> = cols.iter().map(|&(x, z)| e.world.as_mut().unwrap().base_height(x, z, false)).collect();
    // fresh engine: generate chunks first, then the same heights
    let mut e2 = gen_common::engine(&a[1]);
    e2.set_world(6666, 0, false).unwrap();
    for cx in 43..48 { for cz in 4..10 { e2.world.as_mut().unwrap().fill(cx, cz); } }
    let warm: Vec<i32> = cols.iter().map(|&(x, z)| e2.world.as_mut().unwrap().base_height(x, z, false)).collect();
    let diffs: Vec<_> = cols.iter().zip(cold.iter().zip(warm.iter())).filter(|(_, (a, b))| a != b).collect();
    println!("{} columns differ: {:?}", diffs.len(), &diffs[..diffs.len().min(8)]);
    let la = e.layout("village", 720, 112, false).unwrap();
    // full chunk pipeline with structure pieces, as the browser does
    let mut pieces = la["pieces"].as_array().unwrap().clone();
    for p in pieces.iter_mut() { p.as_object_mut().unwrap().insert("adapt".into(), la["adapt"].clone()); }
    for cx in 43..48 { for cz in 4..10 { e2.chunk(cx, cz, None, &pieces).unwrap(); } }
    let lb = e2.layout("village", 720, 112, false).unwrap();
    let warm2: Vec<i32> = cols.iter().map(|&(x, z)| e2.world.as_mut().unwrap().base_height(x, z, false)).collect();
    println!("after chunks: {} columns differ", cold.iter().zip(warm2.iter()).filter(|(a, b)| a != b).count());
    println!("layout cold {} warm {}", la["pieces"].as_array().unwrap().len(), lb["pieces"].as_array().unwrap().len());
}
