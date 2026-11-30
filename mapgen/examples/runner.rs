//! Oracle runner: replays a plan of ss_* calls and prints FNV hashes of the outputs,
//! in the same format as the C runner built from cubiomes, so the two can be diffed.
use seedscape_mapgen::*;
use std::ffi::CStr;
use std::io::{BufRead, Write};

fn fnv_i(a: &[i32]) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for &x in a { let v = x as u32; for k in 0..4 { h ^= ((v >> (8 * k)) & 255) as u64; h = h.wrapping_mul(1099511628211); } }
    h
}
fn fnv_f(a: &[f32]) -> u64 {
    let mut h: u64 = 1469598103934665603;
    for &x in a { let v = (x * 1000.0f32) as i32 as u32; for k in 0..4 { h ^= ((v >> (8 * k)) & 255) as u64; h = h.wrapping_mul(1099511628211); } }
    h
}
fn cs(p: *const u8) -> String {
    if p.is_null() { "(null)".into() } else { unsafe { CStr::from_ptr(p as *const std::ffi::c_char) }.to_string_lossy().into_owned() }
}

fn main() {
    let verbose = std::env::args().len() > 1;
    let stdin = std::io::stdin();
    let out = std::io::stdout();
    let mut o = std::io::BufWriter::new(out.lock());
    for line in stdin.lock().lines() {
        let line = line.unwrap();
        let mut it = line.split_whitespace();
        let op = match it.next() { Some(op) => op.to_string(), None => continue };
        let a: Vec<i64> = it.map(|t| t.parse().unwrap()).collect();
        let g = |i: usize| a[i] as i32;
        let u = |i: usize| a[i] as u32;
        let (mut r, mut n, mut nf) = (0i32, 0usize, 0usize);
        match op.as_str() {
            "init" => r = ss_init(g(0), u(1), u(2), g(3), g(4), g(5)),
            "biomes" => { r = ss_biomes(g(0), g(1), g(2), g(3), g(4), g(5)); n = if r == 0 { (a[2] * a[3]) as usize } else { 0 }; }
            "heights" => { r = ss_heights(g(0), g(1), g(2), g(3)); n = (a[2] * a[3]) as usize; nf = n; }
            "sparse" => { r = ss_heights_sparse(g(0), g(1), g(2), g(3), g(4)); n = (a[3] * a[4]) as usize; nf = n; }
            "info" => { r = ss_struct_info(g(0)); n = 1; }
            "structs" => { r = ss_structs(g(0), g(1), g(2), g(3), g(4), g(5)); n = if r > 0 { r as usize * 3 } else { 0 }; }
            "strongholds" => { r = ss_strongholds(g(0)); n = if r > 0 { r as usize * 2 } else { 0 }; }
            "spawn" => { r = ss_spawn(g(0)); n = 2; }
            "slime" => { r = ss_slime(g(0), g(1), g(2), g(3)); n = (a[2] * a[3]) as usize; }
            "gateways" => { r = ss_end_gateways(); n = r as usize * 2; }
            "biomeat" => r = ss_biome_at(g(0), g(1), g(2), g(3)),
            "avail" => { r = ss_struct_avail(g(0), g(1), g(2)); n = if r != 0 { 1 } else { 0 }; }
            "viable" => r = ss_viable(g(0), g(1), g(2)),
            "pos" => { r = ss_struct_pos(g(0), u(1), u(2), g(3), g(4)); n = if r != 0 { 2 } else { 0 }; }
            "shapprox" => { r = ss_stronghold_approx(u(0), u(1)); n = 2; }
            "name" => { writeln!(o, "name {} {} {}", a[0], a[1], cs(ss_biome_name(g(0), g(1)))).unwrap(); continue; }
            "mcname" => { writeln!(o, "mcname {} {}", a[0], cs(ss_mc_name(g(0)))).unwrap(); continue; }
            "color" => r = ss_biome_color(g(0)),
            "bdim" => r = ss_biome_dim(g(0), g(1)),
            "reseed" => r = ss_reseed(u(0), u(1), g(2)),
            "edition" => r = ss_set_edition(g(0)),
            _ => {}
        }
        write!(o, "{}", op).unwrap();
        for x in &a { write!(o, " {}", x).unwrap(); }
        write!(o, " -> {}", r).unwrap();
        if n > 0 { write!(o, " i{:016x}", fnv_i(&out_buf()[..n])).unwrap(); }
        if nf > 0 { write!(o, " f{:016x}", fnv_f(&out_f()[..nf])).unwrap(); }
        if verbose && n > 0 {
            write!(o, " [").unwrap();
            for v in out_buf().iter().take(n.min(64)) { write!(o, "{} ", v).unwrap(); }
            write!(o, "]").unwrap();
        }
        writeln!(o).unwrap();
        o.flush().unwrap();
    }
}
