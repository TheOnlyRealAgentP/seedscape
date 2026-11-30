//! Configured features other than trees: plants and patches, columns, huge mushrooms, bamboo,
//! vines, disks, rocks, ice spikes, moss patches, Nether fungi and End chorus.
use super::*;

const DOUBLE: &[&str] = &["tall_grass", "large_fern", "sunflower", "lilac", "rose_bush", "peony", "pitcher_plant", "tall_seagrass", "small_dripleaf"];

pub fn place<'a>(g: &mut Gen<'a>, cf: &'a Value, p: P) -> bool {
    match typ(cf) {
        "simple_block" => simple_block(g, cf, p),
        "block_column" => block_column(g, cf, p),
        "huge_red_mushroom" | "huge_brown_mushroom" => huge_mushroom(g, cf, p, typ(cf) == "huge_red_mushroom"),
        "bamboo" => bamboo(g, cf, p),
        "vines" => vines(g, p),
        "disk" => disk(g, cf, p),
        "block_blob" => block_blob(g, cf, p),
        "spike" => spike(g, cf, p),
        "vegetation_patch" => vegetation_patch(g, cf, p),
        "huge_fungus" => huge_fungus(g, cf, p),
        "random_neighbor_spread" => neighbor_spread(g, cf, p),
        "chorus_plant" => chorus(g, p),
        "ore" => ore(g, cf, p),
        "scattered_ore" => scattered_ore(g, cf, p),
        "coral_tree" => coral_tree(g, cf.get("feature").unwrap_or(&Value::Null), p),
        "coral_claw" => coral_claw(g, cf.get("feature").unwrap_or(&Value::Null), p),
        _ => false,
    }
}

fn simple_block<'a>(g: &mut Gen<'a>, cf: &'a Value, p: P) -> bool {
    let s = match g.provide(cf.get("to_place").unwrap_or(&Value::Null), p) { Some(s) => s, None => return false };
    if !g.survive(s, p) {
        return false;
    }
    let n = g.name(s).to_string();
    if DOUBLE.contains(&n.as_str()) {
        let a = up(p, 1);
        let af = g.flags_at(a);
        let ok = af & 1 != 0 || (n == "tall_seagrass" && af & 2 != 0 && g.name_at(a) == "water");
        if !ok {
            return false;
        }
        let lo = g.with(s, "half", "lower");
        let hi = g.with(s, "half", "upper");
        g.set(p, lo);
        g.set(a, hi);
    } else {
        let s = if g.prop(s, "waterlogged").is_some() && g.flags_at(p) & 2 != 0 { g.with(s, "waterlogged", "true") } else { s };
        g.set(p, s);
    }
    true
}

fn block_column<'a>(g: &mut Gen<'a>, cf: &'a Value, p: P) -> bool {
    let layers: &'a [Value] = cf.get("layers").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]);
    let dir = dir_of(cf.get("direction").and_then(|x| x.as_str()).unwrap_or("up"));
    let tip = cf.get("prioritize_tip").and_then(|x| x.as_bool()).unwrap_or(false);
    let allowed = cf.get("allowed_placement").unwrap_or(&Value::Null);
    let mut h: Vec<i32> = layers.iter().map(|l| g.int(l.get("height").unwrap_or(&Value::Null)).max(0)).collect();
    let total: i32 = h.iter().sum();
    if total == 0 {
        return false;
    }
    let mut m1 = add(p, dir);
    for l in 0..total {
        if !g.pred(allowed, m1) {
            // truncate
            let mut left = total - l;
            let n = h.len();
            let idx: Vec<usize> = if tip { (0..n).collect() } else { (0..n).rev().collect() };
            for i in idx {
                if left <= 0 {
                    break;
                }
                let k = h[i].min(left);
                left -= k;
                h[i] -= k;
            }
            break;
        }
        m1 = add(m1, dir);
    }
    let mut m = p;
    for (i, l) in layers.iter().enumerate() {
        let pv = l.get("provider").or(l.get("state")).unwrap_or(&Value::Null);
        for _ in 0..h[i] {
            if let Some(s) = g.provide(pv, m) {
                let s = if g.prop(s, "waterlogged").is_some() && g.flags_at(m) & 2 != 0 { g.with(s, "waterlogged", "true") } else { s };
                g.set(m, s);
            }
            m = add(m, dir);
        }
    }
    true
}

fn solid_render(g: &mut Gen, p: P) -> bool {
    let b = g.get(p);
    g.flags_of(b) & 16 != 0 && g.flags_of(b) & 32 == 0 && g.sturdy(p)
}

fn huge_mushroom<'a>(g: &mut Gen<'a>, cf: &'a Value, p: P, red: bool) -> bool {
    let mut h = g.r.int(3) + 4;
    if g.r.int(12) == 0 {
        h *= 2;
    }
    let fr = cf.get("foliage_radius").map(|x| g.int(x)).unwrap_or(if red { 2 } else { 3 });
    if p[1] < g.min_y + 1 || p[1] + h + 1 > g.max_y - 1 {
        return false;
    }
    let below = up(p, -1);
    let ok = match cf.get("can_place_on") {
        Some(c) => g.pred(c, below),
        None => g.tag_at(below, "substrate_overworld") || g.name_at(below) == "mycelium",
    };
    if !ok {
        return false;
    }
    for j in 0..=h {
        let k = if red { if (j < h && j >= h - 3) || j == h { fr } else { 0 } } else if j <= 3 { 0 } else { fr };
        for dx in -k..=k {
            for dz in -k..=k {
                let f = g.flags_at(add(p, [dx, j, dz]));
                if f & 1 == 0 && f & 32 == 0 {
                    return false;
                }
            }
        }
    }
    let cap = cf.get("cap_provider").unwrap_or(&Value::Null);
    if red {
        for i in (h - 3)..=h {
            let j = if i < h { fr } else { fr - 1 };
            let k = fr - 2;
            for l in -j..=j {
                for i1 in -j..=j {
                    let e1 = l == -j || l == j;
                    let e2 = i1 == -j || i1 == j;
                    if i >= h || e1 != e2 {
                        let q = add(p, [l, i, i1]);
                        if !solid_render(g, q) {
                            if let Some(mut s) = g.provide(cap, p) {
                                if g.prop(s, "up").is_some() {
                                    let b = |x: bool| if x { "true" } else { "false" };
                                    s = g.with(s, "up", b(i >= h - 1));
                                    s = g.with(s, "west", b(l < -k));
                                    s = g.with(s, "east", b(l > k));
                                    s = g.with(s, "north", b(i1 < -k));
                                    s = g.with(s, "south", b(i1 > k));
                                }
                                g.set(q, s);
                            }
                        }
                    }
                }
            }
        }
    } else {
        let i = fr;
        for j in -i..=i {
            for k in -i..=i {
                let (f0, f1, f2, f3) = (j == -i, j == i, k == -i, k == i);
                let f4 = f0 || f1;
                let f5 = f2 || f3;
                if !f4 || !f5 {
                    let q = add(p, [j, h, k]);
                    if !solid_render(g, q) {
                        let w = f0 || f5 && j == 1 - i;
                        let e = f1 || f5 && j == i - 1;
                        let n = f2 || f4 && k == 1 - i;
                        let s_ = f3 || f4 && k == i - 1;
                        if let Some(mut s) = g.provide(cap, p) {
                            if g.prop(s, "west").is_some() {
                                let b = |x: bool| if x { "true" } else { "false" };
                                s = g.with(s, "west", b(w));
                                s = g.with(s, "east", b(e));
                                s = g.with(s, "north", b(n));
                                s = g.with(s, "south", b(s_));
                            }
                            g.set(q, s);
                        }
                    }
                }
            }
        }
    }
    let stem = cf.get("stem_provider").unwrap_or(&Value::Null);
    for i in 0..h {
        let q = up(p, i);
        if !solid_render(g, q) {
            if let Some(mut s) = g.provide(stem, p) {
                if g.prop(s, "up").is_some() {
                    s = g.with(s, "up", "false");
                    s = g.with(s, "down", "false");
                }
                g.set(q, s);
            }
        }
    }
    true
}

fn bamboo<'a>(g: &mut Gen<'a>, cf: &'a Value, p: P) -> bool {
    if !g.is_air(p) {
        return false;
    }
    let bam = g.parse("minecraft:bamboo[age=1,leaves=none,stage=0]");
    if !g.tag_at(up(p, -1), "supports_bamboo") {
        return true;
    }
    let j = g.r.int(12) + 5;
    if g.r.float() < num(cf.get("probability"), 0.0) as f32 {
        let k = g.r.int(4) + 1;
        for x in p[0] - k..=p[0] + k {
            for z in p[2] - k..=p[2] + k {
                let (dx, dz) = (x - p[0], z - p[2]);
                if dx * dx + dz * dz <= k * k {
                    let y = g.height(0, x, z) - 1;
                    if g.tag_at([x, y, z], "beneath_bamboo_podzol_replaceable") {
                        let pz = g.parse("minecraft:podzol[snowy=false]");
                        g.set([x, y, z], pz);
                    }
                }
            }
        }
    }
    let mut m = p;
    let mut l = 0;
    while l < j && g.is_air(m) {
        g.set(m, bam);
        m = up(m, 1);
        l += 1;
    }
    if m[1] - p[1] >= 3 {
        let fl = g.parse("minecraft:bamboo[age=1,leaves=large,stage=1]");
        let tl = g.parse("minecraft:bamboo[age=1,leaves=large,stage=0]");
        let ts = g.parse("minecraft:bamboo[age=1,leaves=small,stage=0]");
        g.set(m, fl);
        g.set(up(m, -1), tl);
        g.set(up(m, -2), ts);
    }
    true
}

fn vines(g: &mut Gen, p: P) -> bool {
    if !g.is_air(p) {
        return false;
    }
    for d in ALL_DIRS {
        if d[1] == -1 {
            continue;
        }
        let q = add(p, d);
        if g.sturdy(q) || g.flags_at(q) & 32 != 0 {
            let s = super::trees::vine(g, dir_name(d));
            g.set(p, s);
            return true;
        }
    }
    false
}

fn disk<'a>(g: &mut Gen<'a>, cf: &'a Value, o: P) -> bool {
    let hh = cf.get("half_height").and_then(|x| x.as_i64()).unwrap_or(1) as i32;
    let (top, bottom) = (o[1] + hh, o[1] - hh - 1);
    let r = g.int(cf.get("radius").unwrap_or(&Value::Null));
    let target = cf.get("target").unwrap_or(&Value::Null);
    let sp = cf.get("state_provider").unwrap_or(&Value::Null);
    let mut any = false;
    for z in -r..=r {
        for x in -r..=r {
            if x * x + z * z > r * r {
                continue;
            }
            let mut y = top;
            while y > bottom {
                let m = [o[0] + x, y, o[2] + z];
                if g.pred(target, m) {
                    if let Some(s) = g.provide(sp, m) {
                        g.set(m, s);
                    }
                    any = true;
                }
                y -= 1;
            }
        }
    }
    any
}

fn block_blob<'a>(g: &mut Gen<'a>, cf: &'a Value, o: P) -> bool {
    let mut p = o;
    let cpo = cf.get("can_place_on");
    while p[1] > g.min_y + 3 {
        let b = up(p, -1);
        if !g.is_air(b) {
            let ok = match cpo { Some(c) => g.pred(c, b), None => true };
            if ok {
                break;
            }
        }
        p = b;
    }
    if p[1] <= g.min_y + 3 {
        return false;
    }
    let s = g.state(cf.get("state").unwrap_or(&Value::Null));
    for _ in 0..3 {
        let (j, k, l) = (g.r.int(2), g.r.int(2), g.r.int(2));
        let f = (j + k + l) as f32 * 0.333 + 0.5;
        for z in -l..=l {
            for y in -k..=k {
                for x in -j..=j {
                    if ((x * x + y * y + z * z) as f64) <= (f * f) as f64 {
                        g.set(add(p, [x, y, z]), s);
                    }
                }
            }
        }
        let dx = -1 + g.r.int(2);
        let dy = -g.r.int(2);
        let dz = -1 + g.r.int(2);
        p = add(p, [dx, dy, dz]);
    }
    true
}

fn spike<'a>(g: &mut Gen<'a>, cf: &'a Value, o: P) -> bool {
    let mut p = o;
    while g.is_air(p) && p[1] > g.min_y + 2 {
        p = up(p, -1);
    }
    let on = cf.get("can_place_on");
    if let Some(c) = on {
        if !g.pred(c, p) {
            return false;
        }
    }
    let repl = cf.get("can_replace").unwrap_or(&Value::Null);
    let s = g.state(cf.get("state").unwrap_or(&Value::Null));
    p = up(p, g.r.int(4));
    let i = g.r.int(4) + 7;
    let j = i / 4 + g.r.int(2);
    if j > 1 && g.r.int(60) == 0 {
        p = up(p, 10 + g.r.int(30));
    }
    let can = |g: &mut Gen<'a>, q: P| g.is_air(q) || g.pred(repl, q);
    for k in 0..i {
        let f = (1.0 - k as f32 / i as f32) * j as f32;
        let l = f.ceil() as i32;
        for i1 in -l..=l {
            let f1 = i1.abs() as f32 - 0.25;
            for j1 in -l..=l {
                let f2 = j1.abs() as f32 - 0.25;
                if ((i1 == 0 && j1 == 0) || f1 * f1 + f2 * f2 <= f * f) && ((i1 != -l && i1 != l && j1 != -l && j1 != l) || g.r.float() <= 0.75) {
                    let q = add(p, [i1, k, j1]);
                    if can(g, q) {
                        g.set(q, s);
                    }
                    if k != 0 && l > 1 {
                        let q = add(p, [i1, -k, j1]);
                        if can(g, q) {
                            g.set(q, s);
                        }
                    }
                }
            }
        }
    }
    let k1 = (j - 1).clamp(0, 1);
    for l1 in -k1..=k1 {
        for i2 in -k1..=k1 {
            let mut b = add(p, [l1, -1, i2]);
            let mut j2 = 50;
            if l1.abs() == 1 && i2.abs() == 1 {
                j2 = g.r.int(5);
            }
            while b[1] > 50 {
                if !(can(g, b) || g.get(b) == s) {
                    break;
                }
                g.set(b, s);
                b = up(b, -1);
                j2 -= 1;
                if j2 <= 0 {
                    b = up(b, -(g.r.int(5) + 1));
                    j2 = g.r.int(5);
                }
            }
        }
    }
    true
}

fn vegetation_patch<'a>(g: &mut Gen<'a>, cf: &'a Value, o: P) -> bool {
    let floor = cf.get("surface").and_then(|x| x.as_str()).unwrap_or("floor") == "floor";
    let d = if floor { [0, -1, 0] } else { [0, 1, 0] };
    let d1 = [0, -d[1], 0];
    let repl = cf.get("replaceable").and_then(|x| x.as_str()).unwrap_or("#minecraft:moss_replaceable");
    let xr = g.int(cf.get("xz_radius").unwrap_or(&Value::Null)) + 1;
    let zr = g.int(cf.get("xz_radius").unwrap_or(&Value::Null)) + 1;
    let edge = num(cf.get("extra_edge_column_chance"), 0.0) as f32;
    let vr = cf.get("vertical_range").and_then(|x| x.as_i64()).unwrap_or(5) as i32;
    let bottom = num(cf.get("extra_bottom_block_chance"), 0.0) as f32;
    let ground = cf.get("ground_state").unwrap_or(&Value::Null);
    let mut set = vec![];
    for i in -xr..=xr {
        let fx = i == -xr || i == xr;
        for j in -zr..=zr {
            let fz = j == -zr || j == zr;
            let corner = fx && fz;
            let side = (fx || fz) && !corner;
            if corner || (side && (edge == 0.0 || g.r.float() > edge)) {
                continue;
            }
            let mut m = add(o, [i, 0, j]);
            let mut k = 0;
            while g.is_air(m) && k < vr {
                m = add(m, d);
                k += 1;
            }
            k = 0;
            while !g.is_air(m) && k < vr {
                m = add(m, d1);
                k += 1;
            }
            let m1 = add(m, d);
            if g.is_air(m) && g.sturdy(m1) {
                let depth = g.int(cf.get("depth").unwrap_or(&Value::Null)) + if bottom > 0.0 && g.r.float() < bottom { 1 } else { 0 };
                let mut q = m1;
                let mut placed = true;
                for n in 0..depth {
                    let s = match g.provide(ground, q) { Some(s) => s, None => break };
                    let cur = g.get(q);
                    if g.reg.name(s) != g.reg.name(cur) {
                        if !g.tag(cur, repl) {
                            placed = n != 0;
                            break;
                        }
                        g.set(q, s);
                        q = add(q, d);
                    }
                }
                if placed {
                    set.push(m1);
                }
            }
        }
    }
    let chance = num(cf.get("vegetation_chance"), 0.0) as f32;
    let veg = cf.get("vegetation_feature");
    let top = g.top.take();
    for p in java_set_order(&set) {
        if chance > 0.0 && g.r.float() < chance {
            if let Some(v) = veg {
                g.place_placed(v, add(p, d1));
            }
        }
    }
    g.top = top;
    !set.is_empty()
}

fn huge_fungus<'a>(g: &mut Gen<'a>, cf: &'a Value, o: P) -> bool {
    let base = up(o, -1);
    let valid = cf.get("valid_base_block").map(|v| g.state(v));
    if let Some(v) = valid {
        let bb = g.get(base);
        if bb != v && g.reg.name(bb) != g.reg.name(v) {
            return false;
        }
    }
    let mut h = g.r.between(4, 13);
    if g.r.int(12) == 0 {
        h *= 2;
    }
    if o[1] + h + 1 >= g.max_y {
        return false;
    }
    let thick = g.r.float() < 0.06;
    let stem = g.state(cf.get("stem_state").unwrap_or(&Value::Null));
    let hat = g.state(cf.get("hat_state").unwrap_or(&Value::Null));
    let decor = g.state(cf.get("decor_state").unwrap_or(&Value::Null));
    let repl = cf.get("replaceable_blocks");
    let can = |g: &mut Gen<'a>, q: P| -> bool {
        if g.is_air(q) {
            return true;
        }
        match repl { Some(r) => g.pred(r, q), None => g.tag_at(q, "replaceable") }
    };
    // stem
    let r: i32 = if thick { 1 } else { 0 };
    for dx in -r..=r {
        for dz in -r..=r {
            let corner = thick && dx.abs() == r && dz.abs() == r;
            for y in 0..h {
                let q = add(o, [dx, y, dz]);
                if can(g, q) {
                    if corner {
                        if g.r.float() < 0.1 {
                            g.set(q, stem);
                        }
                    } else {
                        g.set(q, stem);
                    }
                }
            }
        }
    }
    // hat
    let i = (h / 3).min(3) + if thick { 1 } else { 0 };
    let lo = h - i;
    for y in lo..=h {
        let rr = if y < h { if y < lo + 1 { 2 } else { 2 + thick as i32 } } else { 1 + thick as i32 };
        let rr = rr.max(1);
        for dx in -rr..=rr {
            for dz in -rr..=rr {
                let edge = dx.abs() == rr || dz.abs() == rr;
                let q = add(o, [dx, y, dz]);
                if !can(g, q) {
                    continue;
                }
                if y == h || !edge || g.r.float() < 0.9 {
                    if g.r.float() < 0.15 && y < h {
                        g.set(q, decor);
                    } else {
                        g.set(q, hat);
                    }
                }
            }
        }
    }
    true
}

fn neighbor_spread<'a>(g: &mut Gen<'a>, cf: &'a Value, o: P) -> bool {
    let s = match g.provide(cf.get("block").unwrap_or(&Value::Null), o) { Some(s) => s, None => return false };
    let acc: Vec<String> = list_of(cf.get("accepted_neighbors")).iter().filter_map(|x| x.as_str()).map(crate::blocks::ns).collect();
    let repl = cf.get("can_replace").unwrap_or(&Value::Null);
    let n = cf.get("attempts").and_then(|x| x.as_i64()).unwrap_or(10);
    let xzv = cf.get("xz_offset").unwrap_or(&Value::Null);
    let yv = cf.get("y_offset").unwrap_or(&Value::Null);
    let mut any = false;
    for _ in 0..n {
        let x = g.int(xzv);
        let y = g.int(yv);
        let z = g.int(xzv);
        let q = add(o, [x, y, z]);
        if !g.pred(repl, q) {
            continue;
        }
        let near = ALL_DIRS.iter().any(|d| {
            let b = g.get(add(q, *d));
            acc.iter().any(|a| a == g.reg.name(b))
        });
        if near {
            g.set(q, s);
            any = true;
        }
    }
    any
}

fn chorus(g: &mut Gen, p: P) -> bool {
    if !g.is_air(p) || g.name_at(up(p, -1)) != "end_stone" {
        return false;
    }
    let plant = g.parse("minecraft:chorus_plant[down=true,up=true,north=false,south=false,east=false,west=false]");
    let flower = g.parse("minecraft:chorus_flower[age=5]");
    grow_chorus(g, p, plant, flower, 0);
    true
}
fn grow_chorus(g: &mut Gen, p: P, plant: u16, flower: u16, depth: i32) {
    let mut h = g.r.int(4) + 1;
    if depth == 0 {
        h += 1;
    }
    let mut top = p;
    for i in 0..h {
        let q = up(p, i);
        if !g.is_air(q) {
            return;
        }
        g.set(q, plant);
        top = q;
    }
    if depth < 4 {
        let n = g.r.int(4) + if depth == 0 { 1 } else { 0 };
        for _ in 0..n {
            let d = g.r.horizontal();
            let q = add(top, d);
            if (q[0] - p[0]).abs() < 8 && (q[2] - p[2]).abs() < 8 && g.is_air(q) && g.is_air(up(q, -1)) {
                g.set(q, plant);
                grow_chorus(g, up(q, 1), plant, flower, depth + 1);
                return;
            }
        }
    }
    let f = up(top, 1);
    if g.is_air(f) {
        g.set(f, flower);
    }
}

fn coral_tree<'a>(g: &mut Gen<'a>, f: &'a Value, p: P) -> bool {
    let mut m = p;
    let i = g.r.int(3) + 1;
    for _ in 0..i {
        if !g.place_placed(f, m) {
            return true;
        }
        m = up(m, 1);
    }
    let b = m;
    let k = g.r.int(3) + 2;
    let mut dirs = HORIZ.to_vec();
    g.r.shuffle(&mut dirs);
    for d in dirs.into_iter().take(k as usize) {
        m = add(b, d);
        let l = g.r.int(5) + 2;
        let mut i1 = 0;
        let mut j1 = 0;
        while j1 < l && g.place_placed(f, m) {
            i1 += 1;
            m = up(m, 1);
            if j1 == 0 || (i1 >= 2 && g.r.float() < 0.25) {
                m = add(m, d);
                i1 = 0;
            }
            j1 += 1;
        }
    }
    true
}

fn coral_claw<'a>(g: &mut Gen<'a>, f: &'a Value, p: P) -> bool {
    if !g.place_placed(f, p) {
        return false;
    }
    let d = g.r.horizontal();
    let i = g.r.int(2) + 2;
    let mut list = vec![d, [-d[2], 0, d[0]], [d[2], 0, -d[0]]];
    g.r.shuffle(&mut list);
    for d1 in list.into_iter().take(i as usize) {
        let mut m = add(p, d1);
        let j = g.r.int(2) + 1;
        let (d2, k);
        if d1 == d {
            d2 = d;
            k = g.r.int(3) + 2;
        } else {
            m = up(m, 1);
            d2 = if g.r.int(2) == 0 { d1 } else { [0, 1, 0] };
            k = g.r.int(3) + 3;
        }
        let mut l = 0;
        while l < j && g.place_placed(f, m) {
            m = add(m, d2);
            l += 1;
        }
        m = add(m, [-d2[0], -d2[1], -d2[2]]);
        m = up(m, 1);
        for _ in 0..k {
            m = add(m, d);
            if !g.place_placed(f, m) {
                break;
            }
            if g.r.float() < 0.25 {
                m = up(m, 1);
            }
        }
    }
    true
}

// ---------------------------------------------------------------- ores

/// Rule tests (`targets[].target`).
fn rule<'a>(g: &mut Gen<'a>, v: &'a Value, b: u16, p: P) -> bool {
    let t = v.get("predicate_type").and_then(|x| x.as_str()).unwrap_or("").trim_start_matches("minecraft:");
    match t {
        "always_true" => true,
        "tag_match" => g.tag(b, v.get("tag").and_then(|x| x.as_str()).unwrap_or("")),
        "block_match" => v.get("block").and_then(|x| x.as_str()).map(|s| crate::blocks::ns(s) == g.reg.name(b)).unwrap_or(false),
        "blockstate_match" => {
            let s = g.state(v.get("block_state").unwrap_or(&Value::Null));
            s == b
        }
        "random_block_match" => {
            let ok = v.get("block").and_then(|x| x.as_str()).map(|s| crate::blocks::ns(s) == g.reg.name(b)).unwrap_or(false);
            ok && g.r.float() < num(v.get("probability"), 1.0) as f32
        }
        "random_blockstate_match" => {
            let s = g.state(v.get("block_state").unwrap_or(&Value::Null));
            s == b && g.r.float() < num(v.get("probability"), 1.0) as f32
        }
        "height_match" => {
            let lo = v.get("min_inclusive").and_then(|x| x.as_i64()).unwrap_or(i64::MIN);
            let hi = v.get("max_inclusive").and_then(|x| x.as_i64()).unwrap_or(i64::MAX);
            (p[1] as i64) >= lo && (p[1] as i64) <= hi
        }
        "all_of" => v.get("rules").and_then(|x| x.as_array()).map(|a| a.iter().all(|r| rule(g, r, b, p))).unwrap_or(true),
        "any_of" => v.get("rules").and_then(|x| x.as_array()).map(|a| a.iter().any(|r| rule(g, r, b, p))).unwrap_or(false),
        "not" => !rule(g, v.get("rule").unwrap_or(&Value::Null), b, p),
        _ => false,
    }
}

/// `OreFeature.canPlaceOre`, then place: true if a target took the block.
fn try_ore<'a>(g: &mut Gen<'a>, cf: &'a Value, discard: f32, p: P) -> bool {
    let b = g.get(p);
    for t in cf.get("targets").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
        if !rule(g, t.get("target").unwrap_or(&Value::Null), b, p) {
            continue;
        }
        let skip_air = if discard <= 0.0 { true } else if discard >= 1.0 { false } else { g.r.float() >= discard };
        if !skip_air && ALL_DIRS.iter().any(|d| g.is_air(add(p, *d))) {
            continue;
        }
        let s = g.state(t.get("state").unwrap_or(&Value::Null));
        g.set(p, s);
        return true;
    }
    false
}

fn ore<'a>(g: &mut Gen<'a>, cf: &'a Value, pos: P) -> bool {
    let size = cf.get("size").and_then(|x| x.as_i64()).unwrap_or(8) as i32;
    let discard = num(cf.get("discard_chance_on_air_exposure"), 0.0) as f32;
    let f = g.r.float() * std::f32::consts::PI;
    let f1 = size as f32 / 8.0;
    let i = ((size as f32 / 16.0 * 2.0 + 1.0) / 2.0).ceil() as i32;
    let (sx, cz) = ((f as f64).sin() * f1 as f64, (f as f64).cos() * f1 as f64);
    let (x0, x1) = (pos[0] as f64 + sx, pos[0] as f64 - sx);
    let (z0, z1) = (pos[2] as f64 + cz, pos[2] as f64 - cz);
    let y0 = (pos[1] + g.r.int(3) - 2) as f64;
    let y1 = (pos[1] + g.r.int(3) - 2) as f64;
    let k = pos[0] - f1.ceil() as i32 - i;
    let l = pos[1] - 2 - i;
    let i1 = pos[2] - f1.ceil() as i32 - i;
    let j1 = 2 * (f1.ceil() as i32 + i);
    let mut ok = false;
    'f: for x in k..=k + j1 {
        for z in i1..=i1 + j1 {
            if l <= g.height(1, x, z) {
                ok = true;
                break 'f;
            }
        }
    }
    if !ok {
        return false;
    }
    let n = size.max(1) as usize;
    let mut a = vec![0f64; n * 4];
    for kk in 0..n {
        let t = kk as f32 / n as f32;
        let d3 = g.r.double() * n as f64 / 16.0;
        let d4 = ((mth_sin(std::f32::consts::PI * t) + 1.0) as f64 * d3 + 1.0) / 2.0;
        a[kk * 4] = x0 + (x1 - x0) * t as f64;
        a[kk * 4 + 1] = y0 + (y1 - y0) * t as f64;
        a[kk * 4 + 2] = z0 + (z1 - z0) * t as f64;
        a[kk * 4 + 3] = d4;
    }
    for p in 0..n.saturating_sub(1) {
        if a[p * 4 + 3] <= 0.0 {
            continue;
        }
        for q in p + 1..n {
            if a[q * 4 + 3] <= 0.0 {
                continue;
            }
            let (dx, dy, dz, dr) = (a[p * 4] - a[q * 4], a[p * 4 + 1] - a[q * 4 + 1], a[p * 4 + 2] - a[q * 4 + 2], a[p * 4 + 3] - a[q * 4 + 3]);
            if dr * dr > dx * dx + dy * dy + dz * dz {
                if dr > 0.0 { a[q * 4 + 3] = -1.0 } else { a[p * 4 + 3] = -1.0 }
            }
        }
    }
    let mut seen = HashSet::new();
    let mut placed = 0;
    for j in 0..n {
        let r = a[j * 4 + 3];
        if r < 0.0 {
            continue;
        }
        let (cx, cy, cz) = (a[j * 4], a[j * 4 + 1], a[j * 4 + 2]);
        let xa = ((cx - r).floor() as i32).max(k);
        let ya = ((cy - r).floor() as i32).max(l);
        let za = ((cz - r).floor() as i32).max(i1);
        let xb = ((cx + r).floor() as i32).max(xa);
        let yb = ((cy + r).floor() as i32).max(ya);
        let zb = ((cz + r).floor() as i32).max(za);
        for x in xa..=xb {
            let d5 = (x as f64 + 0.5 - cx) / r;
            if d5 * d5 >= 1.0 {
                continue;
            }
            for y in ya..=yb {
                let d6 = (y as f64 + 0.5 - cy) / r;
                if d5 * d5 + d6 * d6 >= 1.0 {
                    continue;
                }
                for z in za..=zb {
                    let d7 = (z as f64 + 0.5 - cz) / r;
                    if d5 * d5 + d6 * d6 + d7 * d7 < 1.0 && y >= g.min_y && y < g.max_y && seen.insert([x, y, z]) {
                        // only where the game's region allows writes
                        if (x >> 4) - g.cx > 1 || g.cx - (x >> 4) > 1 || (z >> 4) - g.cz > 1 || g.cz - (z >> 4) > 1 {
                            continue;
                        }
                        if try_ore(g, cf, discard, [x, y, z]) {
                            placed += 1;
                        }
                    }
                }
            }
        }
    }
    placed > 0
}

fn scattered_ore<'a>(g: &mut Gen<'a>, cf: &'a Value, pos: P) -> bool {
    let size = cf.get("size").and_then(|x| x.as_i64()).unwrap_or(1) as i32;
    let discard = num(cf.get("discard_chance_on_air_exposure"), 0.0) as f32;
    let n = g.r.int(size + 1);
    for j in 0..n {
        let m = j.min(7) as f32;
        let mut o = [0i32; 3];
        for v in o.iter_mut() {
            let a = g.r.float();
            let b = g.r.float();
            *v = ((a - b) * m + 0.5).floor() as i32;
        }
        try_ore(g, cf, discard, add(pos, o));
    }
    true
}
