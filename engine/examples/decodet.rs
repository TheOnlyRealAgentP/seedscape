//! Decoration must not depend on what was generated before.
#[path = "gen_common.rs"]
mod gen_common;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let mut e = gen_common::engine(&a[1]);
    e.set_world(6666, 0, false).unwrap();
    let cold = { let w = e.world.as_mut().unwrap(); seedscape_engine::features::decorate(&e.data, &mut e.reg, w, -7, 45) };
    let cold: Vec<_> = cold.iter().map(|(p, b, _)| (*p, e.reg.name(*b).to_string(), e.reg.states[*b as usize].props.clone())).collect();
    let mut e2 = gen_common::engine(&a[1]);
    e2.set_world(6666, 0, false).unwrap();
    for cz in 42..49 { for cx in -10..-3 { if (cx, cz) != (-7, 45) { e2.chunk(cx, cz, None, &[]).unwrap(); } } }
    let warm = { let w = e2.world.as_mut().unwrap(); seedscape_engine::features::decorate(&e2.data, &mut e2.reg, w, -7, 45) };
    let warm: Vec<_> = warm.iter().map(|(p, b, _)| (*p, e2.reg.name(*b).to_string(), e2.reg.states[*b as usize].props.clone())).collect();
    println!("cold {} warm {} same {}", cold.len(), warm.len(), cold == warm);
}
